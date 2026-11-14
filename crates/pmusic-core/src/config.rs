//! Yapılandırma, oynatma kuyruğu ve kalıcı dosya yolları.
//!
//! Go sürümündeki `internal/config` paketinin karşılığı. Dosya biçimleri
//! birebir korunur: `config.json` içinde `music_dir`, `queue.json` içinde
//! `Name`/`Path`/`Ext` alanlı parça listesi.

use crate::library::Track;
use crate::persistence::{self, PersistenceError};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub music_dir: String,
}

/// Kalıcı dosyaların bulunduğu dizin: `$XDG_CONFIG_HOME/pmusic` (genelde `~/.config/pmusic`).
pub fn app_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("pmusic"))
}

pub fn config_path() -> Option<PathBuf> {
    app_dir().map(|dir| dir.join("config.json"))
}

pub fn queue_path() -> Option<PathBuf> {
    app_dir().map(|dir| dir.join("queue.json"))
}

pub fn listening_path() -> Option<PathBuf> {
    app_dir().map(|dir| dir.join("listening.json"))
}

pub fn command_history_path() -> Option<PathBuf> {
    app_dir().map(|dir| dir.join("history.json"))
}

/// Yapılandırmayı okur. Dosya yoksa varsayılan (boş) yapılandırma döner.
pub fn load() -> Result<Config, PersistenceError> {
    let Some(path) = config_path() else {
        return Ok(Config::default());
    };
    Ok(persistence::load_json(&path)?.unwrap_or_default())
}

pub fn save(config: &Config) -> Result<(), PersistenceError> {
    let Some(path) = config_path() else {
        return Ok(());
    };
    persistence::save_json(&path, config)
}

pub fn load_queue() -> Result<Vec<Track>, PersistenceError> {
    let Some(path) = queue_path() else {
        return Ok(Vec::new());
    };
    Ok(persistence::load_json(&path)?.unwrap_or_default())
}

pub fn save_queue(queue: &[Track]) -> Result<(), PersistenceError> {
    let Some(path) = queue_path() else {
        return Ok(());
    };
    persistence::save_json(&path, &queue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_json_uses_music_dir_key() {
        let json = serde_json::to_string(&Config {
            music_dir: "/home/padrosum/Müzik".to_string(),
        })
        .unwrap();
        assert_eq!(json, r#"{"music_dir":"/home/padrosum/Müzik"}"#);

        let parsed: Config = serde_json::from_str(r#"{"music_dir":"/m"}"#).unwrap();
        assert_eq!(parsed.music_dir, "/m");
    }

    #[test]
    fn config_tolerates_unknown_keys_and_missing_field() {
        let parsed: Config = serde_json::from_str(r#"{"music_dir":"/m","future":1}"#).unwrap();
        assert_eq!(parsed.music_dir, "/m");
        let empty: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, Config::default());
    }

    #[test]
    fn queue_json_matches_go_queue_format() {
        let queue = vec![Track {
            name: "So What".to_string(),
            path: PathBuf::from("/m/So What.mp3"),
            ext: ".mp3".to_string(),
        }];
        let json = serde_json::to_string(&queue).unwrap();
        assert_eq!(
            json,
            r#"[{"Name":"So What","Path":"/m/So What.mp3","Ext":".mp3"}]"#
        );
    }

    #[test]
    fn queue_round_trip_through_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queue.json");
        let queue = vec![Track {
            name: "A".to_string(),
            path: PathBuf::from("/m/a.mp3"),
            ext: ".mp3".to_string(),
        }];

        persistence::save_json(&path, &queue).unwrap();
        let loaded: Vec<Track> = persistence::load_json(&path).unwrap().unwrap();
        assert_eq!(loaded, queue);
    }
}
