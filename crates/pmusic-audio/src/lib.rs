//! pmusic ses çekirdeği.
//!
//! Go sürümündeki `internal/player` paketinin karşılığı: `faiface/beep` +
//! `oto` yerine `rodio` 0.23 (çözücü olarak Symphonia). Dışa vuran davranış
//! aynı: oynat/durdur, duraklat, ileri-geri sar, ses düzeyi, ilerleme.
//!
//! Tek fark tamamlanma bildirimi: beep'in `Callback` düğümü yerine parça
//! bitince `poll_finished()` bir kez `true` döner. TUI her tikte bunu yoklar,
//! böylece sıradaki parçaya geçiş aynı yerde kalır.

pub mod player;

pub use player::{AudioError, AudioInfo, Player, State, probe};
