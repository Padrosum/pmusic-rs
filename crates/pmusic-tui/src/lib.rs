//! pmusic terminal arayüzü.
//!
//! Go sürümündeki `internal/ui` paketinin karşılığı. Bubble Tea'nin Elm
//! döngüsü yerine immediate-mode: `App` durumu + `render` + olay güdümlü
//! döngü (`wake`). Ekran yalnız bir şey değişince yeniden çizilir.
//! Oynatma `pmusic-audio` üzerinden, kalıcılık `pmusic-core` üzerinden.

pub mod app;
pub mod artwork;
pub mod bench;
#[cfg(feature = "games")]
pub mod blackjack;
pub mod command;
pub mod inhibit;
pub mod keys;
pub mod mpris;
pub mod probe;
pub mod render;
pub mod run;
pub mod theme;
pub mod ui;
pub mod wake;
pub mod watch;

pub use app::{App, Panel};
pub use run::run;
pub use theme::{Styles, Theme};
