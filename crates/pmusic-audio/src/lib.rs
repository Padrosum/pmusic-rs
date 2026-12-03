//! pmusic ses çekirdeği.
//!
//! Go sürümündeki `internal/player` paketinin karşılığı: `faiface/beep` +
//! `oto` yerine `rodio` 0.23 (çözücü olarak Symphonia). Dışa vuran davranış
//! aynı: oynat/durdur, duraklat, ileri-geri sar, ses düzeyi, ilerleme.
//!
//! Tek fark tamamlanma bildirimi: beep'in `Callback` düğümü yerine parça
//! bitince `poll_finished()` bir kez `true` döner. TUI bunu yoklar, böylece
//! sıradaki parçaya geçiş aynı yerde kalır.
//!
//! Ses cihazı tembel açılır ve boşta kalınca kapatılır
//! ([`player::DEVICE_IDLE_RELEASE`]); açık akış hiçbir şey çalmasa da ses
//! sunucusunu sürekli uyandırır.

pub mod player;

pub use player::{
    AudioError, AudioInfo, AudioOptions, DEVICE_IDLE_RELEASE, DecodeProfile, GainMode,
    PRELOAD_LEAD, Player, State, TrackEnd, probe, profile_decode,
};
