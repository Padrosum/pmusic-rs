//! Çizim: iki panel, albüm paneli, oynatma kutusu, durum çubuğu ve overlay'ler.
//!
//! Yerleşim `layout` ile tek yerde tanımlı; fare isabet testi de aynı
//! dikdörtgenleri kullanır. Satırlar hedef genişliğe tamamlanır, böylece
//! seçim vurgusu tüm satırı kaplar ve sütunlar hizalı kalır.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, Padding, Paragraph, Wrap,
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use pmusic_audio::State;
use pmusic_core::Track;
use pmusic_core::meta::TrackInfo;

use crate::app::{App, Panel};

/// Albüm panelinin açıldığı en düşük terminal genişliği.
pub const WIDE_MIN: u16 = 110;

#[derive(Clone, Copy, Debug)]
pub struct Areas {
    pub header: Rect,
    pub folders: Rect,
    pub tracks: Rect,
    pub album: Option<Rect>,
    pub now: Rect,
    pub footer: Rect,
}

/// Ana yerleşim; çizim ve fare olayları bunu paylaşır.
pub fn layout(area: Rect) -> Areas {
    let now_height: u16 = if area.height >= 16 {
        4
    } else if area.height >= 10 {
        2
    } else {
        0
    };
    let vertical = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(now_height),
        Constraint::Length(1),
    ])
    .split(area);

    let folder_width = ((area.width as u32 * 30) / 100).clamp(12, 46) as u16;
    let wide = area.width >= WIDE_MIN && vertical[1].height >= 12;
    let album_width = if wide {
        ((area.width as u32 * 26) / 100).clamp(28, 40) as u16
    } else {
        0
    };

    let body = if album_width > 0 {
        let split = Layout::horizontal([
            Constraint::Length(folder_width),
            Constraint::Min(24),
            Constraint::Length(album_width),
        ])
        .split(vertical[1]);
        (split[0], split[1], Some(split[2]))
    } else {
        let split = Layout::horizontal([Constraint::Length(folder_width), Constraint::Min(12)])
            .split(vertical[1]);
        (split[0], split[1], None)
    };

    Areas {
        header: vertical[0],
        folders: body.0,
        tracks: body.1,
        album: body.2,
        now: vertical[2],
        footer: vertical[3],
    }
}

/// `mm:ss` biçimi.
pub fn format_duration(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    let areas = layout(frame.area());
    app.art_target = areas.album.map(album_art_size);

    draw_header(frame, app, areas.header);
    draw_folders(frame, app, areas.folders);
    draw_tracks(frame, app, areas.tracks);
    if let Some(album) = areas.album {
        draw_album(frame, app, album);
    }
    draw_now_playing(frame, app, areas.now);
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
}

// ---- metin yardımcıları -------------------------------------------------

fn width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

/// Metni `max` sütuna sığdırır; taşarsa sonuna `…` koyar.
fn fit(text: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    if width(text) <= max {
        return text.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for ch in text.chars() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + ch_width + 1 > max {
            break;
        }
        out.push(ch);
        used += ch_width;
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out.push('…');
    out
}

/// Metni `max` sütuna kırpar; art görsellerinde üç nokta eklemez.
fn clip(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for ch in text.chars() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + ch_width > max {
            break;
        }
        out.push(ch);
        used += ch_width;
    }
    out
}

/// Sola dayalı, hedef genişliğe tamamlanmış metin.
fn fit_pad(text: &str, max: usize) -> String {
    let fitted = fit(text, max);
    let pad = max.saturating_sub(width(&fitted));
    format!("{fitted}{}", " ".repeat(pad))
}

/// Sağa dayalı, hedef genişliğe tamamlanmış metin.
fn fit_pad_start(text: &str, max: usize) -> String {
    let fitted = fit(text, max);
    let pad = max.saturating_sub(width(&fitted));
    format!("{}{fitted}", " ".repeat(pad))
}

/// Sol ve sağ grupları aynı satırda, aradaki boşluğu doldurarak birleştirir.
fn spread(left: Vec<Span<'static>>, right: Vec<Span<'static>>, max: usize) -> Line<'static> {
    let left_width: usize = left.iter().map(|span| width(&span.content)).sum();
    let right_width: usize = right.iter().map(|span| width(&span.content)).sum();
    if left_width + right_width > max {
        return Line::from(left);
    }
    let mut spans = left;
    spans.push(Span::raw(" ".repeat(max - left_width - right_width)));
    spans.extend(right);
    Line::from(spans)
}

fn inset(area: Rect, horizontal: u16, vertical: u16) -> Rect {
    Rect {
        x: area.x.saturating_add(horizontal),
        y: area.y.saturating_add(vertical),
        width: area.width.saturating_sub(horizontal.saturating_mul(2)),
        height: area.height.saturating_sub(vertical.saturating_mul(2)),
    }
}

fn panel_block(app: &App, active: bool) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(if active {
            app.styles.panel_active
        } else {
            app.styles.panel_border
        })
        .style(app.styles.panel)
        .padding(Padding::horizontal(1))
}

/// Panelin üst kenarına başlık ve sağa hizalı sayaç yazar.
fn draw_titles(frame: &mut Frame, app: &App, area: Rect, left: &str, right: &str) {
    if area.width < 6 || area.height == 0 {
        return;
    }
    let label = fit(&format!(" {left} "), area.width as usize - 4);
    let label_width = width(&label) as u16;
    let buffer = frame.buffer_mut();
    buffer.set_string(area.x + 2, area.y, &label, app.styles.title);

    if right.is_empty() {
        return;
    }
    let text = format!(" {right} ");
    let text_width = width(&text) as u16;
    if text_width + 6 <= area.width {
        let x = area.x + area.width - 1 - text_width;
        if x > area.x + 2 + label_width {
            buffer.set_string(x, area.y, &text, app.styles.header_meta);
        }
    }
}

// ---- başlık -------------------------------------------------------------

fn draw_header(frame: &mut Frame, app: &App, area: Rect) {
    if area.height == 0 {
        return;
    }
    let styles = &app.styles;
    let mut left = vec![Span::styled(" ♪ pmusic ", styles.brand)];
    if area.width >= 44 {
        left.push(Span::styled(
            format!("  {}", app.breadcrumb()),
            styles.accent,
        ));
    }
    let mut right = Vec::new();
    if area.width >= 72 {
        right.push(Span::styled(
            format!(
                "{} collections · {} tracks ",
                app.folders.len(),
                app.track_count()
            ),
            styles.dim,
        ));
    }
    frame.render_widget(
        Paragraph::new(spread(left, right, area.width as usize)).style(styles.header),
        area,
    );
}

// ---- koleksiyonlar ------------------------------------------------------

fn draw_folders(frame: &mut Frame, app: &mut App, area: Rect) {
    let styles = app.styles.clone();
    let active = app.focused == Panel::Folders;
    let inner = area.width.saturating_sub(4) as usize;
    let playlists = app.playlist_names();
    let mut items: Vec<ListItem> = Vec::new();

    let total = app.folders.len() + playlists.len();
    for index in 0..total {
        let selected = index == app.left_cursor;
        let (name, count, playlist) = if index < app.folders.len() {
            let folder = &app.folders[index];
            (folder.name.clone(), folder.tracks.len().to_string(), false)
        } else {
            (
                playlists[index - app.folders.len()].clone(),
                String::new(),
                true,
            )
        };

        let base = if selected {
            styles.selected
        } else {
            styles.normal
        };
        let dim = if selected {
            styles.selected
        } else {
            styles.dim
        };
        let marker_style = if selected {
            styles.selected
        } else {
            styles.accent
        };
        let marker = if selected { "› " } else { "  " };
        let count_width = if count.is_empty() {
            0
        } else {
            count.len().max(2) + 1
        };
        let name_width = inner.saturating_sub(2 + count_width);
        let mut spans = vec![
            Span::styled(marker.to_string(), marker_style),
            Span::styled(
                fit_pad(&name, name_width),
                if playlist && !selected {
                    styles.key
                } else {
                    base
                },
            ),
        ];
        if count_width > 0 {
            spans.push(Span::styled(fit_pad_start(&count, count_width), dim));
        }
        items.push(ListItem::new(Line::from(spans)));
    }

    if items.is_empty() {
        items.push(ListItem::new(Line::from(Span::styled(
            fit_pad("müzik klasörü yok — :reload library", inner),
            styles.dim,
        ))));
    }

    let block = panel_block(app, active);
    let inner_area = block.inner(area);
    frame.render_widget(block, area);
    draw_titles(
        frame,
        app,
        area,
        "COLLECTIONS",
        &format!("{:02}", app.folders.len()),
    );

    app.folder_state.select(Some(app.left_cursor));
    let list = List::new(items);
    frame.render_stateful_widget(list, inner_area, &mut app.folder_state);
}

// ---- parçalar -----------------------------------------------------------

fn draw_tracks(frame: &mut Frame, app: &mut App, area: Rect) {
    let styles = app.styles.clone();
    let active = app.focused == Panel::Tracks;
    let inner = area.width.saturating_sub(4) as usize;
    let now_path = app.now_playing.as_ref().map(|track| track.path.clone());
    let mut items: Vec<ListItem> = {
        let tracks = app.current_tracks();
        tracks
            .iter()
            .enumerate()
            .map(|(index, track)| {
                let is_now = now_path.as_ref() == Some(&track.path);
                let selected = index == app.track_idx;
                let info = app.track_info(&track.path);
                ListItem::new(track_row(
                    &styles, index, track, info, selected, is_now, inner,
                ))
            })
            .collect()
    };

    if items.is_empty() {
        items.push(ListItem::new(Line::from(Span::styled(
            fit_pad(
                if app.search_active {
                    "sonuç yok — esc ile aramayı kapat"
                } else {
                    "bu görünümde parça yok"
                },
                inner,
            ),
            styles.dim,
        ))));
    }

    let block = panel_block(app, active);
    let inner_area = block.inner(area);
    frame.render_widget(block, area);
    let title = format!("TRACKS · {}", app.view_title());
    draw_titles(
        frame,
        app,
        area,
        &title,
        &format!("{}", app.current_tracks().len()),
    );

    app.track_state.select(Some(app.track_idx));
    let list = List::new(items);
    frame.render_stateful_widget(list, inner_area, &mut app.track_state);
}

#[allow(clippy::too_many_arguments)]
fn track_row(
    styles: &crate::theme::Styles,
    index: usize,
    track: &Track,
    info: Option<&TrackInfo>,
    selected: bool,
    is_now: bool,
    inner: usize,
) -> Line<'static> {
    let number_width = 5; // " 12  "
    let marker_width = 2; // "▶ " / "  "

    let show_duration = inner >= 36;
    let show_artist = inner >= 46;
    let duration_width = if show_duration { 6 } else { 0 };
    let artist_width = if show_artist {
        (inner / 4).clamp(9, 20)
    } else {
        0
    };
    let title_width =
        inner.saturating_sub(number_width + marker_width + artist_width + duration_width);

    let dim = if selected {
        styles.selected
    } else {
        styles.dim
    };
    let marker_style = if selected {
        styles.selected
    } else if is_now {
        styles.now_playing
    } else {
        styles.accent
    };
    let title_style = if selected {
        styles.selected
    } else if is_now {
        styles.now_playing
    } else {
        styles.normal
    };

    let duration = info
        .and_then(|info| info.duration)
        .map(|value| format_duration(value.as_secs()))
        .unwrap_or_default();
    let artist = info
        .map(|info| info.meta.artist.clone())
        .unwrap_or_default();

    let mut spans = vec![
        Span::styled(fit_pad(&format!("{:>3}", index + 1), number_width), dim),
        Span::styled(
            fit_pad(if is_now { "▶ " } else { "  " }, marker_width),
            marker_style,
        ),
        Span::styled(fit_pad(&track.name, title_width), title_style),
    ];
    if artist_width > 0 {
        spans.push(Span::styled(fit_pad(&artist, artist_width), dim));
    }
    if duration_width > 0 {
        spans.push(Span::styled(fit_pad_start(&duration, duration_width), dim));
    }
    Line::from(spans)
}

// ---- albüm paneli (geniş yerleşim) --------------------------------------

/// Kapak için ayrılan alan: panelin altındaki künyeye yer bırakır.
fn album_art_size(area: Rect) -> (u16, u16) {
    let inner = inset(area, 2, 1);
    let max_height = inner.height.saturating_sub(6);
    let height = ((inner.width as u32 * 55) / 100) as u16;
    (inner.width.max(1), height.max(1).min(max_height))
}

fn draw_album(frame: &mut Frame, app: &App, area: Rect) {
    let styles = app.styles.clone();
    let inner = inset(area, 2, 1);
    let Some(track) = app.now_playing.as_ref() else {
        frame.render_widget(panel_block(app, false), area);
        draw_titles(frame, app, area, "ALBUM", "");
        frame.render_widget(
            Paragraph::new(Span::styled("çalan parça yok", styles.dim))
                .alignment(Alignment::Center),
            inner,
        );
        return;
    };

    let info = app.track_info(&track.path);
    let album = info
        .map(|info| info.meta.album.clone())
        .filter(|value| !value.is_empty())
        .or_else(|| Some(app.now_meta.album.clone()).filter(|value| !value.is_empty()))
        .unwrap_or_default();
    let artist = info
        .map(|info| info.meta.artist.clone())
        .filter(|value| !value.is_empty())
        .or_else(|| Some(app.now_meta.artist.clone()).filter(|value| !value.is_empty()))
        .unwrap_or_default();
    let format = format_label(track, info);

    frame.render_widget(panel_block(app, false), area);
    draw_titles(frame, app, area, "ALBUM", &format);

    let (art_width, art_height) = album_art_size(area);
    let art_area = Rect {
        x: inner.x,
        y: inner.y,
        width: inner.width.min(art_width),
        height: inner.height.min(art_height),
    };

    if let Some(lines) = app.artwork.lines(&track.path, art_width, art_height) {
        let start = art_area.y + art_area.height.saturating_sub(lines.len() as u16) / 2;
        for (offset, text) in lines.iter().enumerate() {
            let y = start + offset as u16;
            if y >= art_area.y + art_area.height {
                break;
            }
            let text = clip(text, art_area.width as usize);
            let x = art_area.x + art_area.width.saturating_sub(width(&text) as u16) / 2;
            frame.buffer_mut().set_string(x, y, &text, styles.normal);
        }
    } else {
        let loading = !app.artwork.missing(&track.path, art_width, art_height);
        draw_cover_placeholder(frame, app, art_area, track, loading);
    }

    let meta_top = art_area.y + art_area.height;
    let mascot_height = if inner.height >= 14 { 3 } else { 0 };
    let meta_area = Rect {
        x: inner.x,
        y: meta_top.min(inner.y + inner.height),
        width: inner.width,
        height: inner
            .y
            .saturating_add(inner.height)
            .saturating_sub(meta_top)
            .saturating_sub(mascot_height),
    };

    let mut lines = Vec::new();
    if !album.is_empty() {
        lines.push(Line::from(Span::styled(album, styles.title)));
    } else {
        lines.push(Line::from(Span::styled(track.name.clone(), styles.normal)));
    }
    if !artist.is_empty() {
        lines.push(Line::from(Span::styled(artist, styles.normal)));
    }
    lines.push(Line::from(Span::styled(
        if format.is_empty() {
            track.ext.trim_start_matches('.').to_uppercase()
        } else {
            format
        },
        styles.dim,
    )));
    frame.render_widget(
        Paragraph::new(lines)
            .style(styles.panel)
            .wrap(Wrap { trim: true }),
        meta_area,
    );

    if mascot_height > 0 {
        let mascot = app.mascot();
        let lines: Vec<Line> = mascot
            .iter()
            .map(|line| Line::from(Span::styled((*line).to_string(), styles.mascot)))
            .collect();
        let start = inner.y + inner.height - mascot_height;
        frame.render_widget(
            Paragraph::new(lines).style(styles.panel),
            Rect {
                x: inner.x + inner.width.saturating_sub(9),
                y: start,
                width: 9.min(inner.width),
                height: mascot_height,
            },
        );
    }
}

fn draw_cover_placeholder(frame: &mut Frame, app: &App, area: Rect, track: &Track, loading: bool) {
    if area.width < 6 || area.height == 0 {
        return;
    }
    let styles = &app.styles;
    let label = "kapak yok";
    let initials = if loading {
        "…".to_string()
    } else {
        album_initials(&app.now_meta.album, &track.name)
    };
    let box_width = (width(&initials) as u16 + 8).max(11).min(area.width);

    if area.height >= 5 && area.width >= box_width + 2 {
        let rect = Rect {
            x: area.x + area.width.saturating_sub(box_width) / 2,
            y: area.y + area.height.saturating_sub(5) / 2,
            width: box_width,
            height: 3,
        };
        frame.render_widget(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(styles.bar_track)
                .style(styles.panel),
            rect,
        );
        frame.render_widget(
            Paragraph::new(Span::styled(initials, styles.title)).alignment(Alignment::Center),
            inset(rect, 2, 1),
        );
        if !loading {
            frame.render_widget(
                Paragraph::new(Span::styled(label, styles.dim)).alignment(Alignment::Center),
                Rect {
                    x: area.x,
                    y: rect.y + 4,
                    width: area.width,
                    height: 1,
                },
            );
        }
        return;
    }

    let text = if loading { "…" } else { label };
    frame.render_widget(
        Paragraph::new(Span::styled(text, styles.dim)).alignment(Alignment::Center),
        Rect {
            x: area.x,
            y: area.y + area.height / 2,
            width: area.width,
            height: 1,
        },
    );
}

/// Kapak yokken albüm adının baş harfleri (en fazla iki sözcük).
fn album_initials(album: &str, fallback: &str) -> String {
    let source = if album.trim().is_empty() {
        fallback
    } else {
        album
    };
    let mut initials = String::new();
    for word in source.split_whitespace() {
        let Some(ch) = word.chars().find(|ch| ch.is_alphanumeric()) else {
            continue;
        };
        initials.extend(ch.to_uppercase());
        if initials.chars().count() == 2 {
            break;
        }
    }
    if initials.is_empty() {
        "♪".to_string()
    } else {
        initials
    }
}

fn format_label(track: &Track, info: Option<&TrackInfo>) -> String {
    let mut parts = Vec::new();
    let ext = track.ext.trim_start_matches('.').to_uppercase();
    let lossy = matches!(ext.as_str(), "MP3" | "WAV" | "AAC" | "OGG");
    if !ext.is_empty() {
        parts.push(ext);
    }
    if let Some(info) = info {
        if let Some(rate) = info.sample_rate {
            let khz = rate as f32 / 1000.0;
            if (khz.fract()).abs() < f32::EPSILON {
                parts.push(format!("{khz:.0} kHz"));
            } else {
                parts.push(format!("{khz:.1} kHz"));
            }
        }
        if let Some(bitrate) = info.bitrate
            && lossy
        {
            parts.push(format!("{} kbps", bitrate / 1000));
        }
        if let Some(depth) = info.bit_depth {
            parts.push(format!("{depth}-bit"));
        }
    }
    parts.join(" · ")
}

// ---- oynatma kutusu -----------------------------------------------------

fn draw_now_playing(frame: &mut Frame, app: &App, area: Rect) {
    if area.height < 2 || area.width < 10 {
        return;
    }
    let styles = &app.styles;
    frame.render_widget(panel_block(app, false), area);
    let state_label = match app.state() {
        State::Playing => "çalıyor",
        State::Paused => "duraklatıldı",
        State::Stopped => "durdu",
    };
    draw_titles(frame, app, area, "NOW PLAYING", state_label);

    let inner = inset(area, 2, 1);
    if inner.height == 0 || inner.width < 8 {
        return;
    }

    let (state_span, title, artist) = match app.now_playing.as_ref() {
        Some(track) => {
            let icon = match app.state() {
                State::Playing => Span::styled("▶", styles.playing),
                State::Paused => Span::styled("⏸", styles.paused),
                State::Stopped => Span::styled("■", styles.stopped),
            };
            let title = if app.now_meta.title.is_empty() {
                track.name.clone()
            } else {
                app.now_meta.title.clone()
            };
            (icon, title, app.now_meta.artist.clone())
        }
        None => (
            Span::styled("■", styles.stopped),
            "bir parça seç ve enter'a bas".to_string(),
            String::new(),
        ),
    };

    let mut left = vec![state_span, Span::raw("  ")];
    if app.now_playing.is_some() {
        left.push(Span::styled(title, styles.now_playing));
        if !artist.is_empty() {
            left.push(Span::styled(format!(" — {artist}"), styles.dim));
        }
    } else {
        left.push(Span::styled(title, styles.dim));
    }
    let mut right = Vec::new();
    if area.width >= 84 && !app.now_meta.album.is_empty() {
        right.push(Span::styled(app.now_meta.album.clone(), styles.dim));
    }
    frame.render_widget(
        Paragraph::new(spread(left, right, inner.width as usize)).style(styles.panel),
        Rect {
            x: inner.x,
            y: inner.y,
            width: inner.width,
            height: 1,
        },
    );
    if inner.height < 2 {
        return;
    }

    let (ratio, elapsed, total) = app.progress();
    let volume = format!("{}%", (app.volume * 100.0).round() as u32);
    let mut right = Vec::new();
    if app.loop_enabled {
        right.push(Span::styled("↺  ", styles.accent));
    }
    right.push(Span::styled(volume, styles.dim));
    if area.width >= 96 {
        right.push(Span::styled(
            format!("  {}", app.mascot_line()),
            styles.mascot,
        ));
    }
    let right_width: usize = right.iter().map(|span| width(&span.content)).sum();
    let bar_width = (inner.width as usize)
        .saturating_sub(12)
        .saturating_sub(right_width)
        .saturating_sub(1);

    let mut left = vec![Span::styled(
        format!("{} ", format_duration(elapsed.as_secs())),
        styles.dim,
    )];
    if bar_width >= 8 {
        left.extend(progress_spans(ratio, bar_width, styles));
        left.push(Span::raw(" "));
    }
    left.push(Span::styled(format_duration(total.as_secs()), styles.dim));

    frame.render_widget(
        Paragraph::new(spread(left, right, inner.width as usize)).style(styles.panel),
        Rect {
            x: inner.x,
            y: inner.y + 1,
            width: inner.width,
            height: 1,
        },
    );
}

fn progress_spans(ratio: f32, width: usize, styles: &crate::theme::Styles) -> Vec<Span<'static>> {
    let ratio = ratio.clamp(0.0, 1.0);
    let filled = ((ratio * width as f32).round() as usize).min(width);
    let mut spans = Vec::new();
    if filled > 0 {
        spans.push(Span::styled("━".repeat(filled), styles.bar_fill));
    }
    if filled < width {
        if filled > 0 {
            spans.push(Span::styled("●", styles.bar_fill));
        }
        let rest = width - filled - usize::from(filled > 0);
        if rest > 0 {
            spans.push(Span::styled("─".repeat(rest), styles.bar_track));
        }
    }
    spans
}

// ---- alt satır ----------------------------------------------------------

fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let styles = &app.styles;
    if area.height == 0 {
        return;
    }
    if app.command_active {
        draw_command_line(frame, app, area);
        return;
    }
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

    let pairs = footer_hints(app);
    let right = if area.width >= 56 {
        format!(
            "vol {}%{} ",
            (app.volume * 100.0).round() as u32,
            if app.loop_enabled { " · ↺" } else { "" }
        )
    } else {
        String::new()
    };
    let reserve = width(&right);
    let mut spans = vec![Span::raw(" ")];
    let mut used = 1;
    let mut added = 0;
    for (index, (key, label)) in pairs.into_iter().enumerate() {
        let separator = usize::from(index > 0) * 3;
        let chunk = separator + width(key) + 1 + width(label);
        if used + chunk + reserve > area.width as usize {
            break;
        }
        if index > 0 {
            spans.push(Span::styled(" · ", styles.bar_track));
        }
        spans.push(Span::styled(key.to_string(), styles.key));
        spans.push(Span::styled(format!(" {label}"), styles.dim));
        used += chunk;
        added += 1;
    }
    if added == 0 {
        // Kısa terminalde yalnız en gerekli ipucu kalır.
        let line = if area.width >= 9 {
            Line::from(vec![
                Span::styled(" ?", styles.key),
                Span::styled(" yardım", styles.dim),
            ])
        } else {
            Line::from(Span::styled(" ?", styles.key))
        };
        frame.render_widget(Paragraph::new(line), area);
        return;
    }
    if !right.is_empty() && used < area.width as usize {
        let gap = (area.width as usize).saturating_sub(used + reserve);
        spans.push(Span::raw(" ".repeat(gap)));
        spans.push(Span::styled(right, styles.dim));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn footer_hints(app: &App) -> Vec<(&'static str, &'static str)> {
    if app.show_help {
        return vec![("?", "kapat"), (":", "komut"), ("q", "çık")];
    }
    if app.show_queue {
        return vec![
            ("j/k", "seç"),
            ("J/K", "taşı"),
            ("enter", "çal"),
            ("c", "temizle"),
            ("esc", "kapat"),
        ];
    }
    if app.online_search_active {
        return vec![("enter", "ara/seç"), ("esc", "kapat")];
    }
    if app.show_cover || app.stats_view.is_some() || app.show_store || app.show_blackjack {
        return vec![("esc", "kapat")];
    }
    match app.focused {
        Panel::Folders => vec![
            ("j/k", "gez"),
            ("l", "parçalar"),
            ("enter", "aç"),
            ("a", "kuyruğa ekle"),
            ("/", "ara"),
            (":", "komut"),
            ("?", "yardım"),
        ],
        Panel::Tracks => vec![
            ("j/k", "gez"),
            ("h", "klasörler"),
            ("enter", "çal"),
            ("boşluk", "duraklat"),
            ("n/p", "önceki/sonraki"),
            ("a", "kuyruğa ekle"),
            ("/", "ara"),
            (":", "komut"),
            ("?", "yardım"),
        ],
    }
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

// ---- overlay'ler --------------------------------------------------------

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

fn overlay_block(app: &App) -> Block<'static> {
    panel_block(app, true)
}

fn draw_queue(frame: &mut Frame, app: &mut App) {
    let styles = app.styles.clone();
    let area = centered(frame.area(), 60, 70);
    let inner = area.width.saturating_sub(4) as usize;
    let items: Vec<ListItem> = if app.queue.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            fit_pad("kuyruk boş — `a` ile ekle", inner),
            styles.dim,
        )))]
    } else {
        app.queue
            .iter()
            .enumerate()
            .map(|(index, track)| {
                let selected = index == app.queue_cursor;
                let style = if selected {
                    styles.selected
                } else {
                    styles.normal
                };
                ListItem::new(Line::from(Span::styled(
                    fit_pad(&format!(" {:>2}. {}", index + 1, track.name), inner),
                    style,
                )))
            })
            .collect()
    };

    let block = overlay_block(app)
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
            overlay_block(app)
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
            overlay_block(app)
                .title(Span::styled(" KOMUT YARDIMI ", styles.title))
                .title_bottom(Span::styled(" ↑/↓ kaydır · esc kapat ", styles.dim)),
        ),
        area,
    );
}

fn draw_online_search(frame: &mut Frame, app: &App) {
    let styles = app.styles.clone();
    let area = centered(frame.area(), 78, 78);
    let inner = area.width.saturating_sub(4) as usize;
    let items: Vec<ListItem> = if app.online_results.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            if app.online_state.is_empty() {
                "sorgu yazıp enter'a bas".to_string()
            } else {
                app.online_state.clone()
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
                    fit_pad(
                        &format!(
                            " {:>2}. {} · {} · {}",
                            index + 1,
                            result.title,
                            result.uploader,
                            duration
                        ),
                        inner,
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
            overlay_block(app)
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
            overlay_block(app)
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
        Paragraph::new(lines)
            .block(overlay_block(app).title(Span::styled(" BLACKJACK ", styles.title))),
        area,
    );
}

fn draw_store(frame: &mut Frame, app: &App) {
    let styles = app.styles.clone();
    let area = centered(frame.area(), 68, 72);
    let inner = area.width.saturating_sub(4) as usize;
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
                fit_pad(&format!(" {marker} {name:<18} {description}"), inner),
                style,
            )))
        })
        .collect();
    let category = ["PLUGINS", "THEMES", "CATALOGS"][app.store_category.min(2)];
    frame.render_widget(Clear, area);
    frame.render_widget(
        List::new(items).block(
            overlay_block(app)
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
            overlay_block(app)
                .title(Span::styled(format!(" {} ", stats.title), styles.title))
                .title_bottom(Span::styled(" j/k:scroll · esc:close ", styles.dim)),
        ),
        area,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Theme;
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
        assert!(text.contains("pmusic"), "başlık çizilmeli:\n{text}");
        assert!(text.contains("COLLECTIONS"), "sol panel başlığı");
        assert!(text.contains("TRACKS"), "sağ panel başlığı");
        assert!(text.contains("So What"), "parça adı görünmeli");
        assert!(text.contains("Jazz"), "klasör adı görünmeli");
        assert!(text.contains("NOW PLAYING"), "oynatma kutusu");
        assert!(text.contains("yardım"), "kısayol ipuçları görünmeli");
        assert!(text.contains("╭"), "yuvarlak kenarlık");
    }

    #[test]
    fn wide_layout_adds_album_panel_and_columns() {
        let (_dir, mut app) = test_app();
        let area = Rect::new(0, 0, 140, 34);
        let areas = layout(area);
        assert!(areas.album.is_some(), "geniş terminalde albüm paneli");

        // Arka plan taramasının sonucunu taklit et: sanatçı ve süre kolonları.
        let track = app.current_tracks()[0].clone();
        app.probe.insert_for_test(
            &track.path,
            TrackInfo {
                meta: pmusic_core::Meta {
                    artist: "Miles Davis".into(),
                    album: "Kind of Blue".into(),
                    ..Default::default()
                },
                duration: Some(std::time::Duration::from_secs(545)),
                ..Default::default()
            },
        );

        let backend = TestBackend::new(140, 34);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| draw(frame, &mut app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("ALBUM"), "albüm paneli başlığı");
        assert!(text.contains("Miles Davis"), "sanatçı kolonu");
        assert!(text.contains("9:05"), "süre kolonu");
    }

    #[test]
    fn narrow_and_tiny_layouts_do_not_panic() {
        let (_dir, mut app) = test_app();
        for (width, height) in [(90, 24), (60, 16), (40, 10), (20, 6), (12, 4)] {
            let backend = TestBackend::new(width, height);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal.draw(|frame| draw(frame, &mut app)).unwrap();
            assert!(layout(Rect::new(0, 0, width, height)).album.is_none());
        }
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
    fn footer_hints_follow_focus() {
        let (_dir, mut app) = test_app();
        app.focus_tracks();
        let hints = footer_hints(&app);
        assert!(hints.iter().any(|(_, label)| *label == "duraklat"));
        app.focus_folders();
        let hints = footer_hints(&app);
        assert!(hints.iter().any(|(_, label)| *label == "aç"));
    }

    #[test]
    fn selection_pads_to_full_width() {
        let styles = crate::theme::Styles::from_theme(&Theme::default());
        let track = Track {
            name: "So What".into(),
            path: "/tmp/so what.mp3".into(),
            ext: ".mp3".into(),
        };
        let line = track_row(&styles, 0, &track, None, true, false, 60);
        let total: usize = line.spans.iter().map(|span| width(&span.content)).sum();
        assert_eq!(total, 60);
        assert!(
            line.spans
                .iter()
                .all(|span| span.style.bg == styles.selected.bg),
            "seçili satırın tamamı aynı arka planı taşımalı"
        );
    }

    #[test]
    fn layout_switches_to_wide_mode_at_threshold() {
        let narrow = layout(Rect::new(0, 0, 109, 30));
        assert!(narrow.album.is_none());
        assert!(narrow.tracks.width > 0);
        let wide = layout(Rect::new(0, 0, 110, 30));
        assert!(wide.album.is_some());
        assert!(wide.tracks.width >= 24);
        let short = layout(Rect::new(0, 0, 140, 14));
        assert!(short.album.is_none(), "kısa gövdede albüm paneli açılmaz");
    }

    #[test]
    fn fit_pads_and_clips_to_requested_width() {
        assert_eq!(fit_pad("abc", 6), "abc   ");
        assert_eq!(fit_pad_start("7:00", 6), "  7:00");
        assert_eq!(width(&fit("çok uzun bir başlık", 8)), 8);
        assert!(fit("çok uzun bir başlık", 8).ends_with('…'));
        assert_eq!(clip("abcdef", 3), "abc");
        assert_eq!(width(&clip("şarkı adı", 5)), 5);
    }

    #[test]
    fn album_initials_fall_back_to_track_name() {
        assert_eq!(album_initials("Kind of Blue", ""), "KO");
        assert_eq!(album_initials("", "So What"), "SW");
        assert_eq!(album_initials("", ""), "♪");
    }

    #[test]
    fn duration_format() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(65), "1:05");
        assert_eq!(format_duration(600), "10:00");
    }
}
