use chrono::{
    DateTime, Datelike, Duration, FixedOffset, Local, NaiveDate, NaiveDateTime, TimeZone,
};
use pmusic_core::persistence::{self, PersistenceError};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Dinleme verisinin güncel şema sürümü.
pub const VERSION: i32 = 1;
/// JSON'da ve hesaplamalarda kullanılan, UTC farkını koruyan zaman damgası.
pub type Timestamp = DateTime<FixedOffset>;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub path: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub artist: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub album: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackStats {
    #[serde(flatten)]
    pub track: Track,
    pub plays: i64,
    pub skips: i64,
    pub completions: i64,
    pub listening_seconds: i64,
    #[serde(default = "zero_time", with = "go_time")]
    pub last_played: Timestamp,
}

impl Default for TrackStats {
    fn default() -> Self {
        Self {
            track: Track::default(),
            plays: 0,
            skips: 0,
            completions: 0,
            listening_seconds: 0,
            last_played: zero_time(),
        }
    }
}

impl TrackStats {
    fn new(track: Track) -> Self {
        Self {
            track,
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DayStats {
    pub listening_seconds: i64,
    pub plays: i64,
    pub completions: i64,
    pub skips: i64,
    #[serde(
        default,
        deserialize_with = "null_default",
        skip_serializing_if = "HashMap::is_empty"
    )]
    pub track_seconds: HashMap<String, i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub version: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub tracks: HashMap<String, TrackStats>,
    #[serde(default, deserialize_with = "null_default")]
    pub days: HashMap<String, DayStats>,
}

impl Default for Data {
    fn default() -> Self {
        Self {
            version: VERSION,
            tracks: HashMap::new(),
            days: HashMap::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub listening_seconds: i64,
    pub plays: i64,
    pub completions: i64,
    pub skips: i64,
    pub top: Vec<TrackStats>,
}

#[derive(Debug, thiserror::Error)]
pub enum ListenError {
    #[error("dinleme istatistikleri okunamadı veya yazılamadı: {0}")]
    Persistence(#[from] PersistenceError),
    #[error("desteklenmeyen dinleme verisi sürümü: {0}")]
    UnsupportedVersion(i32),
    #[error("ev dizini bulunamadığı için dinleme verisi yolu belirlenemiyor")]
    HomeDirectoryNotFound,
}

/// Canlı dinleme durumu ve kalıcı istatistik deposu.
#[derive(Clone, Debug)]
pub struct Store {
    path: PathBuf,
    data: Data,
    active_path: String,
    dirty: bool,
    last_save: Timestamp,
    listen_remainder: Duration,
}

impl Store {
    /// Depoyu açar. Eksik dosya boş bir depo üretir; bozuk veri hatadır.
    ///
    /// Çözümleme başarısız olduğunda yeni depo döndürülmediği için kısmen
    /// çözülmüş hiçbir kayıt canlı duruma geçemez ve kaynak dosya ezilmez.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ListenError> {
        let path = path.as_ref();
        let mut store = Self {
            path: path.to_path_buf(),
            data: Data::default(),
            active_path: String::new(),
            dirty: false,
            last_save: now(),
            listen_remainder: Duration::zero(),
        };
        if path.as_os_str().is_empty() {
            return Ok(store);
        }

        let loaded = persistence::load_json_with(path, |data: &Data| {
            if data.version != 0 && data.version != VERSION {
                Err(format!(
                    "desteklenmeyen dinleme verisi sürümü {}",
                    data.version
                ))
            } else {
                Ok(())
            }
        })
        .map_err(|err| match err {
            PersistenceError::Invalid { reason, .. }
                if reason.starts_with("desteklenmeyen dinleme verisi sürümü ") =>
            {
                let version = reason
                    .rsplit_once(' ')
                    .and_then(|(_, value)| value.parse().ok())
                    .unwrap_or_default();
                ListenError::UnsupportedVersion(version)
            }
            other => ListenError::Persistence(other),
        })?;
        let Some(mut data) = loaded else {
            return Ok(store);
        };
        data.version = VERSION;
        store.data = data;
        store.prune_days(now(), 400);
        Ok(store)
    }

    /// Oynatmayı başlatır; başka bir parça aktifse onu atlama olarak bitirir.
    pub fn start<Tz: TimeZone>(&mut self, track: Track, now: DateTime<Tz>) {
        let now = now.fixed_offset();
        if track.path.is_empty() || self.active_path == track.path {
            return;
        }
        if !self.active_path.is_empty() {
            self.finish(false, now);
        }

        let path = track.path.clone();
        let item = self.ensure(track);
        item.plays += 1;
        item.last_played = now;
        self.day(now).plays += 1;
        self.active_path = path;
        self.dirty = true;
    }

    /// Aynı parça için bile önceki oturumu atlama sayıp yeni oynatma başlatır.
    pub fn restart<Tz: TimeZone>(&mut self, track: Track, now: DateTime<Tz>) {
        let now = now.fixed_offset();
        if track.path.is_empty() {
            return;
        }
        if !self.active_path.is_empty() {
            self.finish(false, now);
        }
        self.start(track, now);
    }

    /// Gerçek dinleme süresini işler.
    ///
    /// Tek olay en fazla iki saniye sayılır. Saniyeden küçük kısımlar bir
    /// sonraki olaya devredilir; parça bitince sıfırlanır.
    pub fn listen<Tz: TimeZone>(&mut self, mut delta: Duration, now: DateTime<Tz>) {
        if self.active_path.is_empty() || delta <= Duration::zero() {
            return;
        }
        if delta > Duration::seconds(2) {
            delta = Duration::seconds(2);
        }
        delta += self.listen_remainder;
        let seconds = delta.num_seconds();
        self.listen_remainder = delta - Duration::seconds(seconds);
        if seconds == 0 {
            return;
        }

        if let Some(item) = self.data.tracks.get_mut(&self.active_path) {
            item.listening_seconds += seconds;
        }
        let path = self.active_path.clone();
        let day = self.day(now.fixed_offset());
        day.listening_seconds += seconds;
        *day.track_seconds.entry(path).or_insert(0) += seconds;
        self.dirty = true;
    }

    /// Aktif parçayı tamamlanma ya da atlama olarak kapatır.
    pub fn finish<Tz: TimeZone>(&mut self, completed: bool, now: DateTime<Tz>) {
        if self.active_path.is_empty() {
            return;
        }
        let now = now.fixed_offset();
        let path = std::mem::take(&mut self.active_path);
        if completed {
            if let Some(item) = self.data.tracks.get_mut(&path) {
                item.completions += 1;
            }
            self.day(now).completions += 1;
        } else {
            if let Some(item) = self.data.tracks.get_mut(&path) {
                item.skips += 1;
            }
            self.day(now).skips += 1;
        }
        self.listen_remainder = Duration::zero();
        self.dirty = true;
    }

    /// Yalnız belirtilen parça hâlâ aktifse bitirir.
    pub fn finish_path<Tz: TimeZone>(&mut self, path: &str, completed: bool, now: DateTime<Tz>) {
        if path.is_empty() || self.active_path != path {
            return;
        }
        self.finish(completed, now);
    }

    /// Kayıt zamanı geldiyse `true` döner ve deneme zamanını işler.
    ///
    /// Başarısız denemeler de sayılır; salt okunur dosya sisteminde her arayüz
    /// karesinde yeniden yazım denenmesi engellenir.
    pub fn should_save<Tz: TimeZone>(&mut self, now: DateTime<Tz>) -> bool {
        let now = now.fixed_offset();
        if !self.dirty || now.signed_duration_since(self.last_save) < Duration::minutes(1) {
            return false;
        }
        self.last_save = now;
        true
    }

    /// Kirli veriyi `pmusic-core` üzerinden atomik ve `0600` izinli kaydeder.
    pub fn save(&mut self) -> Result<(), ListenError> {
        if !self.dirty || self.path.as_os_str().is_empty() {
            return Ok(());
        }
        persistence::save_json(&self.path, &self.data)?;
        self.dirty = false;
        self.last_save = now();
        Ok(())
    }

    /// Son `days` günün özetini çıkarır. `1` bugün, `7` son yedi gündür.
    pub fn period<Tz: TimeZone>(&self, days: i64, now: DateTime<Tz>) -> Summary {
        let days = days.max(1);
        let now = now.fixed_offset();
        let today = now.date_naive();
        let cutoff = today - Duration::days(days - 1);
        let mut out = Summary::default();
        let mut period_seconds: HashMap<String, i64> = HashMap::new();

        for (key, day) in &self.data.days {
            let Ok(date) = NaiveDate::parse_from_str(key, "%Y-%m-%d") else {
                continue;
            };
            if date < cutoff || date > today {
                continue;
            }
            out.listening_seconds += day.listening_seconds;
            out.plays += day.plays;
            out.completions += day.completions;
            out.skips += day.skips;
            for (path, seconds) in &day.track_seconds {
                *period_seconds.entry(path.clone()).or_insert(0) += seconds;
            }
        }

        for (path, seconds) in period_seconds {
            if let Some(item) = self.data.tracks.get(&path) {
                let mut copy = item.clone();
                copy.listening_seconds = seconds;
                out.top.push(copy);
            }
        }
        out.top
            .sort_by_key(|item| std::cmp::Reverse(item.listening_seconds));
        out.top.truncate(8);
        out
    }

    /// Bugünün özetini döndürür.
    pub fn today<Tz: TimeZone>(&self, now: DateTime<Tz>) -> Summary {
        self.period(1, now)
    }

    /// Bugün dahil son yedi günün özetini döndürür.
    pub fn week<Tz: TimeZone>(&self, now: DateTime<Tz>) -> Summary {
        self.period(7, now)
    }

    /// Sanatçı adı alt dizesine göre tüm zamanların özetini döndürür.
    /// Boş sorgu bütün parçaları kapsar.
    pub fn artist(&self, query: &str) -> Summary {
        let query = query.trim().to_lowercase();
        let mut out = Summary::default();
        for item in self.data.tracks.values() {
            if !query.is_empty() && !item.track.artist.to_lowercase().contains(&query) {
                continue;
            }
            out.listening_seconds += item.listening_seconds;
            out.plays += item.plays;
            out.completions += item.completions;
            out.skips += item.skips;
            out.top.push(item.clone());
        }
        out.top.sort_by(|a, b| {
            b.listening_seconds
                .cmp(&a.listening_seconds)
                .then_with(|| b.plays.cmp(&a.plays))
        });
        out.top.truncate(8);
        out
    }

    /// Tüm zamanların özetini döndürür.
    pub fn all_time(&self) -> Summary {
        self.artist("")
    }

    /// Salt okunur veri görünümü.
    pub fn data(&self) -> &Data {
        &self.data
    }

    /// Aktif parçanın yolu; oynatma yoksa `None`.
    pub fn active_path(&self) -> Option<&str> {
        (!self.active_path.is_empty()).then_some(self.active_path.as_str())
    }

    fn ensure(&mut self, track: Track) -> &mut TrackStats {
        let path = track.path.clone();
        let item = self
            .data
            .tracks
            .entry(path)
            .or_insert_with(|| TrackStats::new(track.clone()));
        item.track = track;
        item
    }

    fn day(&mut self, now: Timestamp) -> &mut DayStats {
        self.data.days.entry(day_key(now)).or_default()
    }

    fn prune_days(&mut self, now: Timestamp, keep: i64) {
        let cutoff = now.date_naive() - Duration::days(keep);
        self.data.days.retain(|key, _| {
            NaiveDate::parse_from_str(key, "%Y-%m-%d")
                .map(|date| date >= cutoff)
                .unwrap_or(false)
        });
    }
}

/// Varsayılan yol: `$XDG_STATE_HOME/pmusic/listening-stats.json`; değişken
/// yoksa `~/.local/state/pmusic/listening-stats.json`.
pub fn default_path() -> Result<PathBuf, ListenError> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".local/state")))
        .ok_or(ListenError::HomeDirectoryNotFound)?;
    Ok(base.join("pmusic/listening-stats.json"))
}

/// `Store::load` için fonksiyon biçimindeki kısayol.
pub fn load(path: impl AsRef<Path>) -> Result<Store, ListenError> {
    Store::load(path)
}

fn now() -> Timestamp {
    Local::now().fixed_offset()
}

fn day_key(now: Timestamp) -> String {
    now.format("%Y-%m-%d").to_string()
}

fn zero_time() -> Timestamp {
    let date = NaiveDate::from_ymd_opt(1, 1, 1).expect("Go sıfır zamanı geçerlidir");
    DateTime::from_naive_utc_and_offset(
        NaiveDateTime::from(date),
        FixedOffset::east_opt(0).expect("UTC farkı geçerlidir"),
    )
}

fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// Go `time.Time` değerlerinin RFC3339Nano JSON gösterimi.
mod go_time {
    use super::{Datelike, Timestamp};
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S>(value: &Timestamp, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        if !(0..=9999).contains(&value.year()) {
            return Err(serde::ser::Error::custom(
                "zaman damgası RFC3339 yıl aralığının dışında",
            ));
        }
        let mut out = value.format("%Y-%m-%dT%H:%M:%S").to_string();
        let nanos = value.timestamp_subsec_nanos();
        if nanos != 0 {
            let fraction = format!("{nanos:09}");
            out.push('.');
            out.push_str(fraction.trim_end_matches('0'));
        }
        if value.offset().local_minus_utc() == 0 {
            out.push('Z');
        } else {
            out.push_str(&value.format("%:z").to_string());
        }
        serializer.serialize_str(&out)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Timestamp, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        DateTime::parse_from_rfc3339(&value).map_err(serde::de::Error::custom)
    }

    use chrono::DateTime;
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use std::fs;

    fn at(second: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 7, 16, 12, 0, second)
            .single()
            .unwrap()
    }

    fn track() -> Track {
        Track {
            path: "/music/one.flac".into(),
            name: "One".into(),
            artist: "Metallica".into(),
            album: "Justice".into(),
        }
    }

    #[test]
    fn record_persist_and_summaries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state/stats.json");
        let mut store = load(&path).unwrap();
        let now = at(0);
        store.start(track(), now);
        store.listen(Duration::milliseconds(1500), now);
        store.finish(true, now);
        store.start(track(), now + Duration::minutes(1));
        store.listen(Duration::seconds(2), now);
        store.finish(false, now);

        let summary = store.period(1, now);
        assert_eq!(summary.plays, 2);
        assert_eq!(summary.completions, 1);
        assert_eq!(summary.skips, 1);
        assert_eq!(summary.listening_seconds, 3);
        let artist = store.artist("metal");
        assert_eq!(artist.plays, 2);
        assert_eq!(artist.top.len(), 1);

        store.save().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let loaded = load(&path).unwrap();
        let got = loaded.artist("Metallica");
        assert_eq!(got.plays, 2);
        assert_eq!(got.listening_seconds, 3);
    }

    #[test]
    fn start_switch_counts_skip_and_listen_clamp() {
        let mut store = load("").unwrap();
        let now = at(0);
        store.start(
            Track {
                path: "a".into(),
                name: "A".into(),
                ..Track::default()
            },
            now,
        );
        store.listen(Duration::seconds(20), now);
        store.start(
            Track {
                path: "b".into(),
                name: "B".into(),
                ..Track::default()
            },
            now,
        );
        let got = store.artist("");
        assert_eq!(got.skips, 1);
        assert_eq!(got.listening_seconds, 2);
        assert_eq!(got.plays, 2);
    }

    #[test]
    fn save_attempts_are_rate_limited() {
        let mut store = load("").unwrap();
        let now = now();
        store.start(
            Track {
                path: "a".into(),
                name: "A".into(),
                ..Track::default()
            },
            now,
        );
        assert!(!store.should_save(now + Duration::seconds(30)));
        assert!(store.should_save(now + Duration::minutes(1)));
        assert!(!store.should_save(now + Duration::minutes(1) + Duration::seconds(1)));
    }

    #[test]
    fn restart_same_track_counts_new_play() {
        let mut store = load("").unwrap();
        let now = at(0);
        store.start(track(), now);
        store.restart(track(), now + Duration::seconds(1));
        let got = store.artist("");
        assert_eq!(got.plays, 2);
        assert_eq!(got.skips, 1);
    }

    #[test]
    fn listening_partial_decode_cannot_corrupt_live_state() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stats.json");
        let partial = br#"{"version":1,"tracks":{"injected":{"path":"injected"}},"days":"#;
        fs::write(&path, partial).unwrap();

        assert!(load(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), partial);
    }

    #[test]
    fn json_shape_matches_go_and_normalizes_version_zero() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stats.json");
        fs::write(&path, r#"{"version":0,"tracks":null,"days":null}"#).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.data.version, VERSION);
        assert!(loaded.data.tracks.is_empty());
        assert!(loaded.data.days.is_empty());

        let value = serde_json::to_value(TrackStats::new(Track {
            path: "a".into(),
            name: "A".into(),
            ..Track::default()
        }))
        .unwrap();
        assert_eq!(value["path"], "a");
        assert_eq!(value["name"], "A");
        assert_eq!(value["last_played"], "0001-01-01T00:00:00Z");
        assert!(value.get("artist").is_none());
        assert!(value.get("album").is_none());
        assert_eq!(value["listening_seconds"], 0);
    }

    #[test]
    fn today_week_and_all_time_have_go_semantics() {
        let mut store = load("").unwrap();
        let now = at(0);
        for days_ago in [0, 2, 8] {
            let when = now - Duration::days(days_ago);
            store.start(track(), when);
            store.listen(Duration::seconds(1), when);
            store.finish(true, when);
        }
        assert_eq!(store.today(now).plays, 1);
        assert_eq!(store.week(now).plays, 2);
        assert_eq!(store.all_time().plays, 3);
        assert_eq!(store.week(now).listening_seconds, 2);
    }

    #[test]
    fn remainder_is_carried_but_reset_on_finish() {
        let mut store = load("").unwrap();
        let now = at(0);
        store.start(track(), now);
        store.listen(Duration::milliseconds(600), now);
        store.listen(Duration::milliseconds(600), now);
        assert_eq!(store.today(now).listening_seconds, 1);
        store.finish(false, now);
        store.start(track(), now);
        store.listen(Duration::milliseconds(600), now);
        assert_eq!(store.today(now).listening_seconds, 1);
    }

    #[test]
    fn unsupported_version_is_an_error_and_preserves_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stats.json");
        let raw = br#"{"version":2,"tracks":{},"days":{}}"#;
        fs::write(&path, raw).unwrap();
        let err = load(&path).unwrap_err();
        assert!(matches!(err, ListenError::UnsupportedVersion(2)));
        assert!(err.to_string().contains("2"));
        assert_eq!(fs::read(&path).unwrap(), raw);
    }
}
