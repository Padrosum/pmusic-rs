//! Komut geçmişi (Go `internal/ui/command/history.go` karşılığı).
//!
//! Düz metin dosya: `$XDG_STATE_HOME/pmusic/command-history`, en çok 500 satır.
//! Oturum içinde ↑/↓ ile gezinilirken taslak satır korunur.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const MAX_HISTORY: usize = 500;

#[derive(Debug, Default)]
pub struct History {
    entries: Vec<String>,
    path: Option<PathBuf>,
    index: usize,
    draft: String,
}

impl History {
    /// Geçmişi dosyadan yükler; dosya yoksa boş geçmiş döner.
    pub fn load(path: Option<PathBuf>) -> io::Result<Self> {
        let mut history = Self {
            path,
            ..Default::default()
        };
        let Some(path) = history.path.clone() else {
            return Ok(history);
        };
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(history),
            Err(err) => return Err(err),
        };
        history.entries = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect();
        if history.entries.len() > MAX_HISTORY {
            let excess = history.entries.len() - MAX_HISTORY;
            history.entries.drain(..excess);
        }
        history.index = history.entries.len();
        Ok(history)
    }

    /// `$XDG_STATE_HOME/pmusic/command-history` (yoksa `~/.local/state/...`).
    pub fn default_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(dirs::state_dir)
            .or_else(|| dirs::home_dir().map(|home| home.join(".local/state")))?;
        Some(base.join("pmusic").join("command-history"))
    }

    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    pub fn reset(&mut self, draft: impl Into<String>) {
        self.index = self.entries.len();
        self.draft = draft.into();
    }

    /// Yeni komut ekler; başındaki `:` atılır, boş satır kaydedilmez.
    pub fn add(&mut self, value: &str) {
        let trimmed = value.trim().trim_start_matches(':').trim();
        if trimmed.is_empty() {
            return;
        }
        self.entries.push(trimmed.to_string());
        if self.entries.len() > MAX_HISTORY {
            let excess = self.entries.len() - MAX_HISTORY;
            self.entries.drain(..excess);
        }
        self.index = self.entries.len();
    }

    /// ↑: önceki komut. Listenin başında `None`.
    pub fn previous(&mut self) -> Option<String> {
        if self.entries.is_empty() || self.index == 0 {
            return None;
        }
        if self.index == self.entries.len() {
            self.draft = String::new();
        }
        self.index -= 1;
        Some(self.entries[self.index].clone())
    }

    /// ↓: sonraki komut; en sonda taslağa döner.
    pub fn next_entry(&mut self) -> Option<String> {
        if self.index >= self.entries.len() {
            return None;
        }
        self.index += 1;
        if self.index == self.entries.len() {
            return Some(self.draft.clone());
        }
        Some(self.entries[self.index].clone())
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.index = 0;
    }

    /// Geçmişi dosyaya yazar; yol yoksa sessizce geçer.
    pub fn save(&self) -> io::Result<()> {
        let Some(path) = self.path.as_ref() else {
            return Ok(());
        };
        let text = if self.entries.is_empty() {
            String::new()
        } else {
            format!("{}\n", self.entries.join("\n"))
        };
        pmusic_core::persistence::write_file_atomic(Path::new(path), text.as_bytes(), 0o600)
            .map_err(|err| io::Error::other(err.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_path_is_under_state_dir() {
        let path = History::default_path().unwrap();
        assert!(path.ends_with("pmusic/command-history"), "{path:?}");
    }

    #[test]
    fn add_trims_colon_and_skips_empty() {
        let mut history = History::default();
        history.add(":play");
        history.add("   ");
        history.add(":");
        history.add("volume 50");
        assert_eq!(
            history.entries(),
            &["play".to_string(), "volume 50".to_string()]
        );
    }

    #[test]
    fn previous_and_next_walk_history() {
        let mut history = History::default();
        history.add("play");
        history.add("next");
        history.reset("taslak");

        assert_eq!(history.previous(), Some("next".to_string()));
        assert_eq!(history.previous(), Some("play".to_string()));
        assert_eq!(history.previous(), None);
        assert_eq!(history.next_entry(), Some("next".to_string()));
    }

    #[test]
    fn history_is_capped() {
        let mut history = History::default();
        for index in 0..(MAX_HISTORY + 20) {
            history.add(&format!("komut{index}"));
        }
        assert_eq!(history.entries().len(), MAX_HISTORY);
        assert_eq!(history.entries()[0], "komut20");
    }

    #[test]
    fn persists_and_reloads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("command-history");
        let mut history = History::load(Some(path.clone())).unwrap();
        history.add(":play");
        history.add(":volume 50");
        history.save().unwrap();

        let loaded = History::load(Some(path)).unwrap();
        assert_eq!(
            loaded.entries(),
            &["play".to_string(), "volume 50".to_string()]
        );
    }

    #[test]
    fn clear_empties_entries() {
        let mut history = History::default();
        history.add("play");
        history.clear();
        assert!(history.entries().is_empty());
    }
}
