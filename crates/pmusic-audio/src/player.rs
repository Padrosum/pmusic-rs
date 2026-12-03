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

/// Çözme maliyeti ölçümü; bkz. [`profile_decode`].
#[derive(Clone, Debug, PartialEq)]
pub struct DecodeProfile {
    /// Parçanın çalma süresi.
    pub audio: Duration,
    pub sample_rate: u32,
    pub channels: u16,
    /// Yalnız çözme (tüm örnekler).
    pub decode: Duration,
    /// Çözme + hedef hıza ve stereoya yeniden örnekleme.
    pub decode_resample: Duration,
    pub target_rate: u32,
}

impl DecodeProfile {
    /// Gerçek zamanda çalarken tek çekirdekte harcanan pay (%).
    pub fn decode_cpu_percent(&self) -> f64 {
        percent(self.decode, self.audio)
    }

    pub fn resample_cpu_percent(&self) -> f64 {
        percent(self.decode_resample.saturating_sub(self.decode), self.audio)
    }
}

fn percent(cost: Duration, audio: Duration) -> f64 {
    if audio.is_zero() {
        return 0.0;
    }
    cost.as_secs_f64() / audio.as_secs_f64() * 100.0
}

/// Dosyayı çalmadan baştan sona çözer; çözücü ile yeniden örnekleyicinin
/// maliyetini ayrı ayrı ölçer. `target_rate` kaynakla aynıysa yeniden
/// örnekleme yalnız kanal düzenidir.
pub fn profile_decode(
    path: impl AsRef<Path>,
    target_rate: u32,
) -> Result<DecodeProfile, AudioError> {
    let path = path.as_ref();
    let open = || -> Result<Decoder<std::io::BufReader<File>>, AudioError> {
        let file = File::open(path).map_err(|source| AudioError::Open {
            path: path.to_path_buf(),
            source,
        })?;
        Decoder::try_from(file).map_err(|err| AudioError::Decode {
            path: path.to_path_buf(),
            reason: err.to_string(),
        })
    };

    let decoder = open()?;
    let sample_rate = decoder.sample_rate().get();
    let channels = decoder.channels().get();
    let started = Instant::now();
    let mut samples = 0u64;
    let mut sink = 0f32;
    for sample in decoder {
        samples += 1;
        sink += sample;
    }
    let decode = started.elapsed();
    std::hint::black_box(sink);

    let target = std::num::NonZero::new(target_rate.max(1)).expect("sıfır değil");
    let stereo = std::num::NonZero::new(2).expect("sıfır değil");
    let started = Instant::now();
    let mut sink = 0f32;
    for sample in rodio::source::UniformSourceIterator::new(open()?, stereo, target) {
        sink += sample;
    }
    let decode_resample = started.elapsed();
    std::hint::black_box(sink);

    let frames = samples / u64::from(channels.max(1));
    Ok(DecodeProfile {
        audio: Duration::from_secs_f64(frames as f64 / f64::from(sample_rate.max(1))),
        sample_rate,
        channels,
        decode,
        decode_resample,
        target_rate,
    })
}

/// Boşta (durmuş ya da duraklatılmış) kalan cihaz akışı bu süreden sonra
/// kapatılır. Açık akış hiçbir şey çalmasa bile ses sunucusunu saniyede yüzden
/// fazla uyandırır; düşük güçlü sistemlerde bu boşta CPU'nun ana kaynağıdır.
pub const DEVICE_IDLE_RELEASE: Duration = Duration::from_secs(15);

/// Ses cihazı ayarları.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioOptions {
    /// Cihaz tamponu (ms). Büyük tampon düşük donanımda takılmayı önler ve
    /// ses geri çağrısını daha seyrek uyandırır; karşılığında duraklat/sar
    /// tepkisi bu kadar gecikir. 20–1000 arasına kırpılır.
    pub buffer_ms: u32,
    /// Cihazı parçanın örnekleme hızıyla aç (cihaz destekliyorsa); böylece
    /// süreç içinde yeniden örnekleme yapılmaz.
    pub match_sample_rate: bool,
    /// ReplayGain etiketlerine göre ses düzeyi eşitleme.
    pub replay_gain: GainMode,
}

/// ReplayGain kipi. Etiketi olmayan dosyanın sesi hiçbir kipte değişmez.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GainMode {
    Off,
    /// Parça kazancı; yoksa albüm kazancı.
    #[default]
    Track,
    /// Albüm kazancı; yoksa parça kazancı.
    Album,
}

impl GainMode {
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "off" | "none" => Some(GainMode::Off),
            "track" => Some(GainMode::Track),
            "album" => Some(GainMode::Album),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            GainMode::Off => "off",
            GainMode::Track => "track",
            GainMode::Album => "album",
        }
    }

    /// Dosya için uygulanacak doğrusal çarpan (1.0 = değişmez).
    pub fn factor_for(self, path: &Path) -> f32 {
        let album = match self {
            GainMode::Off => return 1.0,
            GainMode::Track => false,
            GainMode::Album => true,
        };
        pmusic_core::meta::replay_gain(path)
            .factor(album)
            .unwrap_or(1.0)
    }
}

/// ReplayGain çarpanı uygulanmış çözücü.
type GainSource = rodio::source::Amplify<Decoder<std::io::BufReader<File>>>;

/// Parça sonu yoklamasının sonucu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrackEnd {
    /// Çalan parça sürüyor.
    None,
    /// Parça bitti ve sırada bir şey yok; akış kapandı.
    Finished,
    /// Parça bitti, önceden yüklenen parça boşluksuz başladı.
    Advanced(PathBuf),
}

/// Sıradaki parça, bitişe bu kadar kala önceden yüklenir.
pub const PRELOAD_LEAD: Duration = Duration::from_secs(4);

impl Default for AudioOptions {
    fn default() -> Self {
        Self {
            buffer_ms: 100,
            match_sample_rate: true,
            replay_gain: GainMode::Track,
        }
    }
}

impl AudioOptions {
    pub const MIN_BUFFER_MS: u32 = 20;
    pub const MAX_BUFFER_MS: u32 = 1000;

    /// Verilen örnekleme hızında tampon uzunluğu (kare).
    pub fn buffer_frames(&self, sample_rate: u32) -> u32 {
        let ms = self
            .buffer_ms
            .clamp(Self::MIN_BUFFER_MS, Self::MAX_BUFFER_MS);
        (u64::from(sample_rate) * u64::from(ms) / 1000).max(64) as u32
    }
}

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
    options: AudioOptions,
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
    /// Aynı akışa eklenmiş sıradaki parça (gapless).
    next: Option<(PathBuf, Duration)>,
}

impl Player {
    /// Oynatıcıyı kurar. Ses cihazı ilk çalmada açılır; bu yüzden cihaz
    /// hatası burada değil `play` sırasında görünür.
    pub fn new() -> Result<Self, AudioError> {
        Self::with_options(AudioOptions::default())
    }

    /// Ayarlı kurulum; bkz. [`AudioOptions`].
    pub fn with_options(options: AudioOptions) -> Result<Self, AudioError> {
        Ok(Self {
            device: None,
            options,
            sink: None,
            state: State::Stopped,
            volume: 1.0,
            total: Duration::ZERO,
            path: None,
            finished: false,
            closed: false,
            idle_since: None,
            suspended_at: None,
            next: None,
        })
    }

    /// Ses cihazının şu an açık olup olmadığı.
    pub fn device_open(&self) -> bool {
        self.device.is_some()
    }

    /// Açık cihazın örnekleme hızı (Hz).
    pub fn device_sample_rate(&self) -> Option<u32> {
        self.device
            .as_ref()
            .map(|device| device.config().sample_rate().get())
    }

    pub fn options(&self) -> AudioOptions {
        self.options
    }

    /// Ayarları değiştirir; açık cihaz bir sonraki açılışta yeni ayarla kurulur.
    pub fn set_options(&mut self, options: AudioOptions) {
        self.options = options;
    }

    /// Cihazı açar. `rate` verilmişse ve ayarlar izin veriyorsa cihaz o hızda
    /// açılır; açık cihaz başka hızdaysa ve yeni hız destekleniyorsa yeniden
    /// açılır.
    fn ensure_device(&mut self, rate: Option<u32>) -> Result<&MixerDeviceSink, AudioError> {
        let wanted = rate.filter(|_| self.options.match_sample_rate);
        if let (Some(wanted), Some(current)) = (wanted, self.device_sample_rate())
            && wanted != current
            && default_device_supports(wanted)
        {
            self.sink = None;
            self.device = None;
        }
        if self.device.is_none() {
            let mut device = open_device(wanted, self.options)
                .or_else(|_| rodio::DeviceSinkBuilder::open_default_sink())
                .map_err(|err| AudioError::Device(err.to_string()))?;
            // Cihaz düşerken rodio'nun kendi uyarısını kapat; hata yönetimi bizde.
            device.log_on_drop(false);
            self.device = Some(device);
        }
        Ok(self.device.as_ref().expect("cihaz az önce açıldı"))
    }

    /// Dosyayı açar, çözücüyü ve ReplayGain çarpanını hazırlar.
    fn decode(&self, path: &Path) -> Result<(GainSource, Duration, u32), AudioError> {
        let ext = path
            .extension()
            .map(|ext| format!(".{}", ext.to_string_lossy().to_lowercase()))
            .unwrap_or_default();
        if !SUPPORTED_EXTS.contains(&ext.as_str()) {
            return Err(AudioError::UnsupportedFormat(ext));
        }
        let file = File::open(path).map_err(|source| AudioError::Open {
            path: path.to_path_buf(),
            source,
        })?;
        let decoder = Decoder::try_from(file).map_err(|err| AudioError::Decode {
            path: path.to_path_buf(),
            reason: err.to_string(),
        })?;
        let total = decoder.total_duration().unwrap_or_default();
        let rate = decoder.sample_rate().get();
        let factor = self.options.replay_gain.factor_for(path);
        Ok((decoder.amplify(factor), total, rate))
    }

    /// Dosyayı çözüp yeni bir akışa bağlar; `start_at` verilirse oraya sarar.
    fn open_stream(
        &mut self,
        path: &Path,
        start_at: Option<Duration>,
    ) -> Result<(rodio::Player, Duration), AudioError> {
        let (decoder, total, rate) = self.decode(path)?;

        // Önceki akışı bırak: `rodio::Player` düşünce kaynak da kesilir.
        self.sink = None;
        self.next = None;

        let volume = self.volume;
        let sink = rodio::Player::connect_new(self.ensure_device(Some(rate))?.mixer());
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

    /// Sıradaki parçayı çalan akışın arkasına ekler; çalan parça bitince
    /// arada sessizlik olmadan başlar ve [`Player::poll_end`]
    /// [`TrackEnd::Advanced`] döner. Çalan parça yoksa ya da zaten bir parça
    /// yüklüyse hiçbir şey yapmaz.
    ///
    /// Örnekleme hızı farklıysa karıştırıcı yeniden örnekler; cihaz yeniden
    /// açılmaz (açılırsa boşluk olurdu).
    pub fn preload(&mut self, path: impl AsRef<Path>) -> Result<(), AudioError> {
        if self.closed {
            return Err(AudioError::Closed);
        }
        if self.next.is_some() || self.suspended_at.is_some() || self.sink.is_none() {
            return Ok(());
        }
        let path = path.as_ref().to_path_buf();
        let (decoder, total, _) = self.decode(&path)?;
        if let Some(sink) = self.sink.as_ref() {
            sink.append(decoder);
            self.next = Some((path, total));
        }
        Ok(())
    }

    /// Önceden yüklenmiş sıradaki parça.
    pub fn preloaded(&self) -> Option<&Path> {
        self.next.as_ref().map(|(path, _)| path.as_path())
    }

    /// Oynatmayı durdurur ve akışı kapatır.
    pub fn stop(&mut self) {
        self.next = None;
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
        // Yüklenen sıradaki parça akışla birlikte gider; gerekirse yeniden yüklenir.
        self.next = None;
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

    /// Parça kendiliğinden bittiyse bir kez `true` döner; önceden yüklenmiş
    /// parçaya geçiş de bitiş sayılır (ayrımı için [`Player::poll_end`]).
    pub fn poll_finished(&mut self) -> bool {
        self.poll_end() != TrackEnd::None
    }

    /// Parça sonu: sürüyor, bitti ya da yüklenen parçaya boşluksuz geçildi.
    ///
    /// Cihaz burada kapatılmaz: sıradaki parça aynı akışla başlar; kimse
    /// başlatmazsa boşta süresi dolunca kapanır.
    pub fn poll_end(&mut self) -> TrackEnd {
        if self.finished {
            return TrackEnd::None;
        }
        let Some(sink) = self.sink.as_ref() else {
            return TrackEnd::None;
        };
        if self.state != State::Playing {
            return TrackEnd::None;
        }
        if self.next.is_some() && sink.len() == 1 {
            let (path, total) = self.next.take().expect("az önce bakıldı");
            self.path = Some(path.clone());
            self.total = total;
            return TrackEnd::Advanced(path);
        }
        if !sink.empty() {
            return TrackEnd::None;
        }

        self.sink = None;
        self.state = State::Stopped;
        self.total = Duration::ZERO;
        self.path = None;
        self.finished = true;
        self.next = None;
        self.mark_idle();
        TrackEnd::Finished
    }
}

fn default_output_device() -> Option<rodio::Device> {
    use rodio::cpal::traits::HostTrait;
    rodio::cpal::default_host().default_output_device()
}

/// Cihaz bu hızı herhangi bir yapılandırmada destekliyor mu?
fn device_supports(device: &rodio::Device, rate: u32) -> bool {
    rodio::DeviceTrait::supported_output_configs(device)
        .map(|mut configs| {
            configs
                .any(|config| (config.min_sample_rate()..=config.max_sample_rate()).contains(&rate))
        })
        .unwrap_or(false)
}

fn default_device_supports(rate: u32) -> bool {
    default_output_device().is_some_and(|device| device_supports(&device, rate))
}

/// Varsayılan cihazı istenen hız (destekleniyorsa) ve tamponla açar.
fn open_device(
    rate: Option<u32>,
    options: AudioOptions,
) -> Result<MixerDeviceSink, rodio::DeviceSinkError> {
    let device = default_output_device().ok_or(rodio::DeviceSinkError::NoDevice)?;
    let default_rate = rodio::DeviceTrait::default_output_config(&device)
        .map(|config| config.sample_rate())
        .unwrap_or(48_000);
    let chosen = rate
        .filter(|rate| *rate != default_rate && device_supports(&device, *rate))
        .unwrap_or(default_rate);
    let mut builder = rodio::DeviceSinkBuilder::from_device(device)?;
    if let Some(rate) = std::num::NonZero::new(chosen) {
        builder = builder.with_sample_rate(rate);
    }
    builder
        .with_buffer_size(rodio::cpal::BufferSize::Fixed(
            options.buffer_frames(chosen),
        ))
        .open_stream()
}

impl Drop for Player {
    fn drop(&mut self) {
        self.sink = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_decode_measures_audio_length() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        write_silent_wav(&path, 2);
        let profile = profile_decode(&path, 48_000).unwrap();
        assert_eq!(profile.sample_rate, 8_000);
        assert_eq!(profile.channels, 1);
        assert!((profile.audio.as_secs_f64() - 2.0).abs() < 0.01);
        assert!(profile.decode_resample >= Duration::ZERO);
    }

    #[test]
    fn buffer_frames_follow_rate_and_are_clamped() {
        let options = AudioOptions::default();
        assert_eq!(options.buffer_frames(48_000), 4_800);
        assert_eq!(options.buffer_frames(44_100), 4_410);
        let tiny = AudioOptions {
            buffer_ms: 1,
            ..options
        };
        assert_eq!(tiny.buffer_frames(48_000), 960, "en az 20 ms");
        let huge = AudioOptions {
            buffer_ms: 10_000,
            ..options
        };
        assert_eq!(huge.buffer_frames(48_000), 48_000, "en çok 1 sn");
    }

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

    #[test]
    #[ignore = "ses cihazı gerektirir"]
    fn preloaded_track_starts_without_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("bir.wav");
        let second = dir.path().join("iki.wav");
        write_silent_wav(&first, 1);
        write_silent_wav(&second, 2);

        let mut player = Player::new().unwrap();
        player.play(&first).unwrap();
        player.preload(&second).unwrap();
        assert_eq!(player.preloaded(), Some(second.as_path()));
        player.preload(&first).unwrap();
        assert_eq!(
            player.preloaded(),
            Some(second.as_path()),
            "tek parça yüklenir"
        );
        player.seek_to(Duration::from_millis(900));

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut end = TrackEnd::None;
        while Instant::now() < deadline {
            end = player.poll_end();
            if end != TrackEnd::None {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(end, TrackEnd::Advanced(second.clone()));
        assert_eq!(player.state(), State::Playing);
        assert_eq!(player.current_path(), Some(second.as_path()));
        assert!(player.preloaded().is_none());
        let (_, elapsed, total) = player.progress();
        assert!(total >= Duration::from_secs(2));
        assert!(
            elapsed < Duration::from_millis(600),
            "konum sıfırdan: {elapsed:?}"
        );

        // İkinci parça bitince sırada bir şey yok.
        player.seek_to(Duration::from_millis(1900));
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && player.poll_end() == TrackEnd::None {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(player.state(), State::Stopped);
    }

    #[test]
    #[ignore = "ses cihazı gerektirir"]
    fn stop_and_new_play_drop_the_preloaded_track() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("bir.wav");
        write_silent_wav(&first, 2);
        let mut player = Player::new().unwrap();
        player.preload(&first).unwrap();
        assert!(player.preloaded().is_none(), "çalan yokken yüklenmez");
        player.play(&first).unwrap();
        player.preload(&first).unwrap();
        player.play(&first).unwrap();
        assert!(player.preloaded().is_none());
        player.preload(&first).unwrap();
        player.stop();
        assert!(player.preloaded().is_none());
    }

    #[test]
    fn replay_gain_modes() {
        assert_eq!(GainMode::parse("ALBUM"), Some(GainMode::Album));
        assert_eq!(GainMode::parse("off"), Some(GainMode::Off));
        assert_eq!(GainMode::parse("loud"), None);
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let mut names = vec!["rg.mp3", "rg.flac"];
        if cfg!(feature = "formats") {
            names.push("rg.ogg");
        }
        for name in names {
            let path = fixtures.join(name);
            let track = GainMode::Track.factor_for(&path);
            assert!(
                (track - 10f32.powf(-6.5 / 20.0)).abs() < 1e-3,
                "{name}: {track}"
            );
            // +3 dB ister ama tepe 0.9: kırpılmasın diye 1/0.9.
            let album = GainMode::Album.factor_for(&path);
            assert!((album - 1.0 / 0.9).abs() < 1e-3, "{name}: {album}");
            assert_eq!(GainMode::Off.factor_for(&path), 1.0);
        }
        assert_eq!(
            GainMode::Track.factor_for(&fixtures.join("tone.m4a")),
            1.0,
            "etiketsiz"
        );
    }
}
