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

/// Komutu adı ya da takma adıyla bulur; Go `Resolve` gibi büyük/küçük harf
/// duyarsız.
pub fn find(name: &str) -> Option<&'static Command> {
    let name = name.trim().to_lowercase();
    registry().iter().find(|command| command.matches(&name))
}

/// Yanlış yazılmış komut adı için en yakın komutlar (Go `Registry.Suggest`).
pub fn suggest(input: &str, limit: usize) -> Vec<&'static str> {
    let query = input.trim().to_lowercase();
    let length = query.chars().count() as i64;
    let mut found: Vec<(i64, &'static str)> = registry()
        .iter()
        .filter_map(|command| {
            let mut score = levenshtein(&query, command.name) as i64 * 10;
            if command.name.starts_with(&query) || query.starts_with(command.name) {
                score -= 20;
            }
            for alias in command.aliases {
                score = score.min(levenshtein(&query, alias) as i64 * 10 + 2);
            }
            (score <= (length * 6).max(20)).then_some((score, command.name))
        })
        .collect();
    found.sort();
    found
        .into_iter()
        .take(limit)
        .map(|(_, name)| name)
        .collect()
}

/// Go `UnknownCommandError` iletisinin tek satırlık hali.
pub fn unknown_command_message(name: &str) -> String {
    let suggestions = suggest(name, 3);
    if suggestions.is_empty() {
        format!("Unknown command: :{name} · :help commands")
    } else {
        let list: Vec<String> = suggestions.iter().map(|name| format!(":{name}")).collect();
        format!(
            "Unknown command: :{name} · did you mean {}?",
            list.join(", ")
        )
    }
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, left) in a.chars().enumerate() {
        let mut current = vec![i + 1; b.len() + 1];
        for (j, right) in b.iter().enumerate() {
            let cost = usize::from(left != *right);
            current[j + 1] = (previous[j + 1] + 1)
                .min(current[j] + 1)
                .min(previous[j] + cost);
        }
        previous = current;
    }
    previous[b.len()]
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
    fn resolves_names_case_insensitively() {
        for name in ["volume", "VOLUME", "vol", "Vol"] {
            assert_eq!(
                find(name).map(|command| command.name),
                Some("volume"),
                "{name}"
            );
        }
    }

    #[test]
    fn suggests_close_commands_for_typos() {
        assert_eq!(suggest("voleume", 3).first(), Some(&"volume"));
        assert_eq!(suggest("serch", 3).first(), Some(&"search"));
        assert!(suggest("zzzzzzzzzzzz", 3).is_empty());
        assert!(unknown_command_message("voleume").contains("did you mean :volume"));
        assert!(unknown_command_message("zzzzzzzzzzzz").contains(":help commands"));
    }

    #[test]
    fn levenshtein_distance() {
        assert_eq!(levenshtein("", "abc"), 3);
        assert_eq!(levenshtein("kitten", "sitting"), 3);
        assert_eq!(levenshtein("şarkı", "sarkı"), 1);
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

    #[test]
    fn names_and_aliases_are_unique() {
        let mut seen = std::collections::HashMap::new();
        for command in builtins::commands() {
            for name in std::iter::once(&command.name).chain(command.aliases) {
                if let Some(other) = seen.insert(name.to_ascii_lowercase(), command.name) {
                    panic!(":{name} hem {other} hem {} için tanımlı", command.name);
                }
            }
        }
    }
}
