//! Oynatıcı: cihaz akışı, kuyruk, sar ve ses düzeyi denetimi.

use rodio::{Decoder, MixerDeviceSink, Source};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pmusic_core::library::SUPPORTED_EXTS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("ses cihazı açılamadı: {0}")]
    Device(String),
    #[error("desteklenmeyen ses biçimi: {0}")]
    UnsupportedFormat(String),
    #[error("dosya açılamadı {path}: {source}")]
    Open {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("çözülemedi {path}: {reason}")]
    Decode { path: PathBuf, reason: String },
    #[error("oynatıcı kapatıldı")]
    Closed,
}

/// Bir dosyanın çözücüden okunan künyesi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioInfo {
    pub duration: Option<Duration>,
    pub sample_rate: u32,
    pub channels: u16,
}

/// Dosyayı oynatmadan çözer; süre ve biçim bilgisini verir.
pub fn probe(path: impl AsRef<Path>) -> Result<AudioInfo, AudioError> {
    let path = path.as_ref();
    let file = File::open(path).map_err(|source| AudioError::Open {
        path: path.to_path_buf(),
        source,
    })?;
    let decoder = Decoder::try_from(file).map_err(|err| AudioError::Decode {
        path: path.to_path_buf(),
        reason: err.to_string(),
    })?;

    Ok(AudioInfo {
        duration: decoder.total_duration(),
        sample_rate: decoder.sample_rate().get(),
        channels: decoder.channels().get(),
    })
}

/// Boşta (durmuş ya da duraklatılmış) kalan cihaz akışı bu süreden sonra
/// kapatılır. Açık akış hiçbir şey çalmasa bile ses sunucusunu saniyede yüzden
/// fazla uyandırır; düşük güçlü sistemlerde bu boşta CPU'nun ana kaynağıdır.
pub const DEVICE_IDLE_RELEASE: Duration = Duration::from_secs(15);

/// Cihaz akışını tutan oynatıcı.
///
/// `rodio::Player` (eski adıyla `Sink`) parça başına yeniden kurulur; böylece
/// `stop` sonrası kuyruk durumu taşınmaz ve `get_pos` sıfırdan başlar.
///
/// Ses cihazı tembel açılır: ilk `play` çağrısında açılır ve
/// [`DEVICE_IDLE_RELEASE`] kadar boşta kaldıktan sonra
/// [`Player::release_idle_device`] ile kapatılır. Duraklatılmış parça
/// kapatılırken konumu saklanır; `resume` cihazı yeniden açıp aynı yerden
/// sürdürür.
pub struct Player {
    device: Option<MixerDeviceSink>,
    sink: Option<rodio::Player>,
    state: State,
    volume: f32,
    total: Duration,
    path: Option<PathBuf>,
    finished: bool,
    closed: bool,
    /// Cihaz açık ama ses üretilmiyor: bu andan beri boşta.
    idle_since: Option<Instant>,
    /// Duraklatılmış parçanın cihaz kapatılırken saklanan konumu.
    suspended_at: Option<Duration>,
}

impl Player {
    /// Oynatıcıyı kurar. Ses cihazı ilk çalmada açılır; bu yüzden cihaz
    /// hatası burada değil `play` sırasında görünür.
    pub fn new() -> Result<Self, AudioError> {
        Ok(Self {
            device: None,
            sink: None,
            state: State::Stopped,
            volume: 1.0,
            total: Duration::ZERO,
            path: None,
            finished: false,
            closed: false,
            idle_since: None,
            suspended_at: None,
        })
    }

    /// Ses cihazının şu an açık olup olmadığı.
    pub fn device_open(&self) -> bool {
        self.device.is_some()
    }

    fn ensure_device(&mut self) -> Result<&MixerDeviceSink, AudioError> {
        if self.device.is_none() {
            let mut device = rodio::DeviceSinkBuilder::open_default_sink()
                .map_err(|err| AudioError::Device(err.to_string()))?;
            // Cihaz düşerken rodio'nun kendi uyarısını kapat; hata yönetimi bizde.
            device.log_on_drop(false);
            self.device = Some(device);
        }
        Ok(self.device.as_ref().expect("cihaz az önce açıldı"))
    }

    /// Dosyayı çözüp yeni bir akışa bağlar; `start_at` verilirse oraya sarar.
    fn open_stream(
        &mut self,
        path: &Path,
        start_at: Option<Duration>,
    ) -> Result<(rodio::Player, Duration), AudioError> {
        let file = File::open(path).map_err(|source| AudioError::Open {
            path: path.to_path_buf(),
            source,
        })?;
        let decoder = Decoder::try_from(file).map_err(|err| AudioError::Decode {
            path: path.to_path_buf(),
            reason: err.to_string(),
        })?;
        let total = decoder.total_duration().unwrap_or_default();

        // Önceki akışı bırak: `rodio::Player` düşünce kaynak da kesilir.
        self.sink = None;

        let volume = self.volume;
        let sink = rodio::Player::connect_new(self.ensure_device()?.mixer());
        sink.set_volume(volume);
        sink.append(decoder);
        if let Some(position) = start_at.filter(|position| !position.is_zero()) {
            let upper = total.saturating_sub(Duration::from_millis(1));
            let _ = sink.try_seek(if total.is_zero() {
                position
            } else {
                position.min(upper)
            });
        }
        Ok((sink, total))
    }

    /// Yeni parçayı baştan çalar; önceki akışı kapatır.
    pub fn play(&mut self, path: impl AsRef<Path>) -> Result<(), AudioError> {
        if self.closed {
            return Err(AudioError::Closed);
        }

        let path = path.as_ref().to_path_buf();
        let ext = path
            .extension()
            .map(|ext| format!(".{}", ext.to_string_lossy().to_lowercase()))
            .unwrap_or_default();
        if !SUPPORTED_EXTS.contains(&ext.as_str()) {
            return Err(AudioError::UnsupportedFormat(ext));
        }

        let (sink, total) = self.open_stream(&path, None)?;
        self.sink = Some(sink);
        self.state = State::Playing;
        self.total = total;
        self.path = Some(path);
        self.finished = false;
        self.idle_since = None;
        self.suspended_at = None;
        Ok(())
    }

    /// Oynatmayı durdurur ve akışı kapatır.
    pub fn stop(&mut self) {
        self.sink = None;
        self.state = State::Stopped;
        self.total = Duration::ZERO;
        self.path = None;
        self.finished = false;
        self.suspended_at = None;
        self.mark_idle();
    }

    pub fn close(&mut self) {
        self.stop();
        self.device = None;
        self.idle_since = None;
        self.closed = true;
    }

    fn mark_idle(&mut self) {
        self.idle_since = self.device.as_ref().map(|_| Instant::now());
    }

    pub fn toggle_pause(&mut self) {
        match self.state {
            State::Playing => {
                self.pause();
            }
            State::Paused => {
                self.resume();
            }
            State::Stopped => {}
        }
    }

    /// Duraklatır; çalınacak bir şey yoksa `false`.
    pub fn pause(&mut self) -> bool {
        if self.suspended_at.is_some() {
            return true;
        }
        let Some(sink) = self.sink.as_ref() else {
            return false;
        };
        sink.pause();
        self.state = State::Paused;
        self.mark_idle();
        true
    }

    /// Duraklatılmışsa devam ettirir; çalınacak bir şey yoksa `false`.
    ///
    /// Cihaz boşta kaldığı için kapatılmışsa yeniden açılır ve parça saklanan
    /// konumdan sürer. Cihaz açılamazsa parça duraklatılmış kalır.
    pub fn resume(&mut self) -> bool {
        if let Some(position) = self.suspended_at {
            let Some(path) = self.path.clone() else {
                return false;
            };
            match self.open_stream(&path, Some(position)) {
                Ok((sink, total)) => {
                    self.sink = Some(sink);
                    if !total.is_zero() {
                        self.total = total;
                    }
                    self.suspended_at = None;
                }
                Err(_) => return false,
            }
        }
        let Some(sink) = self.sink.as_ref() else {
            return false;
        };
        sink.play();
        self.state = State::Playing;
        self.idle_since = None;
        true
    }

    /// Cihaz [`DEVICE_IDLE_RELEASE`] süresince boşta kaldıysa kapatılacağı an.
    pub fn idle_release_at(&self) -> Option<Instant> {
        self.device.as_ref()?;
        self.idle_since.map(|since| since + DEVICE_IDLE_RELEASE)
    }

    /// Boşta süresi dolduysa ses cihazını kapatır; kapattıysa `true`.
    ///
    /// Duraklatılmış parçanın konumu saklanır, durum `Paused` kalır.
    pub fn release_idle_device(&mut self, now: Instant) -> bool {
        match self.idle_release_at() {
            Some(at) if now >= at => {}
            _ => return false,
        }
        if self.state == State::Paused
            && let Some(sink) = self.sink.as_ref()
        {
            self.suspended_at = Some(sink.get_pos().min(self.total));
        }
        self.sink = None;
        self.device = None;
        self.idle_since = None;
        true
    }

    /// Göreli olarak sarar (`backward` ile geri).
    pub fn seek(&mut self, delta: Duration, backward: bool) -> bool {
        let current = match (self.suspended_at, self.sink.as_ref()) {
            (Some(position), _) => position,
            (None, Some(sink)) => sink.get_pos(),
            (None, None) => return false,
        };
        let target = if backward {
            current.saturating_sub(delta)
        } else {
            current.checked_add(delta).unwrap_or(current)
        };
        self.seek_to(target)
    }

    /// Mutlak konuma sarar; konum parça süresine kırpılır.
    pub fn seek_to(&mut self, position: Duration) -> bool {
        if self.total.is_zero() {
            return false;
        }
        // Parçanın tam sonuna sarmak akışı hemen bitirir; bir milis önce dur.
        let upper = self.total.saturating_sub(Duration::from_millis(1));
        let target = position.min(upper);
        if self.suspended_at.is_some() {
            self.suspended_at = Some(target);
            return true;
        }
        let seeked = match self.sink.as_ref() {
            Some(sink) => sink.try_seek(target).is_ok(),
            None => false,
        };
        if seeked {
            self.finished = false;
        }
        seeked
    }

    /// 0.0–1.0 aralığına kırpılmış ses düzeyi.
    pub fn set_volume(&mut self, value: f32) {
        self.volume = value.clamp(0.0, 1.0);
        if let Some(sink) = self.sink.as_ref() {
            sink.set_volume(self.volume);
        }
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn current_path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn total(&self) -> Duration {
        self.total
    }

    /// (oran, geçen süre, toplam süre); parça yoksa hepsi sıfır.
    pub fn progress(&self) -> (f32, Duration, Duration) {
        if self.total.is_zero() {
            return (0.0, Duration::ZERO, Duration::ZERO);
        }
        let elapsed = match (self.suspended_at, self.sink.as_ref()) {
            (Some(position), _) => position,
            (None, Some(sink)) => sink.get_pos(),
            (None, None) => return (0.0, Duration::ZERO, Duration::ZERO),
        }
        .min(self.total);
        let ratio = (elapsed.as_secs_f32() / self.total.as_secs_f32()).clamp(0.0, 1.0);
        (ratio, elapsed, self.total)
    }

    /// Parça kendiliğinden bittiyse bir kez `true` döner.
    ///
    /// Sıradaki parçaya geçişi tetiklemek için çağrılmalı. Cihaz burada
    /// kapatılmaz: sıradaki parça aynı akışla boşluksuz başlar; kimse
    /// başlatmazsa boşta süresi dolunca kapanır.
    pub fn poll_finished(&mut self) -> bool {
        if self.finished {
            return false;
        }
        let Some(sink) = self.sink.as_ref() else {
            return false;
        };
        if self.state != State::Playing || !sink.empty() {
            return false;
        }

        self.sink = None;
        self.state = State::Stopped;
        self.total = Duration::ZERO;
        self.path = None;
        self.finished = true;
        self.mark_idle();
        true
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.sink = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sessiz WAV üretir: 8 kHz, mono, 16-bit.
    fn write_silent_wav(path: &Path, seconds: u32) {
        let sample_rate = 8_000u32;
        let samples = sample_rate * seconds;
        let data_len = samples * 2;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.resize(bytes.len() + data_len as usize, 0);
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn probe_reads_duration_and_format() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("iki.wav");
        write_silent_wav(&path, 2);

        let info = probe(&path).unwrap();
        let duration = info.duration.expect("WAV süresi bilinmeli");
        assert!(
            duration.abs_diff(Duration::from_secs(2)) < Duration::from_millis(50),
            "süre ~2s olmalı, {duration:?}"
        );
        assert_eq!(info.sample_rate, 8_000);
        assert_eq!(info.channels, 1);
    }

    #[test]
    fn probe_rejects_garbage() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bozuk.mp3");
        std::fs::write(&path, b"not audio").unwrap();
        assert!(matches!(probe(&path), Err(AudioError::Decode { .. })));
    }

    /// Ses cihazı gerektirir; `cargo test -- --ignored` ile çalıştırılır.
    #[test]
    #[ignore = "ses cihazı gerektirir"]
    fn plays_pauses_and_seeks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("uc.wav");
        write_silent_wav(&path, 3);

        let mut player = Player::new().unwrap();
        player.play(&path).unwrap();
        assert_eq!(player.state(), State::Playing);

        player.toggle_pause();
        assert_eq!(player.state(), State::Paused);
        player.toggle_pause();
        assert_eq!(player.state(), State::Playing);

        assert!(player.seek_to(Duration::from_secs(2)));
        std::thread::sleep(Duration::from_millis(120));
        let (_, elapsed, total) = player.progress();
        assert!(
            elapsed >= Duration::from_secs(1),
            "sar sonrası konum {elapsed:?}"
        );
        assert!(total >= Duration::from_secs(3));

        player.stop();
        assert_eq!(player.state(), State::Stopped);
        assert!(player.current_path().is_none());
    }

    #[test]
    fn device_opens_lazily() {
        let player = Player::new().unwrap();
        assert!(!player.device_open(), "cihaz ilk çalmaya kadar açılmamalı");
        assert!(player.idle_release_at().is_none());
    }

    #[test]
    #[ignore = "ses cihazı gerektirir"]
    fn idle_device_is_released_and_pause_position_survives() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bes.wav");
        write_silent_wav(&path, 5);

        let mut player = Player::new().unwrap();
        player.play(&path).unwrap();
        assert!(player.device_open());
        assert!(player.idle_release_at().is_none(), "çalarken boşta değil");

        assert!(player.seek_to(Duration::from_secs(2)));
        std::thread::sleep(Duration::from_millis(150));
        player.pause();
        let paused_at = player.progress().1;
        let release_at = player
            .idle_release_at()
            .expect("duraklatınca boşta sayılır");

        assert!(!player.release_idle_device(release_at - Duration::from_millis(1)));
        assert!(player.release_idle_device(release_at));
        assert!(!player.device_open());
        assert_eq!(player.state(), State::Paused);
        assert_eq!(player.progress().1, paused_at, "konum saklanmalı");

        assert!(player.resume(), "cihaz yeniden açılmalı");
        assert!(player.device_open());
        assert_eq!(player.state(), State::Playing);
        std::thread::sleep(Duration::from_millis(150));
        assert!(player.progress().1 >= paused_at, "kaldığı yerden sürmeli");

        player.stop();
        let release_at = player.idle_release_at().expect("durunca boşta sayılır");
        assert!(player.release_idle_device(release_at));
        assert!(!player.device_open());
    }

    #[test]
    #[ignore = "ses cihazı gerektirir"]
    fn reports_finished_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kisa.wav");
        write_silent_wav(&path, 1);

        let mut player = Player::new().unwrap();
        player.play(&path).unwrap();
        player.seek_to(Duration::from_millis(990));

        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if player.poll_finished() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(player.state(), State::Stopped);
        assert!(!player.poll_finished(), "yalnız bir kez dönmeli");
    }
}
