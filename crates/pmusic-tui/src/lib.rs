//! pmusic terminal arayüzü.
//!
//! Go sürümündeki `internal/ui` paketinin karşılığı. Bubble Tea'nin Elm
//! döngüsü yerine immediate-mode: `App` durumu + `render` + olay döngüsü.
//! Oynatma `pmusic-audio` üzerinden, kalıcılık `pmusic-core` üzerinden.

pub mod app;
pub mod artwork;
pub mod blackjack;
pub mod command;
pub mod inhibit;
pub mod keys;
pub mod probe;
pub mod render;
pub mod run;
pub mod theme;

pub use app::{App, Panel};
pub use run::run;
pub use theme::{Styles, Theme};
