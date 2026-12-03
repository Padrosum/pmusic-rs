//! `lua` özelliği kapalıyken kullanılan boş motor: aynı arayüz, betik yok.

use std::path::{Path, PathBuf};

use crate::{LuaError, Theme, default_config_dir};

#[derive(Default)]
pub struct Engine {
    config_dir: PathBuf,
    music_dir: String,
    notified: bool,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            config_dir: default_config_dir().unwrap_or_default(),
            ..Self::default()
        }
    }

    pub fn with_config_dir(path: impl Into<PathBuf>) -> Self {
        Self {
            config_dir: path.into(),
            ..Self::default()
        }
    }

    pub fn set_music_dir(&mut self, path: impl Into<String>) {
        self.music_dir = path.into();
    }

    pub fn music_dir(&self) -> String {
        self.music_dir.clone()
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    /// `init.lua` varsa kullanıcıyı bir kez uyarır; yoksa sessizce başarılı.
    pub fn load(&mut self) -> Result<(), LuaError> {
        let path = self.config_dir.join("lua/init.lua");
        self.load_from(&path)
    }

    pub fn load_from(&mut self, init_path: &Path) -> Result<(), LuaError> {
        if init_path.exists() && !self.notified {
            self.notified = true;
            return Err(LuaError::Disabled);
        }
        Ok(())
    }

    pub fn theme(&self) -> Theme {
        Theme::default()
    }

    pub fn keymap(&self, _key: &str) -> Option<String> {
        None
    }

    pub fn has_key_function(&self, _key: &str) -> bool {
        false
    }

    pub fn call_key_function(&self, _key: &str) -> Result<(), LuaError> {
        Ok(())
    }

    pub fn pop_notification(&mut self) -> Option<String> {
        None
    }

    pub fn call_on_song_change(&mut self, _name: &str, _path: &str, _folder: &str) {}

    pub fn call_on_state_change(&mut self, _state_name: &str) {}

    pub fn close(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_warns_once_when_init_exists() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("lua")).unwrap();
        std::fs::write(dir.path().join("lua/init.lua"), "-- x").unwrap();
        let mut engine = Engine::with_config_dir(dir.path());
        assert!(matches!(engine.load(), Err(LuaError::Disabled)));
        assert!(engine.load().is_ok());
        assert_eq!(engine.theme(), Theme::default());
    }
}
