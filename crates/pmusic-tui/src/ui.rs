//! Arayüz tercihleri, görünümler, glifler ve bulanık eşleştirme.
//!
//! Tercihler Go sürümünün `config.json`'una dokunmamak için ayrı bir dosyada
//! tutulur: `~/.config/pmusic/ui.json`. Dosya yoksa ya da bozuksa varsayılanlar
//! kullanılır; bozuk dosya sessizce ezilmez (kurallar.md madde 7).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Ana görünümler; sekme satırındaki sırayla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Library,
    Queue,
    Stats,
}

impl View {
    pub const ALL: [View; 3] = [View::Library, View::Queue, View::Stats];

    pub fn label(self) -> &'static str {
        match self {
            View::Library => "Kütüphane",
            View::Queue => "Kuyruk",
            View::Stats => "İstatistik",
        }
    }

    pub fn number(self) -> usize {
        match self {
            View::Library => 1,
            View::Queue => 2,
            View::Stats => 3,
        }
    }
}

/// Kalıcı arayüz tercihleri.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiPrefs {
    /// Hazır tema adı (`koyu`, `acik`, `16renk`, `kontrast`) ya da boş: Lua
    /// teması.
    pub theme: String,
    /// Çizgi ve simgeler yerine yalnız ASCII.
    pub ascii: bool,
    /// Geniş terminalde albüm/kapak paneli.
    pub album_panel: bool,
    /// Eylem adı → tuş (ör. `"next": "ctrl+n"`). Bkz. `keys::ACTION_NAMES`.
    pub keys: BTreeMap<String, String>,
    /// Ses cihazı tamponu (ms); düşük donanımda takılma olursa büyüt.
    pub audio_buffer_ms: u32,
    /// Cihazı parçanın örnekleme hızıyla aç (destekleniyorsa).
    pub match_sample_rate: bool,
    /// ReplayGain: "track" (varsayılan), "album" ya da "off".
    pub replay_gain: String,
    /// Sıradaki parçayı önceden yükleyip boşluksuz geç.
    pub gapless: bool,
}

impl Default for UiPrefs {
    fn default() -> Self {
        let audio = pmusic_audio::AudioOptions::default();
        Self {
            theme: String::new(),
            ascii: false,
            album_panel: true,
            keys: BTreeMap::new(),
            audio_buffer_ms: audio.buffer_ms,
            match_sample_rate: audio.match_sample_rate,
            replay_gain: audio.replay_gain.as_str().into(),
            gapless: true,
        }
    }
}

impl UiPrefs {
    /// Ses ayarları.
    pub fn audio_options(&self) -> pmusic_audio::AudioOptions {
        pmusic_audio::AudioOptions {
            buffer_ms: self.audio_buffer_ms,
            match_sample_rate: self.match_sample_rate,
            // Tanınmayan değer varsayılana düşer.
            replay_gain: pmusic_audio::GainMode::parse(&self.replay_gain).unwrap_or_default(),
        }
    }
}

impl UiPrefs {
    pub fn default_path() -> Option<PathBuf> {
        pmusic_core::config::app_dir().map(|dir| dir.join("ui.json"))
    }

    /// Dosyadan okur; yoksa varsayılan. Bozuksa hata döner ve dosyaya
    /// dokunulmaz.
    pub fn load(path: Option<&PathBuf>) -> Result<Self, String> {
        let Some(path) = path else {
            return Ok(Self::default());
        };
        pmusic_core::persistence::load_json::<Self>(path)
            .map(Option::unwrap_or_default)
            .map_err(|err| err.to_string())
    }

    pub fn save(&self, path: Option<&PathBuf>) -> Result<(), String> {
        let Some(path) = path else {
            return Ok(());
        };
        pmusic_core::persistence::save_json(path, self).map_err(|err| err.to_string())
    }

    /// Ortam: `NO_COLOR` renkleri, `PMUSIC_ASCII=1` ya da Linux konsolu
    /// (`TERM=linux`) ASCII glifleri zorlar.
    pub fn ascii_forced() -> bool {
        std::env::var_os("PMUSIC_ASCII").is_some_and(|value| value != "0")
            || std::env::var("TERM").is_ok_and(|term| term == "linux")
    }

    pub fn no_color() -> bool {
        std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty())
    }
}

/// Çizimde kullanılan simgeler; ASCII kipinde yalnız 7-bit karakterler.
#[derive(Clone, Copy, Debug)]
pub struct Glyphs {
    pub brand: &'static str,
    pub playing: &'static str,
    pub paused: &'static str,
    pub stopped: &'static str,
    pub marker: &'static str,
    pub now: &'static str,
    pub loop_on: &'static str,
    pub bar_fill: &'static str,
    pub bar_knob: &'static str,
    pub bar_rest: &'static str,
    pub rule: &'static str,
    pub vrule: &'static str,
    pub dot: &'static str,
    pub ellipsis: &'static str,
    pub cursor: &'static str,
    pub rounded: bool,
}

impl Glyphs {
    pub const UNICODE: Glyphs = Glyphs {
        brand: "♪",
        playing: "▶",
        paused: "⏸",
        stopped: "■",
        marker: "›",
        now: "▶",
        loop_on: "↺",
        bar_fill: "━",
        bar_knob: "●",
        bar_rest: "─",
        rule: "─",
        vrule: "│",
        dot: "·",
        ellipsis: "…",
        cursor: "▏",
        rounded: true,
    };

    pub const ASCII: Glyphs = Glyphs {
        brand: "#",
        playing: ">",
        paused: "=",
        stopped: "x",
        marker: ">",
        now: ">",
        loop_on: "R",
        bar_fill: "=",
        bar_knob: "o",
        bar_rest: "-",
        rule: "-",
        vrule: "|",
        dot: "|",
        ellipsis: "~",
        cursor: "_",
        rounded: false,
    };
}

/// Bulanık eşleşme puanı; eşleşmezse `None`.
///
/// `needle`'ın tüm karakterleri sırayla `haystack` içinde bulunmalı (küçük
/// harf duyarsız). Ardışık karakterler, sözcük başları ve düz alt dize
/// eşleşmesi daha yüksek puan alır; aradaki boşluklar puan düşürür. Sonuçlar
/// puana göre büyükten küçüğe sıralanır.
pub fn fuzzy_score(needle: &str, haystack: &str) -> Option<i32> {
    let needle: Vec<char> = needle
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    if needle.is_empty() {
        return Some(0);
    }
    let hay: Vec<char> = haystack.chars().flat_map(char::to_lowercase).collect();

    let mut score = 0i32;
    let mut position = 0usize;
    let mut previous: Option<usize> = None;
    for &wanted in &needle {
        let found = (position..hay.len()).find(|&index| hay[index] == wanted)?;
        let word_start = found == 0 || !hay[found - 1].is_alphanumeric();
        score += 1;
        if word_start {
            score += 8;
        }
        match previous {
            Some(last) if found == last + 1 => score += 6,
            Some(last) => score -= ((found - last - 1).min(10)) as i32,
            None => score -= (found.min(10)) as i32 / 2,
        }
        previous = Some(found);
        position = found + 1;
    }
    // Düz alt dize güçlü bir sinyal; sözcük başında başlıyorsa en güçlüsü.
    let literal: String = needle.iter().collect();
    let hay_string: String = hay.iter().collect();
    if let Some(byte_index) = hay_string.find(&literal) {
        let starts_word = hay_string[..byte_index]
            .chars()
            .next_back()
            .is_none_or(|ch| !ch.is_alphanumeric());
        score += if starts_word {
            20 + needle.len() as i32
        } else {
            6
        };
    }
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matches_subsequences_case_insensitively() {
        assert!(fuzzy_score("swt", "So What").is_some());
        assert!(fuzzy_score("ŞRK", "şarkı").is_some());
        assert!(fuzzy_score("xyz", "So What").is_none());
        assert_eq!(fuzzy_score("", "anything"), Some(0));
    }

    #[test]
    fn fuzzy_prefers_literal_and_word_starts() {
        let literal = fuzzy_score("what", "So What").unwrap();
        let scattered = fuzzy_score("what", "wow hello at").unwrap();
        assert!(literal > scattered);
        let initials = fuzzy_score("sw", "So What").unwrap();
        let inner = fuzzy_score("sw", "glasswork").unwrap();
        assert!(initials > inner);
    }

    #[test]
    fn prefs_round_trip_and_keep_corrupt_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.json");
        assert_eq!(UiPrefs::load(Some(&path)).unwrap(), UiPrefs::default());

        let mut prefs = UiPrefs {
            theme: "acik".into(),
            ascii: true,
            album_panel: false,
            ..UiPrefs::default()
        };
        prefs.keys.insert("next".into(), "ctrl+n".into());
        prefs.save(Some(&path)).unwrap();
        assert_eq!(UiPrefs::load(Some(&path)).unwrap(), prefs);

        std::fs::write(&path, b"{ bozuk").unwrap();
        assert!(UiPrefs::load(Some(&path)).is_err());
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"{ bozuk",
            "bozuk dosya ezilmemeli"
        );
    }

    #[test]
    fn partial_prefs_fill_defaults() {
        let prefs: UiPrefs = serde_json::from_str(r#"{"ascii": true}"#).unwrap();
        assert!(prefs.ascii);
        assert!(prefs.album_panel);
    }

    #[test]
    fn views_are_numbered_in_tab_order() {
        let numbers: Vec<usize> = View::ALL.iter().map(|view| view.number()).collect();
        assert_eq!(numbers, vec![1, 2, 3]);
    }
}
