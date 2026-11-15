//! Klavye eşlemesi (Go `internal/ui/keys.go` karşılığı).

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
}

/// Genel kısayollar. Metin girişi olan kipler bu eşlemeyi atlar.
pub fn action_for(key: KeyEvent) -> Option<Action> {
    // Yayınlanan tuş bırakma olaylarını yok say.
    if key.kind == crossterm::event::KeyEventKind::Release {
        return None;
    }
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let action = match (key.code, ctrl) {
        (KeyCode::Char('c'), true) => Action::Quit,
        (KeyCode::Char('r'), true) => Action::ReloadLua,
        (KeyCode::Char('q'), false) => Action::Quit,
        (KeyCode::Char('k'), false) | (KeyCode::Up, _) => Action::Up,
        (KeyCode::Char('j'), false) | (KeyCode::Down, _) => Action::Down,
        (KeyCode::Char('h'), false) | (KeyCode::Left, _) => Action::Left,
        (KeyCode::Char('l'), false) | (KeyCode::Right, _) => Action::Right,
        (KeyCode::Tab, false) => Action::ToggleFocus,
        (KeyCode::Enter, false) => Action::Activate,
        (KeyCode::Char(' '), false) => Action::TogglePause,
        (KeyCode::Char('n'), false) => Action::Next,
        (KeyCode::Char('p'), false) => Action::Prev,
        (KeyCode::Char('r'), false) => Action::ToggleLoop,
        (KeyCode::Char('+'), false) | (KeyCode::Char('='), false) => Action::VolumeUp,
        (KeyCode::Char('-'), false) => Action::VolumeDown,
        (KeyCode::Char('['), false) => Action::SeekBack5,
        (KeyCode::Char(']'), false) => Action::SeekFwd5,
        (KeyCode::Char('{'), false) => Action::SeekBack30,
        (KeyCode::Char('}'), false) => Action::SeekFwd30,
        (KeyCode::Char('?'), false) => Action::Help,
        (KeyCode::Char('g'), false) => Action::Store,
        (KeyCode::Char('Y'), false) => Action::Download,
        (KeyCode::Char('b'), false) => Action::Blackjack,
        (KeyCode::Char('a'), false) => Action::Enqueue,
        (KeyCode::Char('u'), false) => Action::Queue,
        (KeyCode::Char('/'), false) => Action::Search,
        (KeyCode::Char('c'), false) => Action::Cover,
        (KeyCode::Char(':'), false) => Action::OpenCommand,
        _ => return None,
    };
    Some(action)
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
    fn unmapped_keys_are_ignored() {
        assert_eq!(action_for(key(KeyCode::Char('z'))), None);
        assert_eq!(action_for(key(KeyCode::F(5))), None);
    }
}
