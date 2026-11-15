//! `:` komut sistemi (Go `internal/ui/command` karşılığı).
//!
//! Ayrıştırıcı, kayıt defteri, geçmiş, tamamlama ve yerleşik komutlar ayrı
//! modüllerde; komutlar `App` üzerinde çalışır ve bir `Outcome` döndürür.

pub mod builtins;
pub mod history;
pub mod parser;

pub use history::History;
pub use parser::{ParseError, ParsedCommand};

use crate::app::App;

/// Komutun arayüzdeki etkisi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Hiçbir şey; komut durumu kendisi değiştirdi.
    None,
    /// Durum çubuğunda bilgi mesajı.
    Message(String),
    /// Durum çubuğunda hata mesajı.
    Error(String),
    OpenQueue,
    OpenHelp(Option<String>),
    OpenSearch(String),
    OpenOnlineSearch {
        query: String,
        download: bool,
        folder: Option<String>,
    },
    ShowPlaylist(String),
    QueuePlaylist(String),
    ShowType(String),
    InspectSelected,
    OpenCover,
    OpenStats {
        period: String,
        artist: Option<String>,
    },
    ClearCatalogView,
    RescanLibrary,
    ReloadLua,
    Quit,
    /// Bu komut bağımlı olduğu crate hazır olunca açılacak.
    NotImplemented(String),
}

/// Kayıt defterindeki tek komut.
pub struct Command {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub category: &'static str,
    pub summary: &'static str,
    pub usage: &'static str,
    pub examples: &'static [&'static str],
    /// İlk argüman için durağan tamamlama önerileri.
    pub completions: &'static [&'static str],
    /// Değer bekleyen bayraklar (`-f`, `--folder` gibi).
    pub value_flags: &'static [&'static str],
    pub execute: fn(&mut App, &ParsedCommand) -> Result<Outcome, String>,
}

impl Command {
    pub fn matches(&self, name: &str) -> bool {
        self.name == name || self.aliases.contains(&name)
    }

    /// Yardım satırı: `:ad — özet`.
    pub fn help_line(&self) -> String {
        format!(":{:<10} {}", self.name, self.summary)
    }
}

/// Tüm yerleşik komutlar.
pub fn registry() -> &'static [Command] {
    builtins::commands()
}

pub fn find(name: &str) -> Option<&'static Command> {
    registry().iter().find(|command| command.matches(name))
}

/// `:` satırındaki girdi için tamamlama önerileri.
pub fn complete(input: &str) -> Vec<String> {
    let trimmed = input.trim_start_matches(':').trim_start();
    if trimmed.is_empty() {
        return registry()
            .iter()
            .map(|command| command.name.to_string())
            .collect();
    }
    let mut parts = trimmed.split_whitespace();
    let first = parts.next().unwrap_or_default();
    let rest: Vec<&str> = parts.collect();

    if rest.is_empty() && !trimmed.ends_with(' ') {
        // Komut adını tamamla.
        return registry()
            .iter()
            .filter(|command| {
                command.name.starts_with(first)
                    || command.aliases.iter().any(|alias| alias.starts_with(first))
            })
            .map(|command| command.name.to_string())
            .collect();
    }

    let Some(command) = find(first) else {
        return Vec::new();
    };
    let prefix = rest.last().copied().unwrap_or_default();
    command
        .completions
        .iter()
        .filter(|candidate| candidate.starts_with(prefix))
        .map(|candidate| (*candidate).to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_commands_by_name_and_alias() {
        assert!(find("play").is_some());
        assert!(find("pl").is_some());
        assert_eq!(find("pl").unwrap().name, "play");
        assert!(find("vol").is_some());
        assert!(find("yok").is_none());
    }

    #[test]
    fn completes_command_names() {
        let suggestions = complete(":pl");
        assert!(suggestions.contains(&"play".to_string()));
        assert!(suggestions.contains(&"playlist".to_string()));
        assert!(!suggestions.contains(&"volume".to_string()));
    }

    #[test]
    fn completes_argument_values() {
        let suggestions = complete(":loop ");
        assert!(suggestions.contains(&"on".to_string()));
        assert!(suggestions.contains(&"off".to_string()));
        let suggestions = complete(":queue sh");
        assert_eq!(suggestions, vec!["show".to_string()]);
    }
}
