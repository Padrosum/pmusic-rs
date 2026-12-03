//! Klavye eşlemesi (Go `internal/ui/keys.go` karşılığı).
//!
//! Varsayılanlar Go sürümüyle aynıdır. `ui.json` içindeki `keys` alanı bir
//! eylemin tuşlarını değiştirebilir (ör. `"next": "ctrl+n"` ya da birden çok
//! tuş için `"next": "n,ctrl+n"`); değiştirilmeyen eylemler varsayılanda kalır.

use std::collections::{BTreeMap, HashMap};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    ToggleFocus,
    Activate,
    TogglePause,
    Next,
    Prev,
    ToggleLoop,
    VolumeUp,
    VolumeDown,
    SeekBack5,
    SeekFwd5,
    SeekBack30,
    SeekFwd30,
    ReloadLua,
    Quit,
    Help,
    Store,
    Download,
    Blackjack,
    Enqueue,
    Queue,
    Search,
    Cover,
    OpenCommand,
    ViewLibrary,
    ViewQueue,
    ViewStats,
    ToggleAlbum,
}

/// Yeniden atanabilir eylemler: `ui.json` adı, eylem, açıklama.
pub const ACTION_NAMES: &[(&str, Action, &str)] = &[
    ("up", Action::Up, "yukarı"),
    ("down", Action::Down, "aşağı"),
    ("left", Action::Left, "kenar çubuğu"),
    ("right", Action::Right, "parça listesi"),
    ("toggle_focus", Action::ToggleFocus, "odak değiştir"),
    ("activate", Action::Activate, "çal / aç"),
    ("toggle_pause", Action::TogglePause, "duraklat / devam"),
    ("next", Action::Next, "sonraki parça"),
    ("prev", Action::Prev, "önceki parça"),
    ("loop", Action::ToggleLoop, "tekrar"),
    ("vol_up", Action::VolumeUp, "sesi aç"),
    ("vol_down", Action::VolumeDown, "sesi kıs"),
    ("seek_back5", Action::SeekBack5, "5 sn geri"),
    ("seek_fwd5", Action::SeekFwd5, "5 sn ileri"),
    ("seek_back30", Action::SeekBack30, "30 sn geri"),
    ("seek_fwd30", Action::SeekFwd30, "30 sn ileri"),
    ("enqueue", Action::Enqueue, "kuyruğa ekle"),
    ("queue", Action::Queue, "kuyruk"),
    ("search", Action::Search, "ara (bulanık)"),
    ("command", Action::OpenCommand, "komut paleti"),
    ("view_library", Action::ViewLibrary, "kütüphane sekmesi"),
    ("view_queue", Action::ViewQueue, "kuyruk sekmesi"),
    ("view_stats", Action::ViewStats, "istatistik sekmesi"),
    ("album", Action::ToggleAlbum, "albüm panelini aç/kapat"),
    ("download", Action::Download, "çevrimiçi arama (yt-dlp)"),
    ("cover", Action::Cover, "kapak"),
    ("store", Action::Store, "mağaza"),
    ("blackjack", Action::Blackjack, "blackjack"),
    ("reload_lua", Action::ReloadLua, "Lua yeniden yükle"),
    ("help", Action::Help, "yardım"),
    ("quit", Action::Quit, "çık"),
];

/// Tek tuş birleşimi (yalnız Ctrl değiştiricisi anlamlıdır).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Combo {
    pub code: KeyCode,
    pub ctrl: bool,
}

impl Combo {
    fn from_event(key: KeyEvent) -> Self {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        // Büyük harfler Shift ile gelir; karakterin kendisi yeterlidir.
        Self {
            code: key.code,
            ctrl,
        }
    }

    /// `ctrl+r`, `space`, `enter`, `tab`, `esc`, `up`, `pgdn`, `f5`, `J` gibi.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (ctrl, rest) = match text.strip_prefix("ctrl+") {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let code = match rest.to_lowercase().as_str() {
            "space" | "boşluk" => KeyCode::Char(' '),
            "enter" => KeyCode::Enter,
            "tab" => KeyCode::Tab,
            "esc" => KeyCode::Esc,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "pgup" => KeyCode::PageUp,
            "pgdn" => KeyCode::PageDown,
            "home" => KeyCode::Home,
            "end" => KeyCode::End,
            lower if lower.len() > 1 && lower.starts_with('f') => {
                KeyCode::F(lower[1..].parse().ok()?)
            }
            _ => {
                let mut chars = rest.chars();
                let ch = chars.next()?;
                if chars.next().is_some() {
                    return None;
                }
                KeyCode::Char(ch)
            }
        };
        Some(Self { code, ctrl })
    }

    /// Yardım ekranındaki gösterim.
    pub fn label(&self) -> String {
        let base = match self.code {
            KeyCode::Char(' ') => "boşluk".to_string(),
            KeyCode::Char(ch) => ch.to_string(),
            KeyCode::Enter => "enter".into(),
            KeyCode::Tab => "tab".into(),
            KeyCode::Esc => "esc".into(),
            KeyCode::Up => "↑".into(),
            KeyCode::Down => "↓".into(),
            KeyCode::Left => "←".into(),
            KeyCode::Right => "→".into(),
            KeyCode::PageUp => "pgup".into(),
            KeyCode::PageDown => "pgdn".into(),
            KeyCode::Home => "home".into(),
            KeyCode::End => "end".into(),
            KeyCode::F(number) => format!("f{number}"),
            other => format!("{other:?}").to_lowercase(),
        };
        if self.ctrl {
            format!("ctrl+{base}")
        } else {
            base
        }
    }
}

fn combo(code: KeyCode) -> Combo {
    Combo { code, ctrl: false }
}

fn ch(value: char) -> Combo {
    combo(KeyCode::Char(value))
}

fn ctrl(value: char) -> Combo {
    Combo {
        code: KeyCode::Char(value),
        ctrl: true,
    }
}

/// Varsayılan tuşlar (Go ile aynı; yeni sekme ve albüm tuşları eklendi).
pub fn default_bindings() -> Vec<(Action, Vec<Combo>)> {
    use Action::*;
    vec![
        (Quit, vec![ch('q'), ctrl('c')]),
        (ReloadLua, vec![ctrl('r')]),
        (Up, vec![ch('k'), combo(KeyCode::Up)]),
        (Down, vec![ch('j'), combo(KeyCode::Down)]),
        (Left, vec![ch('h'), combo(KeyCode::Left)]),
        (Right, vec![ch('l'), combo(KeyCode::Right)]),
        (ToggleFocus, vec![combo(KeyCode::Tab)]),
        (Activate, vec![combo(KeyCode::Enter)]),
        (TogglePause, vec![ch(' ')]),
        (Next, vec![ch('n')]),
        (Prev, vec![ch('p')]),
        (ToggleLoop, vec![ch('r')]),
        (VolumeUp, vec![ch('+'), ch('=')]),
        (VolumeDown, vec![ch('-')]),
        (SeekBack5, vec![ch('[')]),
        (SeekFwd5, vec![ch(']')]),
        (SeekBack30, vec![ch('{')]),
        (SeekFwd30, vec![ch('}')]),
        (Help, vec![ch('?')]),
        (Store, vec![ch('g')]),
        (Download, vec![ch('Y')]),
        (Blackjack, vec![ch('b')]),
        (Enqueue, vec![ch('a')]),
        (Queue, vec![ch('u')]),
        (Search, vec![ch('/')]),
        (Cover, vec![ch('c')]),
        (OpenCommand, vec![ch(':')]),
        (ViewLibrary, vec![ch('1')]),
        (ViewQueue, vec![ch('2')]),
        (ViewStats, vec![ch('3')]),
        (ToggleAlbum, vec![ch('i')]),
    ]
}

/// Etkin tuş eşlemesi: varsayılanlar + kullanıcı değişiklikleri.
#[derive(Clone, Debug)]
pub struct KeyMap {
    lookup: HashMap<Combo, Action>,
    bindings: Vec<(Action, Vec<Combo>)>,
}

impl Default for KeyMap {
    fn default() -> Self {
        Self::new(&BTreeMap::new()).0
    }
}

impl KeyMap {
    /// Değişiklikleri uygular; tanınmayan eylem ya da tuşlar için hata
    /// mesajları döner (eşleme yine de kurulur).
    pub fn new(overrides: &BTreeMap<String, String>) -> (Self, Vec<String>) {
        let mut errors = Vec::new();
        let mut bindings = default_bindings();
        for (name, keys) in overrides {
            let Some((_, action, _)) = ACTION_NAMES.iter().find(|(known, _, _)| known == name)
            else {
                errors.push(format!("bilinmeyen eylem: {name}"));
                continue;
            };
            let mut combos = Vec::new();
            for part in keys.split(',').filter(|part| !part.trim().is_empty()) {
                match Combo::parse(part) {
                    Some(combo) => combos.push(combo),
                    None => errors.push(format!("{name}: tuş anlaşılmadı: {part}")),
                }
            }
            if combos.is_empty() {
                continue;
            }
            // Yeni tuşlar başka eylemlerden alınır; çakışma kalmaz.
            for (_, existing) in bindings.iter_mut() {
                existing.retain(|combo| !combos.contains(combo));
            }
            if let Some((_, existing)) = bindings.iter_mut().find(|(known, _)| known == action) {
                *existing = combos;
            }
        }
        let mut lookup = HashMap::new();
        for (action, combos) in &bindings {
            for combo in combos {
                lookup.insert(*combo, *action);
            }
        }
        (Self { lookup, bindings }, errors)
    }

    pub fn action_for(&self, key: KeyEvent) -> Option<Action> {
        if key.kind == crossterm::event::KeyEventKind::Release {
            return None;
        }
        self.lookup.get(&Combo::from_event(key)).copied()
    }

    /// Bir eylemin tuşları, yardım için (`j / ↓`).
    pub fn label(&self, action: Action) -> String {
        self.bindings
            .iter()
            .find(|(known, _)| *known == action)
            .map(|(_, combos)| {
                combos
                    .iter()
                    .map(Combo::label)
                    .collect::<Vec<_>>()
                    .join(" / ")
            })
            .unwrap_or_default()
    }

    /// Yardım ekranı satırları: (tuşlar, açıklama, ui.json adı).
    pub fn help_rows(&self) -> Vec<(String, &'static str, &'static str)> {
        ACTION_NAMES
            .iter()
            .map(|(name, action, description)| (self.label(*action), *description, *name))
            .filter(|(keys, _, _)| !keys.is_empty())
            .collect()
    }
}

/// Varsayılan eşlemeyle genel kısayol. Metin girişi olan kipler bu eşlemeyi
/// atlar.
pub fn action_for(key: KeyEvent) -> Option<Action> {
    thread_local! {
        static DEFAULT: KeyMap = KeyMap::default();
    }
    DEFAULT.with(|map| map.action_for(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn go_shortcuts_are_preserved() {
        assert_eq!(action_for(key(KeyCode::Char('j'))), Some(Action::Down));
        assert_eq!(action_for(key(KeyCode::Char('k'))), Some(Action::Up));
        assert_eq!(action_for(key(KeyCode::Down)), Some(Action::Down));
        assert_eq!(
            action_for(key(KeyCode::Char(' '))),
            Some(Action::TogglePause)
        );
        assert_eq!(action_for(key(KeyCode::Char('Y'))), Some(Action::Download));
        assert_eq!(action_for(key(KeyCode::Char('u'))), Some(Action::Queue));
        assert_eq!(action_for(key(KeyCode::Char('a'))), Some(Action::Enqueue));
        assert_eq!(action_for(key(KeyCode::Char('='))), Some(Action::VolumeUp));
        assert_eq!(action_for(key(KeyCode::Char('}'))), Some(Action::SeekFwd30));
        assert_eq!(
            action_for(key(KeyCode::Char(':'))),
            Some(Action::OpenCommand)
        );
    }

    #[test]
    fn ctrl_shortcuts() {
        let quit = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(action_for(quit), Some(Action::Quit));
        let reload = KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL);
        assert_eq!(action_for(reload), Some(Action::ReloadLua));
    }

    #[test]
    fn view_and_album_keys() {
        assert_eq!(
            action_for(key(KeyCode::Char('1'))),
            Some(Action::ViewLibrary)
        );
        assert_eq!(action_for(key(KeyCode::Char('2'))), Some(Action::ViewQueue));
        assert_eq!(action_for(key(KeyCode::Char('3'))), Some(Action::ViewStats));
        assert_eq!(
            action_for(key(KeyCode::Char('i'))),
            Some(Action::ToggleAlbum)
        );
    }

    #[test]
    fn overrides_replace_keys_and_steal_conflicts() {
        let mut overrides = BTreeMap::new();
        overrides.insert("next".to_string(), "ctrl+n, N".to_string());
        overrides.insert("loop".to_string(), "n".to_string());
        overrides.insert("nope".to_string(), "x".to_string());
        overrides.insert("prev".to_string(), "ctrl+".to_string());
        let (map, errors) = KeyMap::new(&overrides);
        assert_eq!(errors.len(), 2, "{errors:?}");
        let ctrl_n = KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL);
        assert_eq!(map.action_for(ctrl_n), Some(Action::Next));
        assert_eq!(map.action_for(key(KeyCode::Char('N'))), Some(Action::Next));
        assert_eq!(
            map.action_for(key(KeyCode::Char('n'))),
            Some(Action::ToggleLoop)
        );
        assert_eq!(
            map.action_for(key(KeyCode::Char('r'))),
            None,
            "eski tuş bırakıldı"
        );
        assert_eq!(map.action_for(key(KeyCode::Char('p'))), Some(Action::Prev));
        assert_eq!(map.label(Action::Next), "ctrl+n / N");
    }

    #[test]
    fn every_default_action_appears_in_help() {
        let map = KeyMap::default();
        let rows = map.help_rows();
        assert_eq!(rows.len(), ACTION_NAMES.len());
        assert!(rows.iter().any(|(keys, _, _)| keys == "boşluk"));
    }

    #[test]
    fn combos_parse_and_label() {
        assert_eq!(Combo::parse("space"), Some(ch(' ')));
        assert_eq!(Combo::parse("ctrl+r"), Some(ctrl('r')));
        assert_eq!(
            Combo::parse("F5").map(|combo| combo.code),
            Some(KeyCode::F(5))
        );
        assert_eq!(Combo::parse("ab"), None);
        assert_eq!(ctrl('r').label(), "ctrl+r");
    }

    #[test]
    fn unmapped_keys_are_ignored() {
        assert_eq!(action_for(key(KeyCode::Char('z'))), None);
        assert_eq!(action_for(key(KeyCode::F(5))), None);
    }
}
