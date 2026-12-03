//! Lua 5.1 eklenti köprüsü (`mlua` vendored).
//!
//! Go `internal/lua` API'sinin tek iş parçacığında sahiplenilen karşılığı.
//! `Lua` ve callback'ler `Send` olmadığı için `Engine` bilerek `!Send` kalır;
//! TUI ana olay döngüsünden eşzamanlı çağrılır.

//!
//! `lua` özelliği kapalı derlemede [`Engine`] aynı arayüzü sunar ama betik
//! çalıştırmaz: tema varsayılan kalır, kancalar hiçbir şey yapmaz ve `load`
//! [`LuaError::Disabled`] döner.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[cfg(feature = "lua")]
mod engine;
#[cfg(feature = "lua")]
pub use engine::Engine;

#[cfg(not(feature = "lua"))]
mod stub;
#[cfg(not(feature = "lua"))]
pub use stub::Engine;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Theme {
    pub accent: String,
    pub dim: String,
    pub selected_bg: String,
    pub now_playing: String,
    pub border: String,
    pub border_active: String,
    pub title: String,
    pub status_bg: String,
    pub panel_bg: String,
    pub key: String,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            accent: "#8AADF4".into(),
            dim: "#5B6078".into(),
            selected_bg: "#363A4F".into(),
            now_playing: "#A6DA95".into(),
            border: "#494D64".into(),
            border_active: "#8AADF4".into(),
            title: "#F5A97F".into(),
            status_bg: "#1E2030".into(),
            panel_bg: "#24273A".into(),
            key: "#C6A0F6".into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CurrentTrack {
    pub name: String,
    pub path: String,
    pub folder: String,
}

#[derive(Debug, thiserror::Error)]
pub enum LuaError {
    #[error("Lua yapılandırma yolu belirlenemedi")]
    ConfigPath,
    #[error("Lua dosyası okunamadı {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("Lua betiği başarısız {path}: {reason}")]
    Script { path: PathBuf, reason: String },
    #[error("Lua API hatası: {0}")]
    Api(String),
    #[error("bu derleme Lua desteği olmadan yapıldı (lua özelliği kapalı)")]
    Disabled,
}

pub(crate) fn default_config_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("pmusic"))
}
