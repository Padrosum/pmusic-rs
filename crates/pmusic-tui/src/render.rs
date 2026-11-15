//! Çizim: iki panel, durum çubuğu, ilerleme ve overlay'ler.
//!
//! Go `internal/ui` görünümünün immediate-mode karşılığı. Yerleşim `layout`
//! ile tek yerde tanımlı; fare isabet testi de aynı dikdörtgenleri kullanır.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap};

use pmusic_audio::State;

use crate::app::{App, Panel};

#[derive(Clone, Copy)]
pub struct Areas {
    pub header: Rect,
    pub folders: Rect,
    pub tracks: Rect,
    pub now: Rect,
    pub progress: Rect,
    pub footer: Rect,
}

/// Ana yerleşim; çizim ve fare olayları bunu paylaşır.
pub fn layout(area: Rect) -> Areas {
    let vertical = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .split(area);

    let body = Layout::horizontal([Constraint::Percentage(34), Constraint::Percentage(66)])
        .split(vertical[1]);

    Areas {
        header: vertical[0],
        folders: body[0],
        tracks: body[1],
        now: vertical[2],
        progress: vertical[3],
        footer: vertical[4],
    }
}

/// `mm:ss` biçimi.
pub fn format_duration(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    let areas = layout(frame.area());
    let styles = app.styles.clone();

    draw_header(frame, app, areas);
    draw_folders(frame, app, areas.folders);
    draw_tracks(frame, app, areas.tracks);
    draw_now_playing(frame, app, areas.now);
    draw_progress(frame, app, areas.progress);
    draw_footer(frame, app, areas.footer);

    if app.show_queue {
        draw_queue(frame, app);
    }
    if app.show_help {
        draw_help(frame, app);
    }
    if app.command_help.is_some() {
        draw_command_help(frame, app);
    }
    if app.command_active {
        draw_command_line(frame, app, areas.footer);
    }
    if app.online_search_active {
        draw_online_search(frame, app);
    }
    if app.show_cover {
        draw_cover(frame, app);
    }
    if app.show_blackjack {
        draw_blackjack(frame, app);
    }
    if app.show_store {
        draw_store(frame, app);
    }
    if app.stats_view.is_some() {
        draw_stats(frame, app);
    }

    let _ = styles;
}

fn draw_header(frame: &mut Frame, app: &App, areas: Areas) {
    let styles = &app.styles;
    let line = Line::from(vec![
        Span::styled(" ♪ PMUSIC ", styles.logo),
        Span::styled("  LIBRARY  ", styles.header),
        Span::styled(
            format!(
                "{} folders · {} tracks",
                app.folders.len(),
                app.track_count()
            ),
            styles.header_meta,
        ),
    ]);
    frame.render_widget(
        Paragraph::new(line)
            .style(styles.header)
            .alignment(Alignment::Left),
        areas.header,
    );
}

fn draw_folders(frame: &mut Frame, app: &mut App, area: Rect) {
    let styles = app.styles.clone();
    let active = app.focused == Panel::Folders;
    let border_style = if active {
        styles.panel_active
    } else {
        styles.panel_border
    };

    let mut entries: Vec<String> = app
        .folders
        .iter()
        .map(|folder| format!("{} ({})", folder.name, folder.tracks.len()))
        .collect();
    entries.extend(
        app.playlist_names()
            .into_iter()
            .map(|name| format!("♫ {name}")),
    );
    let items: Vec<ListItem> = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let marker = if index == app.left_cursor {
                "› "
            } else {
                "  "
            };
            let style = if index == app.left_cursor {
                styles.selected
            } else {
                styles.normal
            };
            ListItem::new(Line::from(vec![
                Span::styled(marker.to_string(), styles.accent),
                Span::styled(entry.clone(), style),
            ]))
        })
        .collect();

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border_style)
        .style(styles.panel)
        .title(Span::styled(
            format!(" COLLECTIONS  {:02} ", entries.len()),
            styles.title,
        ));

    app.folder_state.select(Some(app.left_cursor));
    let list = List::new(items).block(block);
    frame.render_stateful_widget(list, area, &mut app.folder_state);
}

fn draw_tracks(frame: &mut Frame, app: &mut App, area: Rect) {
    let styles = app.styles.clone();
    let active = app.focused == Panel::Tracks;
    let border_style = if active {
        styles.panel_active
    } else {
        styles.panel_border
    };
    let title = app
        .catalog_view
        .as_ref()
        .map(|(name, _)| name.clone())
        .or_else(|| {
            app.folders
                .get(app.folder_idx)
                .map(|folder| folder.name.clone())
        })
        .unwrap_or_default();

    let now_path = app.now_playing.as_ref().map(|track| track.path.clone());
    let items: Vec<ListItem> = app
        .current_tracks()
        .iter()
        .enumerate()
        .map(|(index, track)| {
            let is_now = now_path.as_ref() == Some(&track.path);
            let marker = if is_now { "▶" } else { " " };
            let style = if is_now {
                styles.now_playing
            } else if index == app.track_idx {
                styles.selected
            } else {
                styles.normal
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!(" {:>2}. ", index + 1), styles.dim),
                Span::styled(format!("{marker} "), styles.accent),
                Span::styled(track.name.clone(), style),
            ]))
        })
        .collect();

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border_style)
        .style(styles.panel)
        .title(Span::styled(format!(" TRACKS  {title} "), styles.title));

    app.track_state.select(Some(app.track_idx));
    let list = List::new(items).block(block);
    frame.render_stateful_widget(list, area, &mut app.track_state);

    // Maskot: parça panelinin sağ üst köşesi (Go'daki gibi).
    if area.width > 20 && area.height > 5 {
        let mascot = app.mascot();
        let text: Vec<Line> = mascot
            .iter()
            .map(|line| Line::from(Span::styled((*line).to_string(), styles.mascot)))
            .collect();
        let mascot_area = Rect {
            x: area.x + area.width.saturating_sub(10),
            y: area.y + 1,
            width: 8,
            height: 3,
        };
        frame.render_widget(Paragraph::new(text).style(styles.panel), mascot_area);
    }
}

fn draw_now_playing(frame: &mut Frame, app: &App, area: Rect) {
    let styles = &app.styles;
    let Some(track) = app.now_playing.as_ref() else {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "  ■ durdu — bir parça seç",
                styles.stopped,
            ))),
            area,
        );
        return;
    };

    let state_span = match app.state() {
        State::Playing => Span::styled("▶", styles.playing),
        State::Paused => Span::styled("⏸", styles.paused),
        State::Stopped => Span::styled("■", styles.stopped),
    };
    let repeat = if app.loop_enabled { " ↺" } else { "" };
    let volume = format!("  {:3}%", (app.volume * 100.0).round() as u32);
    let title = if app.now_meta.title.is_empty() {
        track.name.clone()
    } else {
        app.now_meta.title.clone()
    };
    let label = if app.now_meta.artist.is_empty() {
        title
    } else {
        format!("{} — {title}", app.now_meta.artist)
    };

    let line = Line::from(vec![
        Span::raw("  "),
        state_span,
        Span::raw(" "),
        Span::styled(label, styles.now_playing),
        Span::styled(repeat.to_string(), styles.accent),
        Span::styled(volume, styles.dim),
    ]);
    frame.render_widget(Paragraph::new(line), area);
}

fn draw_progress(frame: &mut Frame, app: &App, area: Rect) {
    let styles = &app.styles;
    let (ratio, elapsed, total) = app.progress();
    let width = area.width.saturating_sub(22) as usize;
    let filled = (ratio * width as f32).round() as usize;
    let mut bar = String::new();
    for index in 0..width {
        if index < filled {
            bar.push('━');
        } else if index == filled {
            bar.push('●');
        } else {
            bar.push('─');
        }
    }

    let line = Line::from(vec![
        Span::styled(
            format!("  {} ", format_duration(elapsed.as_secs())),
            styles.dim,
        ),
        Span::styled(bar, styles.accent),
        Span::styled(
            format!(" {} ", format_duration(total.as_secs())),
            styles.dim,
        ),
    ]);
    frame.render_widget(Paragraph::new(line), area);
}

fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let styles = &app.styles;
    if app.search_active {
        let line = Line::from(vec![
            Span::styled(" /", styles.accent),
            Span::styled(app.search_input.clone(), styles.normal),
            Span::styled("▏", styles.accent),
            Span::styled(
                format!("   {} sonuç · esc kapat", app.current_tracks().len()),
                styles.dim,
            ),
        ]);
        frame.render_widget(Paragraph::new(line), area);
        return;
    }

    if let Some(message) = app.notification() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                format!("  {message}"),
                styles.notify,
            ))),
            area,
        );
        return;
    }

    let hints = [
        ("j/k", "move"),
        ("h/l", "panel"),
        ("enter", "play"),
        ("spc", "pause"),
        ("n/p", "skip"),
        ("a", "queue+"),
        ("u", "queue"),
        ("/", "search"),
        (":", "cmd"),
        ("?", "help"),
        ("q", "quit"),
    ];
    let mut spans = vec![Span::raw("  ")];
    for (key, label) in hints {
        spans.push(Span::styled(key.to_string(), styles.key));
        spans.push(Span::styled(format!(":{label}  "), styles.dim));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_command_line(frame: &mut Frame, app: &App, area: Rect) {
    let styles = &app.styles;
    let line = Line::from(vec![
        Span::styled(":", styles.accent),
        Span::styled(app.command_input.clone(), styles.normal),
        Span::styled("▏", styles.accent),
        Span::styled("  enter:çalıştır  tab:tamamla  esc:iptal", styles.dim),
    ]);
    frame.render_widget(Paragraph::new(line), area);
}

/// Ortalanmış dikdörtgen (overlay'ler için).
pub fn centered(area: Rect, width_percent: u16, height_percent: u16) -> Rect {
    let vertical = Layout::vertical([
        Constraint::Percentage((100 - height_percent) / 2),
        Constraint::Percentage(height_percent),
        Constraint::Percentage((100 - height_percent) / 2),
    ])
    .split(area);
    let horizontal = Layout::horizontal([
        Constraint::Percentage((100 - width_percent) / 2),
        Constraint::Percentage(width_percent),
        Constraint::Percentage((100 - width_percent) / 2),
    ])
    .split(vertical[1]);
    horizontal[1]
}

fn draw_queue(frame: &mut Frame, app: &mut App) {
    let styles = app.styles.clone();
    let area = centered(frame.area(), 60, 70);
    let items: Vec<ListItem> = if app.queue.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "kuyruk boş — `a` ile ekle",
            styles.dim,
        )))]
    } else {
        app.queue
            .iter()
            .enumerate()
            .map(|(index, track)| {
                let style = if index == app.queue_cursor {
                    styles.selected
                } else {
                    styles.normal
                };
                ListItem::new(Line::from(Span::styled(
                    format!(" {:>2}. {}", index + 1, track.name),
                    style,
                )))
            })
            .collect()
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(styles.panel_active)
        .style(styles.panel)
        .title(Span::styled(
            format!(" QUEUE  {} ", app.queue.len()),
            styles.title,
        ))
        .title_bottom(Span::styled(
            " j/k:gez  J/K:taşı  enter:çal  c:temizle  esc:kapat ",
            styles.dim,
        ));

    app.queue_state.select(Some(app.queue_cursor));
    frame.render_widget(Clear, area);
    frame.render_stateful_widget(List::new(items).block(block), area, &mut app.queue_state);
}

pub fn help_rows() -> &'static [(&'static str, &'static str)] {
    &[
        ("j / k / ↑ / ↓", "gezin"),
        ("h / l / Tab", "panel değiştir"),
        ("enter", "çal / klasöre gir"),
        ("boşluk", "duraklat / devam"),
        ("n / p", "sonraki / önceki"),
        ("r", "tekrar"),
        ("+ / -", "ses"),
        ("[ ]", "∓5 saniye"),
        ("{ }", "∓30 saniye"),
        ("a", "kuyruğa ekle"),
        ("u", "kuyruk"),
        ("/", "yerel arama"),
        ("Y", "çevrimiçi arama"),
        ("c", "kapak"),
        ("g", "mağaza"),
        ("b", "blackjack"),
        (":", "komut"),
        ("ctrl+r", "Lua yeniden yükle"),
        ("q / ctrl+c", "çık"),
    ]
}

fn draw_help(frame: &mut Frame, app: &App) {
    let styles = &app.styles;
    let area = centered(frame.area(), 62, 76);
    let lines: Vec<Line> = help_rows()
        .iter()
        .map(|(key, label)| {
            Line::from(vec![
                Span::styled(format!(" {key:<14}"), styles.key),
                Span::styled((*label).to_string(), styles.normal),
            ])
        })
        .collect();

    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(styles.panel_active)
                .style(styles.panel)
                .title(Span::styled(" YARDIM ", styles.title))
                .title_bottom(Span::styled(" ? ya da q ile kapat ", styles.dim)),
        ),
        area,
    );
}

fn draw_command_help(frame: &mut Frame, app: &App) {
    let styles = &app.styles;
    let area = centered(frame.area(), 72, 82);
    let entries = app.help_entries();
    let scroll = app
        .command_help
        .as_ref()
        .map(|help| help.scroll)
        .unwrap_or(0);
    let lines: Vec<Line> = entries
        .iter()
        .skip(scroll)
        .map(|entry| Line::from(Span::styled(format!(" {entry}"), styles.normal)))
        .collect();
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(styles.panel_active)
                .style(styles.panel)
                .title(Span::styled(" KOMUT YARDIMI ", styles.title))
                .title_bottom(Span::styled(" ↑/↓ kaydır · esc kapat ", styles.dim)),
        ),
        area,
    );
}

fn draw_online_search(frame: &mut Frame, app: &App) {
    let styles = app.styles.clone();
    let area = centered(frame.area(), 78, 78);
    let items: Vec<ListItem> = if app.online_results.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            if app.online_state.is_empty() {
                "sorgu yazıp enter'a bas"
            } else {
                &app.online_state
            },
            styles.dim,
        )))]
    } else {
        app.online_results
            .iter()
            .enumerate()
            .map(|(index, result)| {
                let style = if index == app.online_cursor {
                    styles.selected
                } else {
                    styles.normal
                };
                let duration = if result.duration_known {
                    format!("{}:{:02}", result.duration / 60, result.duration % 60)
                } else {
                    "?:??".to_string()
                };
                ListItem::new(Line::from(Span::styled(
                    format!(
                        " {:>2}. {} · {} · {}",
                        index + 1,
                        result.title,
                        result.uploader,
                        duration
                    ),
                    style,
                )))
            })
            .collect()
    };
    let title = if let Some(result) = &app.online_selected {
        format!(" SEÇİLDİ · {} ", result.title)
    } else {
        format!(" YOUTUBE · {} ", app.online_query)
    };
    let footer = if app.online_selected.is_some() {
        " enter/d:indir · esc:sonuçlara dön "
    } else if app.online_results.is_empty() {
        " enter:ara · esc:kapat "
    } else {
        " j/k:seç · enter:önizleme · esc:kapat "
    };
    frame.render_widget(Clear, area);
    frame.render_widget(
        List::new(items).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(styles.panel_active)
                .style(styles.panel)
                .title(Span::styled(title, styles.title))
                .title_bottom(Span::styled(format!(" {} · YT-DLP ", footer), styles.dim)),
        ),
        area,
    );
}

fn draw_cover(frame: &mut Frame, app: &App) {
    let styles = app.styles.clone();
    let area = centered(frame.area(), 72, 76);
    let mut lines = Vec::new();
    for line in &app.cover_lines {
        lines.push(Line::from(Span::styled(line.clone(), styles.normal)));
    }
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(styles.panel_active)
                .style(styles.panel)
                .title(Span::styled(
                    format!(
                        " COVER · {} ",
                        app.cover_source.as_deref().unwrap_or("unknown")
                    ),
                    styles.title,
                ))
                .title_bottom(Span::styled(" esc/c/q:close ", styles.dim)),
        ),
        area,
    );
}

fn draw_blackjack(frame: &mut Frame, app: &App) {
    let styles = app.styles.clone();
    let area = centered(frame.area(), 70, 80);
    let Some(game) = app.blackjack.as_ref() else {
        return;
    };
    let hand = |cards: &[crate::blackjack::Card]| -> String {
        if cards.is_empty() {
            return "[ bekliyor ]".into();
        }
        cards
            .iter()
            .map(|card| {
                if card.hidden {
                    "[▓▓▓]".to_string()
                } else {
                    format!("[{}{}]", card.rank.label(), card.suit.symbol())
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    let dealer_score = if game.phase == crate::blackjack::Phase::Playing {
        format!("{} + ?", game.dealer_visible_value())
    } else if game.dealer_hand.is_empty() {
        "".into()
    } else {
        game.dealer_value().to_string()
    };
    let player_score = if game.player_hand.is_empty() {
        "".into()
    } else {
        game.player_value().to_string()
    };
    let hints = match game.phase {
        crate::blackjack::Phase::Menu => "n:deal · +/-:bahis · b:çık",
        crate::blackjack::Phase::Playing => "h:hit · s:stand · d:double · b:çık",
        crate::blackjack::Phase::Result => "n:yeni el · +/-:bahis · b:çık",
        crate::blackjack::Phase::Dealer => "b:çık",
    };
    let lines = vec![
        Line::from(Span::styled("♠ ♥  BLACKJACK  ♦ ♣", styles.title)),
        Line::from(Span::styled(
            format!("Balance: ${}   Bet: ${}", game.balance, game.bet),
            styles.normal,
        )),
        Line::from(Span::raw("")),
        Line::from(Span::styled(
            format!("DEALER  {dealer_score}"),
            styles.accent,
        )),
        Line::from(Span::styled(hand(&game.dealer_hand), styles.normal)),
        Line::from(Span::raw("")),
        Line::from(Span::styled(format!("YOU  {player_score}"), styles.accent)),
        Line::from(Span::styled(hand(&game.player_hand), styles.normal)),
        Line::from(Span::raw("")),
        Line::from(Span::styled(game.message.clone(), styles.now_playing)),
        Line::from(Span::styled(hints, styles.dim)),
    ];
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(styles.panel_active)
                .style(styles.panel)
                .title(Span::styled(" BLACKJACK ", styles.title)),
        ),
        area,
    );
}

fn draw_store(frame: &mut Frame, app: &App) {
    let styles = app.styles.clone();
    let area = centered(frame.area(), 68, 72);
    let items: Vec<ListItem> = app
        .store_items()
        .iter()
        .enumerate()
        .map(|(index, (name, description))| {
            let enabled = app.store_is_enabled(name);
            let marker = if enabled { "✓" } else { "·" };
            let style = if index == app.store_cursor {
                styles.selected
            } else {
                styles.normal
            };
            ListItem::new(Line::from(Span::styled(
                format!(" {marker} {name:<18} {description}"),
                style,
            )))
        })
        .collect();
    let category = ["PLUGINS", "THEMES", "CATALOGS"][app.store_category.min(2)];
    frame.render_widget(Clear, area);
    frame.render_widget(
        List::new(items).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(styles.panel_active)
                .style(styles.panel)
                .title(Span::styled(format!(" STORE · {category} "), styles.title))
                .title_bottom(Span::styled(
                    " h/l:category · j/k:select · enter:install/enable · esc:close ",
                    styles.dim,
                )),
        ),
        area,
    );
}

fn draw_stats(frame: &mut Frame, app: &App) {
    let styles = app.styles.clone();
    let area = centered(frame.area(), 62, 72);
    let Some(stats) = app.stats_view.as_ref() else {
        return;
    };
    let lines = stats
        .lines
        .iter()
        .skip(app.stats_scroll)
        .map(|line| Line::from(Span::styled(format!(" {line}"), styles.normal)))
        .collect::<Vec<_>>();
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(styles.panel_active)
                .style(styles.panel)
                .title(Span::styled(format!(" {} ", stats.title), styles.title))
                .title_bottom(Span::styled(" j/k:scroll · esc:close ", styles.dim)),
        ),
        area,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use std::fs;

    fn test_app() -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        for rel in ["Jazz/So What.mp3", "Rock/Fade to Black.flac"] {
            let path = dir.path().join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"").unwrap();
        }
        let app = App::new_offline(dir.path()).unwrap();
        (dir, app)
    }

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        let buffer = terminal.backend().buffer();
        let mut text = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                if let Some(cell) = buffer.cell((x, y)) {
                    text.push_str(cell.symbol());
                }
            }
            text.push('\n');
        }
        text
    }

    #[test]
    fn draws_panels_tracks_and_hints() {
        let (_dir, mut app) = test_app();
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| draw(frame, &mut app)).unwrap();

        let text = buffer_text(&terminal);
        assert!(text.contains("PMUSIC"), "başlık çizilmeli:\n{text}");
        assert!(text.contains("COLLECTIONS"), "sol panel başlığı");
        assert!(text.contains("TRACKS"), "sağ panel başlığı");
        assert!(text.contains("So What"), "parça adı görünmeli");
        assert!(text.contains("Jazz"), "klasör adı görünmeli");
        assert!(text.contains("help"), "kısayol ipuçları görünmeli");
    }

    #[test]
    fn help_and_queue_overlays_render() {
        let (_dir, mut app) = test_app();
        app.show_help = true;
        app.open_queue();
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| draw(frame, &mut app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("YARDIM"));
        assert!(text.contains("blackjack"));

        app.show_help = false;
        terminal.draw(|frame| draw(frame, &mut app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("QUEUE"));
    }

    #[test]
    fn search_footer_shows_result_count() {
        let (_dir, mut app) = test_app();
        app.open_search();
        app.set_search_input("fade");
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| draw(frame, &mut app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("/fade"));
        assert!(text.contains("1 sonuç"));
    }

    #[test]
    fn tiny_terminal_does_not_panic() {
        let (_dir, mut app) = test_app();
        let backend = TestBackend::new(12, 4);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| draw(frame, &mut app)).unwrap();
    }

    #[test]
    fn duration_format() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(65), "1:05");
        assert_eq!(format_duration(600), "10:00");
    }
}
