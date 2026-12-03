//! Terminal yaşam döngüsü ve olay döngüsü.
//!
//! Go `main.go`'daki `tea.NewProgram(...).Run()` karşılığı: alt screen, ham
//! kip, fare yakalama; çıkışta her koşulda geri alınır.

use std::io::{self, Stdout};
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::Context;
use crossterm::event::{self, Event, KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;

use crate::app::{App, Panel};
use crate::keys::Action;
use crate::render;
use crate::ui::View;
use crate::wake::LoopEvent;

/// pmusic'i verilen dizinle çalıştırır.
pub fn run(root_dir: impl AsRef<Path>) -> anyhow::Result<()> {
    let mut app = App::new(root_dir)?;

    install_panic_hook();
    enable_raw_mode().context("ham kip açılamadı")?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, event::EnableMouseCapture)
        .context("alternatif ekran açılamadı")?;

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend).context("terminal kurulamadı")?;

    let result = event_loop(&mut terminal, &mut app);

    // Hata olsa bile terminali eski haline döndür.
    let _ = disable_raw_mode();
    let _ = execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        event::DisableMouseCapture
    );
    let _ = terminal.show_cursor();

    result
}

/// Panikte terminali eski haline döndürür, sonra iletiyi yazar.
///
/// Release derlemesi `panic = "abort"` kullanır; bu durumda `run` içindeki
/// geri yükleme kodu hiç çalışmaz. Kanca olmadan kullanıcı ham kipte, alternatif
/// ekranda ve fare yakalaması açık bir terminalle kalırdı.
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            LeaveAlternateScreen,
            event::DisableMouseCapture,
            crossterm::cursor::Show
        );
        previous(info);
    }));
}

/// Arka plan işlerinden gelen yeniden çizimlerin en sık aralığı. Tuş ve fare
/// olayları bu sınıra takılmaz; büyük kütüphane taranırken künye geldikçe
/// saniyede onlarca kare çizilmesini önler.
const BACKGROUND_FRAME: Duration = Duration::from_millis(100);

/// Olay güdümlü döngü.
///
/// Sabit tik yoktur: döngü terminal olayı, arka plan işi haberi ya da
/// `App::next_wake`'in verdiği zaman gelene kadar uyur. Boştaki uygulama hiç
/// uyanmaz; çalarken ekrandaki saniye değiştikçe bir kez uyanır. Ekran yalnız
/// bir şey olduktan sonra çizilir.
fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    app: &mut App,
) -> anyhow::Result<()> {
    let (sender, receiver) = mpsc::channel();
    app.waker().install(sender.clone());
    std::thread::Builder::new()
        .name("pmusic-input".into())
        .spawn(move || {
            loop {
                let event = event::read();
                let failed = event.is_err();
                if sender.send(LoopEvent::Input(event)).is_err() || failed {
                    break;
                }
            }
        })
        .context("girdi iş parçacığı başlatılamadı")?;

    let mut dirty = true;
    let mut urgent = true;
    let mut last_draw: Option<Instant> = None;
    while !app.should_quit {
        let now = Instant::now();
        let throttled =
            !urgent && last_draw.is_some_and(|drawn| now.duration_since(drawn) < BACKGROUND_FRAME);
        if dirty && !throttled {
            terminal.draw(|frame| render::draw(frame, app))?;
            dirty = false;
            urgent = false;
            last_draw = Some(Instant::now());
        }

        let mut wake_at = app.next_wake(now);
        if dirty && let Some(drawn) = last_draw {
            let frame_at = drawn + BACKGROUND_FRAME;
            wake_at = Some(wake_at.map_or(frame_at, |at| at.min(frame_at)));
        }
        let first = match wake_at {
            Some(at) => match receiver.recv_timeout(at.saturating_duration_since(now)) {
                Ok(message) => Some(message),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match receiver.recv() {
                Ok(message) => Some(message),
                Err(_) => break,
            },
        };

        // Biriken her şeyi tek turda işle; ardından tek bir kare çizilir.
        let mut message = first;
        loop {
            match message {
                Some(LoopEvent::Input(event)) => {
                    let event = event.context("olay okunamadı")?;
                    urgent = true;
                    match event {
                        Event::Key(key) => handle_key(app, key),
                        Event::Mouse(mouse) => {
                            let area = terminal
                                .size()
                                .map(|size| Rect::new(0, 0, size.width, size.height))?;
                            handle_mouse(app, mouse, area);
                        }
                        Event::Resize(_, _) => terminal.autoresize()?,
                        _ => {}
                    }
                }
                Some(LoopEvent::Wake) | None => {}
            }
            if app.should_quit {
                break;
            }
            message = match receiver.try_recv() {
                Ok(next) => Some(next),
                Err(_) => break,
            };
        }
        app.tick();
        dirty = true;
    }
    app.shutdown();
    Ok(())
}

/// Tuş önceliği Go'dakiyle aynı: metin girişi → overlay'ler → genel kısayollar.
fn handle_key(app: &mut App, key: KeyEvent) {
    if key.kind == event::KeyEventKind::Release {
        return;
    }

    if app.command_active {
        match key.code {
            KeyCode::Esc => app.close_command(),
            KeyCode::Enter => app.run_command(),
            KeyCode::Backspace => app.command_pop(),
            KeyCode::Up => app.command_history_prev(),
            KeyCode::Down => app.command_history_next(),
            KeyCode::Tab => app.command_complete(),
            KeyCode::Char(ch) => app.command_push(ch),
            _ => {}
        }
        return;
    }

    if app.online_search_active {
        match key.code {
            KeyCode::Esc => {
                if app.online_busy {
                    app.cancel_online_job();
                } else if app.online_selected.is_some() {
                    app.online_selected = None;
                } else {
                    app.close_online_search();
                }
            }
            KeyCode::Enter => {
                if app.online_selected.is_some() {
                    app.download_online_result();
                } else if app.online_results.is_empty() {
                    app.submit_online_search();
                } else {
                    app.select_online_result();
                }
            }
            KeyCode::Up | KeyCode::Char('k') => app.online_move(-1),
            KeyCode::Down | KeyCode::Char('j') => app.online_move(1),
            KeyCode::Char('d') => app.download_online_result(),
            KeyCode::Backspace if app.online_results.is_empty() => app.online_pop(),
            KeyCode::Char(ch) if app.online_results.is_empty() => app.online_push(ch),
            _ => {}
        }
        return;
    }

    if app.show_cover {
        if matches!(
            key.code,
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('c')
        ) {
            app.show_cover = false;
        }
        return;
    }

    #[cfg(feature = "games")]
    if app.show_blackjack {
        let Some(game) = app.blackjack.as_mut() else {
            app.show_blackjack = false;
            return;
        };
        match key.code {
            KeyCode::Esc | KeyCode::Char('b') => app.show_blackjack = false,
            KeyCode::Char('+') | KeyCode::Char('=') => game.adjust_bet(10),
            KeyCode::Char('-') => game.adjust_bet(-10),
            KeyCode::Char('n') => match game.phase {
                crate::blackjack::Phase::Menu => game.deal(),
                crate::blackjack::Phase::Playing => {}
                crate::blackjack::Phase::Dealer => {}
                crate::blackjack::Phase::Result => game.new_round(),
            },
            KeyCode::Char('h') => game.hit(),
            KeyCode::Char('s') => game.stand(),
            KeyCode::Char('d') => game.double(),
            _ => {}
        }
        return;
    }

    if app.show_store {
        match key.code {
            KeyCode::Esc if app.store_busy().is_some() => app.cancel_store_job(),
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('g') => app.close_store(),
            KeyCode::Left | KeyCode::Char('h') => app.store_change_category(-1),
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => app.store_change_category(1),
            KeyCode::Up | KeyCode::Char('k') => app.store_move(-1),
            KeyCode::Down | KeyCode::Char('j') => app.store_move(1),
            KeyCode::Enter => app.store_activate(),
            _ => {}
        }
        return;
    }

    if app.command_help.is_some() {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => app.close_command_help(),
            KeyCode::Up | KeyCode::Char('k') => app.help_move(-1),
            KeyCode::Down | KeyCode::Char('j') => app.help_move(1),
            _ => {}
        }
        return;
    }

    if app.search_active {
        match key.code {
            KeyCode::Esc => app.close_search(),
            KeyCode::Enter => app.commit_search(),
            KeyCode::Backspace => app.search_pop(),
            KeyCode::Up => app.move_up(),
            KeyCode::Down => app.move_down(),
            KeyCode::Char(ch) => app.search_push(ch),
            _ => {}
        }
        return;
    }

    if app.show_help {
        // Yazılan metin yardımı süzer; boşken `?` ya da `q` eskisi gibi kapatır.
        match key.code {
            KeyCode::Esc => app.close_help(),
            KeyCode::Char('?' | 'q') if app.help_filter.is_empty() => app.close_help(),
            KeyCode::Backspace => {
                app.help_filter.pop();
                app.help_scroll = 0;
            }
            KeyCode::Up => app.help_scroll = app.help_scroll.saturating_sub(1),
            KeyCode::Down => app.help_scroll += 1,
            KeyCode::PageUp => app.help_scroll = app.help_scroll.saturating_sub(10),
            KeyCode::PageDown => app.help_scroll += 10,
            KeyCode::Char(ch) if !key.modifiers.contains(event::KeyModifiers::CONTROL) => {
                app.help_filter.push(ch);
                app.help_scroll = 0;
            }
            _ => {}
        }
        return;
    }

    // Kuyruk ve istatistik sekmeleri kendi tuşlarını önce işler; kalanlar
    // (oynatma, ses, sekme geçişi) genel kısayollara düşer.
    if app.show_queue && app.stats_view.is_none() {
        let handled = match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('u') => {
                app.close_queue();
                true
            }
            KeyCode::Char('j') | KeyCode::Down => {
                app.queue_move_cursor(1);
                true
            }
            KeyCode::Char('k') | KeyCode::Up => {
                app.queue_move_cursor(-1);
                true
            }
            KeyCode::Char('J') => {
                app.queue_reorder(1);
                true
            }
            KeyCode::Char('K') => {
                app.queue_reorder(-1);
                true
            }
            KeyCode::Enter => {
                app.queue_play_selected();
                true
            }
            KeyCode::Char('c') => {
                app.queue_clear();
                true
            }
            KeyCode::Char('x') | KeyCode::Delete => {
                app.queue_remove_selected();
                true
            }
            _ => false,
        };
        if handled {
            return;
        }
    }

    if app.stats_view.is_some() {
        let handled = match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                app.close_stats();
                true
            }
            KeyCode::Up | KeyCode::Char('k') => {
                app.stats_scroll(-1);
                true
            }
            KeyCode::Down | KeyCode::Char('j') => {
                app.stats_scroll(1);
                true
            }
            KeyCode::PageUp => {
                app.stats_scroll(-10);
                true
            }
            KeyCode::PageDown => {
                app.stats_scroll(10);
                true
            }
            KeyCode::Char('g') => {
                app.stats_scroll_to(false);
                true
            }
            KeyCode::Char('G') => {
                app.stats_scroll_to(true);
                true
            }
            KeyCode::Left | KeyCode::Char('h') => {
                app.stats_cycle_period(-1);
                true
            }
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
                app.stats_cycle_period(1);
                true
            }
            _ => false,
        };
        if handled {
            return;
        }
    }

    // Süzülmüş listeden çıkış.
    if key.code == KeyCode::Esc && app.search_filter_active() {
        app.close_search();
        return;
    }

    let key_name = key_name(key);
    if let Some(action) = app
        .lua_engine
        .as_ref()
        .and_then(|lua| lua.keymap(&key_name))
    {
        dispatch_lua_action(app, &action);
        return;
    }
    if app
        .lua_engine
        .as_ref()
        .is_some_and(|lua| lua.has_key_function(&key_name))
    {
        if let Some(lua) = app.lua_engine.as_mut()
            && let Err(err) = lua.call_key_function(&key_name)
        {
            app.notify(format!("lua: {err}"));
        }
        return;
    }

    let Some(action) = app.keymap.action_for(key) else {
        return;
    };
    match action {
        Action::Quit => app.should_quit = true,
        Action::Up => app.move_up(),
        Action::Down => app.move_down(),
        Action::Left => app.focus_folders(),
        Action::Right => app.focus_tracks(),
        Action::ToggleFocus => app.toggle_focus(),
        Action::Activate => app.activate(),
        Action::TogglePause => app.toggle_pause(),
        Action::Next => app.play_next(),
        Action::Prev => app.play_prev(),
        Action::ToggleLoop => app.toggle_loop(),
        Action::VolumeUp => app.volume_up(),
        Action::VolumeDown => app.volume_down(),
        Action::SeekBack5 => app.seek(5, true),
        Action::SeekFwd5 => app.seek(5, false),
        Action::SeekBack30 => app.seek(30, true),
        Action::SeekFwd30 => app.seek(30, false),
        Action::Help => app.open_help(),
        Action::Queue => app.open_queue(),
        Action::Enqueue => app.enqueue_selected(),
        Action::Search => app.open_search(),
        Action::ReloadLua => app.reload_lua(),
        Action::Download => app.open_online_search("", true),
        Action::Cover => app.open_cover(),
        Action::Blackjack => app.open_blackjack(),
        Action::Store => app.open_store(),
        Action::OpenCommand => app.open_command(),
        Action::ViewLibrary => app.set_view(View::Library),
        Action::ViewQueue => app.set_view(View::Queue),
        Action::ViewStats => app.set_view(View::Stats),
        Action::ToggleAlbum => app.toggle_album_panel(),
    }
}

fn key_name(key: KeyEvent) -> String {
    if key.modifiers.contains(event::KeyModifiers::CONTROL)
        && let KeyCode::Char(ch) = key.code
    {
        return format!("ctrl+{ch}");
    }
    match key.code {
        KeyCode::Char(ch) => ch.to_string(),
        KeyCode::Enter => "enter".into(),
        KeyCode::Esc => "esc".into(),
        KeyCode::Tab => "tab".into(),
        KeyCode::BackTab => "backtab".into(),
        KeyCode::Up => "up".into(),
        KeyCode::Down => "down".into(),
        KeyCode::Left => "left".into(),
        KeyCode::Right => "right".into(),
        other => format!("{other:?}").to_lowercase(),
    }
}

fn dispatch_lua_action(app: &mut App, action: &str) {
    match action {
        "toggle_pause" => app.toggle_pause(),
        "next" => app.play_next(),
        "prev" => app.play_prev(),
        "loop" => app.toggle_loop(),
        "focus_folders" => app.focus_folders(),
        "focus_tracks" => app.focus_tracks(),
        "reload_lua" => app.reload_lua(),
        "quit" => app.should_quit = true,
        "vol_up" => app.volume_up(),
        "vol_down" => app.volume_down(),
        "seek_back5" => app.seek(5, true),
        "seek_fwd5" => app.seek(5, false),
        "seek_back30" => app.seek(30, true),
        "seek_fwd30" => app.seek(30, false),
        _ => {}
    }
}

fn handle_mouse(app: &mut App, mouse: MouseEvent, area: Rect) {
    match mouse.kind {
        MouseEventKind::ScrollUp => match app.current_view() {
            View::Queue => app.queue_move_cursor(-1),
            View::Stats => app.stats_scroll(-1),
            View::Library => app.move_up(),
        },
        MouseEventKind::ScrollDown => match app.current_view() {
            View::Queue => app.queue_move_cursor(1),
            View::Stats => app.stats_scroll(1),
            View::Library => app.move_down(),
        },
        MouseEventKind::Down(MouseButton::Left) if app.current_view() == View::Library => {
            let areas = render::layout_with(area, app.prefs.album_panel);
            if let Some(row) = click_row(areas.folders, mouse.column, mouse.row) {
                let index = app.folder_state.offset() + row;
                if index < app.left_len() {
                    app.left_cursor = index;
                    app.select_left_cursor();
                    app.focus_folders();
                }
            } else if let Some(row) = click_row(areas.tracks, mouse.column, mouse.row) {
                let index = app.track_state.offset() + row;
                if index < app.current_tracks().len() {
                    let already = app.focused == Panel::Tracks && app.track_idx == index;
                    app.track_idx = index;
                    app.focus_tracks();
                    if already {
                        app.play_selected();
                    }
                }
            }
        }
        _ => {}
    }
}

/// Tıklamanın liste içindeki satırını verir; liste dışındaysa `None`.
fn click_row(area: Rect, x: u16, y: u16) -> Option<usize> {
    if x < area.x || x >= area.x + area.width || y < area.y || y >= area.y + area.height {
        return None;
    }
    Some((y - area.y) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_row_maps_inside_list_only() {
        let area = Rect::new(2, 3, 30, 10);
        assert_eq!(click_row(area, 1, 3), None, "solda dışarıda");
        assert_eq!(click_row(area, 5, 2), None, "başlık satırı");
        assert_eq!(click_row(area, 5, 3), Some(0));
        assert_eq!(click_row(area, 5, 4), Some(1));
        assert_eq!(click_row(area, 5, 13), None, "altta dışarıda");
        assert_eq!(click_row(area, 32, 4), None, "sağda dışarıda");
    }

    #[test]
    fn key_names_match_lua_registration_api() {
        assert_eq!(
            key_name(KeyEvent::new(KeyCode::Char('f'), event::KeyModifiers::NONE)),
            "f"
        );
        assert_eq!(
            key_name(KeyEvent::new(
                KeyCode::Char('r'),
                event::KeyModifiers::CONTROL
            )),
            "ctrl+r"
        );
        assert_eq!(
            key_name(KeyEvent::new(KeyCode::Tab, event::KeyModifiers::NONE)),
            "tab"
        );
    }
}
