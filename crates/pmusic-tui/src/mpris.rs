//! MPRIS ve ekran koruyucu engelleme (`mpris` özelliği).
//!
//! Masaüstünün medya tuşları, `playerctl` ve panel eklentileri pmusic'i
//! `org.mpris.MediaPlayer2` arayüzü üzerinden görür ve yönetir. Aynı oturum
//! veri yolu bağlantısı Go sürümündeki gibi `org.freedesktop.ScreenSaver`
//! `Inhibit`/`UnInhibit` çağrılarını da taşır.
//!
//! D-Bus işleri tek bir iş parçacığında (`pmusic-dbus`) çalışır. Uygulama
//! durumunu paylaşılan bir anlık görüntüye yazar ve yalnız değişen
//! özellikleri haber verir; konum her istekte o anki zamandan hesaplanır, bu
//! yüzden çalarken saniyelik mesaj gerekmez. Gelen komutlar kanala düşer ve
//! olay döngüsü [`Waker`] ile uyandırılır.

use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::wake::Waker;

/// Medya tuşlarından ya da başka bir istemciden gelen istek.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    PlayPause,
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    /// Göreli atlama, mikrosaniye.
    SeekBy(i64),
    /// Mutlak konum, mikrosaniye.
    SetPosition(i64),
    /// 0.0–1.0.
    Volume(f64),
    Quit,
}

/// D-Bus iş parçacığından uygulamaya giden haber.
#[derive(Clone, Debug, PartialEq)]
pub enum BusEvent {
    Command(Command),
    /// Oturum veri yolu yok ya da ad alınamadı: MPRIS kapalı.
    Unavailable(String),
    /// Ekran koruyucu engellenemedi (servis yok).
    InhibitFailed(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    Playing,
    Paused,
    #[default]
    Stopped,
}

impl Status {
    #[cfg_attr(not(feature = "mpris"), allow(dead_code))]
    fn as_str(self) -> &'static str {
        match self {
            Status::Playing => "Playing",
            Status::Paused => "Paused",
            Status::Stopped => "Stopped",
        }
    }
}

/// Uygulamanın o anki görünümü.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub status: Status,
    /// Parça değişince artar; `mpris:trackid` bundan türer.
    pub track_id: u64,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub length: Option<Duration>,
    pub position: Duration,
    pub volume: f64,
}

impl Snapshot {
    fn same_track(&self, other: &Self) -> bool {
        self.track_id == other.track_id
            && self.path == other.path
            && self.title == other.title
            && self.artist == other.artist
            && self.album == other.album
            && self.length == other.length
    }

    /// `at` anındaki görüntüden şimdiki konum.
    fn position_now(&self, at: Instant) -> Duration {
        let mut position = self.position;
        if self.status == Status::Playing {
            position += at.elapsed();
        }
        match self.length {
            Some(length) => position.min(length),
            None => position,
        }
    }
}

#[derive(Default)]
struct Shared {
    snapshot: Snapshot,
    at: Option<Instant>,
}

impl Shared {
    #[cfg_attr(not(feature = "mpris"), allow(dead_code))]
    fn position_us(&self) -> i64 {
        let position = match self.at {
            Some(at) => self.snapshot.position_now(at),
            None => self.snapshot.position,
        };
        position.as_micros().min(i64::MAX as u128) as i64
    }
}

/// Uygulamadan D-Bus iş parçacığına giden mesaj.
#[cfg_attr(not(feature = "mpris"), allow(dead_code))]
enum ToBus {
    Changed {
        status: bool,
        metadata: bool,
        volume: bool,
        seeked: Option<i64>,
    },
    Inhibit(bool),
    Quit,
}

/// Bağlantı adları; testler özel adlar kullanır.
#[derive(Clone, Debug)]
pub struct Names {
    /// Alınacak MPRIS adı.
    pub bus_name: String,
    /// Engelleme çağrılarının hedefi.
    pub screensaver: String,
}

impl Default for Names {
    fn default() -> Self {
        Self {
            bus_name: format!(
                "org.mpris.MediaPlayer2.pmusic.instance{}",
                std::process::id()
            ),
            screensaver: "org.freedesktop.ScreenSaver".into(),
        }
    }
}

/// Çalışan MPRIS hizmeti; düşünce ad bırakılır ve engelleme kalkar.
pub struct Mpris {
    shared: Arc<Mutex<Shared>>,
    tx: Sender<ToBus>,
    rx: Receiver<BusEvent>,
    last: Option<Snapshot>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Mpris {
    /// Varsayılan adlarla başlatır. Özellik kapalıysa `None`.
    pub fn start(waker: Waker) -> Option<Self> {
        Self::start_with(Names::default(), waker)
    }

    #[cfg(not(feature = "mpris"))]
    pub fn start_with(_names: Names, _waker: Waker) -> Option<Self> {
        None
    }

    #[cfg(feature = "mpris")]
    pub fn start_with(names: Names, waker: Waker) -> Option<Self> {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (tx, bus_rx) = std::sync::mpsc::channel();
        let (events, rx) = std::sync::mpsc::channel();
        let thread_shared = shared.clone();
        let thread = std::thread::Builder::new()
            .name("pmusic-dbus".into())
            .spawn(move || {
                let notify = events.clone();
                let wake = waker.clone();
                let result = zbus::block_on(bus::serve(
                    names,
                    thread_shared,
                    Arc::new(Mutex::new(bus_rx)),
                    events,
                    waker,
                ));
                if let Err(err) = result {
                    let _ = notify.send(BusEvent::Unavailable(err.to_string()));
                    wake.wake();
                }
            })
            .ok()?;
        Some(Self {
            shared,
            tx,
            rx,
            last: None,
            thread: Some(thread),
        })
    }

    /// Yeni görüntüyü yayımlar; yalnız değişen özellikler haber verilir.
    pub fn publish(&mut self, snapshot: Snapshot) {
        let now = Instant::now();
        let (status, metadata, volume, seeked) = {
            let mut shared = self.shared.lock().unwrap_or_else(|err| err.into_inner());
            let expected = shared.at.map(|at| shared.snapshot.position_now(at));
            let changes = match &self.last {
                None => (true, true, true, None),
                Some(last) => {
                    let same = last.same_track(&snapshot);
                    let jumped = same
                        && expected.is_some_and(|expected| {
                            expected.abs_diff(snapshot.position) > Duration::from_millis(1500)
                        });
                    (
                        last.status != snapshot.status,
                        !same,
                        (last.volume - snapshot.volume).abs() > f64::EPSILON,
                        jumped.then_some(snapshot.position.as_micros() as i64),
                    )
                }
            };
            shared.snapshot = snapshot.clone();
            shared.at = Some(now);
            changes
        };
        self.last = Some(snapshot);
        if status || metadata || volume || seeked.is_some() {
            let _ = self.tx.send(ToBus::Changed {
                status,
                metadata,
                volume,
                seeked,
            });
        }
    }

    /// Ekran koruyucuyu engeller ya da bırakır (Go `inhibit` paketi).
    pub fn set_inhibit(&self, on: bool) {
        let _ = self.tx.send(ToBus::Inhibit(on));
    }

    /// Bekleyen haberleri toplar.
    pub fn drain(&self) -> Vec<BusEvent> {
        self.rx.try_iter().collect()
    }
}

impl Drop for Mpris {
    fn drop(&mut self) {
        let _ = self.tx.send(ToBus::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// `file://` adresi; ayrılmış karakterler yüzde kodlanır.
pub fn file_url(path: &str) -> String {
    let mut url = String::from("file://");
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                url.push(byte as char)
            }
            _ => url.push_str(&format!("%{byte:02X}")),
        }
    }
    url
}

#[cfg(feature = "mpris")]
mod bus {
    use std::collections::HashMap;
    use std::sync::mpsc::{Receiver, Sender};
    use std::sync::{Arc, Mutex};

    use zbus::object_server::SignalEmitter;
    use zbus::{ObjectPath, OwnedVariant, Variant, interface};

    use super::{BusEvent, Command, Names, Shared, ToBus, file_url};
    use crate::wake::Waker;

    const PATH: &str = "/org/mpris/MediaPlayer2";
    const SCREENSAVER_PATH: &str = "/org/freedesktop/ScreenSaver";
    const SCREENSAVER_IFACE: &str = "org.freedesktop.ScreenSaver";

    #[derive(Clone)]
    struct Remote {
        events: Sender<BusEvent>,
        waker: Waker,
    }

    impl Remote {
        fn send(&self, command: Command) {
            let _ = self.events.send(BusEvent::Command(command));
            self.waker.wake();
        }
    }

    struct Root {
        remote: Remote,
    }

    #[interface(name = "org.mpris.MediaPlayer2")]
    impl Root {
        fn raise(&self) {}

        fn quit(&self) {
            self.remote.send(Command::Quit);
        }

        #[zbus(property)]
        fn identity(&self) -> &str {
            "pmusic"
        }

        #[zbus(property)]
        fn can_quit(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_raise(&self) -> bool {
            false
        }

        #[zbus(property)]
        fn has_track_list(&self) -> bool {
            false
        }

        #[zbus(property)]
        fn supported_uri_schemes(&self) -> Vec<String> {
            vec!["file".into()]
        }

        #[zbus(property)]
        fn supported_mime_types(&self) -> Vec<String> {
            let mut types = vec!["audio/mpeg", "audio/flac", "audio/wav"];
            if cfg!(feature = "formats") {
                types.extend(["audio/ogg", "audio/mp4", "audio/aac"]);
            }
            types.into_iter().map(String::from).collect()
        }
    }

    struct Player {
        remote: Remote,
        shared: Arc<Mutex<Shared>>,
    }

    impl Player {
        fn with<T>(&self, read: impl FnOnce(&Shared) -> T) -> T {
            read(&self.shared.lock().unwrap_or_else(|err| err.into_inner()))
        }
    }

    fn track_path(id: u64) -> ObjectPath<'static> {
        ObjectPath::try_from(format!("/org/pmusic/track/{id}")).unwrap_or_else(|_| {
            ObjectPath::try_from("/org/mpris/MediaPlayer2/TrackList/NoTrack").unwrap()
        })
    }

    fn owned(value: Variant<'_>) -> Option<OwnedVariant> {
        value.try_into_owned().ok()
    }

    #[interface(name = "org.mpris.MediaPlayer2.Player")]
    impl Player {
        fn next(&self) {
            self.remote.send(Command::Next);
        }

        fn previous(&self) {
            self.remote.send(Command::Previous);
        }

        fn pause(&self) {
            self.remote.send(Command::Pause);
        }

        fn play_pause(&self) {
            self.remote.send(Command::PlayPause);
        }

        fn stop(&self) {
            self.remote.send(Command::Stop);
        }

        fn play(&self) {
            self.remote.send(Command::Play);
        }

        fn seek(&self, offset: i64) {
            self.remote.send(Command::SeekBy(offset));
        }

        fn set_position(&self, track_id: ObjectPath<'_>, position: i64) {
            // Belirtim: eski parçaya ait istek yok sayılır.
            let current = self.with(|shared| shared.snapshot.track_id);
            if track_id.as_str() == track_path(current).as_str() && position >= 0 {
                self.remote.send(Command::SetPosition(position));
            }
        }

        fn open_uri(&self, _uri: &str) -> zbus::fdo::Result<()> {
            Err(zbus::fdo::Error::NotSupported("OpenUri".into()))
        }

        #[zbus(signal)]
        async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

        #[zbus(property)]
        fn playback_status(&self) -> &'static str {
            self.with(|shared| shared.snapshot.status.as_str())
        }

        #[zbus(property)]
        fn rate(&self) -> f64 {
            1.0
        }

        #[zbus(property)]
        fn minimum_rate(&self) -> f64 {
            1.0
        }

        #[zbus(property)]
        fn maximum_rate(&self) -> f64 {
            1.0
        }

        #[zbus(property)]
        fn metadata(&self) -> HashMap<String, OwnedVariant> {
            let snapshot = self.with(|shared| shared.snapshot.clone());
            let mut map = HashMap::new();
            if snapshot.path.is_empty() {
                if let Some(value) = owned(Variant::from(
                    ObjectPath::try_from("/org/mpris/MediaPlayer2/TrackList/NoTrack").unwrap(),
                )) {
                    map.insert("mpris:trackid".into(), value);
                }
                return map;
            }
            let mut put = |key: &str, value: Variant<'_>| {
                if let Some(value) = owned(value) {
                    map.insert(key.to_string(), value);
                }
            };
            put(
                "mpris:trackid",
                Variant::from(track_path(snapshot.track_id)),
            );
            if let Some(length) = snapshot.length {
                put("mpris:length", Variant::from(length.as_micros() as i64));
            }
            put("xesam:url", Variant::from(file_url(&snapshot.path)));
            if !snapshot.title.is_empty() {
                put("xesam:title", Variant::from(snapshot.title.clone()));
            }
            if !snapshot.artist.is_empty() {
                put("xesam:artist", Variant::from(vec![snapshot.artist.clone()]));
            }
            if !snapshot.album.is_empty() {
                put("xesam:album", Variant::from(snapshot.album.clone()));
            }
            map
        }

        #[zbus(property)]
        fn volume(&self) -> f64 {
            self.with(|shared| shared.snapshot.volume)
        }

        #[zbus(property)]
        fn set_volume(&mut self, volume: f64) {
            self.remote.send(Command::Volume(volume.clamp(0.0, 1.0)));
        }

        #[zbus(property(emits_changed_signal = "false"))]
        fn position(&self) -> i64 {
            self.with(Shared::position_us)
        }

        #[zbus(property)]
        fn can_go_next(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_go_previous(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_play(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_pause(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_seek(&self) -> bool {
            true
        }

        #[zbus(property(emits_changed_signal = "const"))]
        fn can_control(&self) -> bool {
            true
        }
    }

    pub(super) async fn serve(
        names: Names,
        shared: Arc<Mutex<Shared>>,
        rx: Arc<Mutex<Receiver<ToBus>>>,
        events: Sender<BusEvent>,
        waker: Waker,
    ) -> zbus::Result<()> {
        let remote = Remote {
            events: events.clone(),
            waker: waker.clone(),
        };
        let connection = zbus::connection::Builder::session()
            .name(names.bus_name.as_str())
            .serve_at(
                PATH,
                Root {
                    remote: remote.clone(),
                },
            )
            .serve_at(PATH, Player { remote, shared })
            .build()
            .await?;
        let player = connection
            .object_server()
            .interface::<_, Player>(PATH)
            .await?;
        let mut cookie: Option<u32> = None;
        loop {
            let pending = rx.clone();
            let message =
                zruntime::unblock(move || pending.lock().map(|rx| rx.recv().ok()).ok().flatten())
                    .await;
            match message {
                Some(ToBus::Changed {
                    status,
                    metadata,
                    volume,
                    seeked,
                }) => {
                    let iface = player.get().await;
                    let emitter = player.signal_emitter();
                    if status {
                        iface.playback_status_changed(emitter).await?;
                    }
                    if metadata {
                        iface.metadata_changed(emitter).await?;
                    }
                    if volume {
                        iface.volume_changed(emitter).await?;
                    }
                    if let Some(position) = seeked {
                        Player::seeked(emitter, position).await?;
                    }
                }
                Some(ToBus::Inhibit(true)) if cookie.is_none() => {
                    let reply = connection
                        .call_method(
                            Some(names.screensaver.as_str()),
                            SCREENSAVER_PATH,
                            Some(SCREENSAVER_IFACE),
                            "Inhibit",
                            &("pmusic", "Music playback"),
                        )
                        .await
                        .and_then(|reply| reply.body().deserialize::<u32>());
                    match reply {
                        Ok(value) => cookie = Some(value),
                        Err(err) => {
                            let _ = events.send(BusEvent::InhibitFailed(err.to_string()));
                            waker.wake();
                        }
                    }
                }
                Some(ToBus::Inhibit(false)) => {
                    if let Some(value) = cookie.take() {
                        uninhibit(&connection, &names, value).await;
                    }
                }
                Some(ToBus::Inhibit(true)) => {}
                Some(ToBus::Quit) | None => break,
            }
        }
        if let Some(value) = cookie.take() {
            uninhibit(&connection, &names, value).await;
        }
        Ok(())
    }

    async fn uninhibit(connection: &zbus::Connection, names: &Names, cookie: u32) {
        let _ = connection
            .call_method(
                Some(names.screensaver.as_str()),
                SCREENSAVER_PATH,
                Some(SCREENSAVER_IFACE),
                "UnInhibit",
                &(cookie,),
            )
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "mpris")]
    use std::collections::HashMap;

    #[test]
    fn file_urls_escape_reserved_characters() {
        assert_eq!(
            file_url("/müzik/Blue in Green #1.mp3"),
            "file:///m%C3%BCzik/Blue%20in%20Green%20%231.mp3"
        );
    }

    #[test]
    fn position_advances_only_while_playing_and_stops_at_length() {
        let mut snapshot = Snapshot {
            status: Status::Paused,
            position: Duration::from_secs(5),
            length: Some(Duration::from_secs(6)),
            ..Snapshot::default()
        };
        let past = Instant::now() - Duration::from_secs(3);
        assert_eq!(snapshot.position_now(past), Duration::from_secs(5));
        snapshot.status = Status::Playing;
        assert_eq!(snapshot.position_now(past), Duration::from_secs(6));
    }

    /// Oturum veri yolunda uçtan uca: istemci komutu, özellik okuma ve
    /// sahte ScreenSaver hizmetiyle engelleme. Veri yolu yoksa atlanır.
    #[cfg(feature = "mpris")]
    #[test]
    fn serves_mpris_and_inhibits_over_session_bus() {
        use std::sync::atomic::{AtomicU32, Ordering};
        use zbus::{OwnedVariant, interface};

        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
            eprintln!("oturum veri yolu yok; atlandı");
            return;
        }

        #[derive(Clone, Default)]
        struct Counts(Arc<(AtomicU32, AtomicU32)>);
        struct FakeScreenSaver(Counts);

        #[interface(name = "org.freedesktop.ScreenSaver")]
        impl FakeScreenSaver {
            fn inhibit(&self, _app: &str, _reason: &str) -> u32 {
                self.0.0.0.fetch_add(1, Ordering::SeqCst);
                42
            }
            fn un_inhibit(&self, cookie: u32) {
                assert_eq!(cookie, 42);
                self.0.0.1.fetch_add(1, Ordering::SeqCst);
            }
        }

        let pid = std::process::id();
        let fake_name = format!("org.pmusic.Test.ScreenSaver{pid}");
        let counts = Counts::default();
        let (stop_fake, stop_rx) = std::sync::mpsc::channel::<()>();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let fake = {
            let name = fake_name.clone();
            let counts = counts.clone();
            std::thread::spawn(move || {
                zbus::block_on(async move {
                    let _conn = zbus::connection::Builder::session()
                        .name(name.as_str())
                        .serve_at("/org/freedesktop/ScreenSaver", FakeScreenSaver(counts))
                        .build()
                        .await
                        .unwrap();
                    ready_tx.send(()).unwrap();
                    let _ = zruntime::unblock(move || stop_rx.recv()).await;
                })
            })
        };
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();

        let bus_name = format!("org.mpris.MediaPlayer2.pmusictest.instance{pid}");
        let mut mpris = Mpris::start_with(
            Names {
                bus_name: bus_name.clone(),
                screensaver: fake_name,
            },
            Waker::default(),
        )
        .unwrap();
        mpris.publish(Snapshot {
            status: Status::Playing,
            track_id: 7,
            path: "/m/Blue in Green.mp3".into(),
            title: "Blue in Green".into(),
            artist: "Miles Davis".into(),
            length: Some(Duration::from_secs(300)),
            position: Duration::from_secs(10),
            volume: 0.5,
            ..Snapshot::default()
        });

        let (status, title, position) = zbus::block_on(async {
            let conn = zbus::Connection::session().await.unwrap();
            let get = |prop: &'static str| {
                let conn = conn.clone();
                let bus_name = bus_name.clone();
                async move {
                    for _ in 0..100 {
                        let reply = conn
                            .call_method(
                                Some(bus_name.as_str()),
                                "/org/mpris/MediaPlayer2",
                                Some("org.freedesktop.DBus.Properties"),
                                "Get",
                                &("org.mpris.MediaPlayer2.Player", prop),
                            )
                            .await;
                        if let Ok(reply) = reply {
                            return reply.body().deserialize::<OwnedVariant>().unwrap();
                        }
                        let _ = zruntime::unblock(|| std::thread::sleep(Duration::from_millis(20)))
                            .await;
                    }
                    panic!("{prop} okunamadı");
                }
            };
            let status = String::try_from(get("PlaybackStatus").await).unwrap();
            let metadata: HashMap<String, OwnedVariant> = get("Metadata").await.try_into().unwrap();
            let title = String::try_from(metadata["xesam:title"].try_clone().unwrap()).unwrap();
            let position = i64::try_from(get("Position").await).unwrap();
            conn.call_method(
                Some(bus_name.as_str()),
                "/org/mpris/MediaPlayer2",
                Some("org.mpris.MediaPlayer2.Player"),
                "PlayPause",
                &(),
            )
            .await
            .unwrap();
            (status, title, position)
        });
        assert_eq!(status, "Playing");
        assert_eq!(title, "Blue in Green");
        assert!(position >= 10_000_000, "{position}");

        let wait = |check: &dyn Fn() -> bool| {
            for _ in 0..250 {
                if check() {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            false
        };
        let events = std::cell::RefCell::new(Vec::new());
        assert!(wait(&|| {
            events.borrow_mut().extend(mpris.drain());
            events
                .borrow()
                .contains(&BusEvent::Command(Command::PlayPause))
        }));

        mpris.set_inhibit(true);
        mpris.set_inhibit(true);
        assert!(wait(&|| counts.0.0.load(Ordering::SeqCst) == 1));
        mpris.set_inhibit(false);
        assert!(wait(&|| counts.0.1.load(Ordering::SeqCst) == 1));
        mpris.set_inhibit(true);
        assert!(wait(&|| counts.0.0.load(Ordering::SeqCst) == 2));
        drop(mpris); // kapanırken engelleme kalkar
        assert_eq!(counts.0.1.load(Ordering::SeqCst), 2);
        assert_eq!(counts.0.0.load(Ordering::SeqCst), 2, "çift istek tek çağrı");

        stop_fake.send(()).unwrap();
        fake.join().unwrap();
    }
}
