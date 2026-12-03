//! Çizim: sekme satırı, görünüm gövdesi, mini oynatıcı, durum satırı ve
//! üst katmanlar.
//!
//! Tasarım ilkeleri (`ROADMAP.md` Faz 2):
//! - İçerik önce: panel kutuları yok; bölümler tek çizgiyle ayrılır.
//! - Tek odak: etkin bölümün başlığı vurgulu, seçili satır tam genişlikte.
//! - Kademeli ayrıntı: sütunlar ve albüm paneli genişlik arttıkça eklenir.
//! - Listeler sanaldır: yalnız ekranda görünen satırlar üretilir; 50k
//!   parçalık klasörde de kare maliyeti görünür satır sayısıyla orantılıdır.
//! - ASCII ve renksiz kiplerde de okunaklı (`ui::Glyphs`, `Styles`).
//!
//! Yerleşim `layout` ile tek yerde tanımlı; fare isabet testi aynı
//! dikdörtgenleri kullanır.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::symbols::border;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, ListState, Padding, Paragraph, Wrap};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use pmusic_audio::State;
use pmusic_core::Track;
use pmusic_core::meta::TrackInfo;

use crate::app::{App, Panel};
use crate::keys::Action;
use crate::ui::{Glyphs, View, fuzzy_score};

/// Albüm panelinin açıldığı en düşük terminal genişliği.
pub const WIDE_MIN: u16 = 110;

/// ASCII çerçeve: `+--+` ve `|`.
const ASCII_BORDER: border::Set = border::Set {
    top_left: "+",
    top_right: "+",
    bottom_left: "+",
    bottom_right: "+",
    vertical_left: "|",
    vertical_right: "|",
    horizontal_top: "-",
    horizontal_bottom: "-",
};

#[derive(Clone, Copy, Debug, Default)]
pub struct Areas {
    /// Sekme satırı.
    pub header: Rect,
    /// Kenar çubuğu başlığı ve liste satırları (başlık hariç).
    pub folders: Rect,
    /// Parça listesi satırları (sütun başlığı hariç).
    pub tracks: Rect,
    pub album: Option<Rect>,
    /// Mini oynatıcı.
    pub now: Rect,
    /// Durum satırı.
    pub footer: Rect,
    /// Görünüm gövdesinin tamamı (kuyruk ve istatistik bunu kullanır).
    pub body: Rect,
}

/// Mini oynatıcının yüksekliği: yüksek terminalde iki satır, kısa
/// terminalde bir satır, çok kısada hiç.
fn player_height(height: u16) -> u16 {
    if height >= 12 {
        2
    } else if height >= 6 {
        1
    } else {
        0
    }
}

/// Ana yerleşim (albüm paneli açık sayılır); çizim ve fare olayları bunu
/// paylaşır.
pub fn layout(area: Rect) -> Areas {
    layout_with(area, true)
}

pub fn layout_with(area: Rect, album_panel: bool) -> Areas {
    let player = player_height(area.height);
    let rule = u16::from(area.height >= 16);
    let vertical = Layout::vertical([
        Constraint::Length(u16::from(area.height >= 3)),
        Constraint::Min(1),
        Constraint::Length(rule),
        Constraint::Length(player),
        Constraint::Length(u16::from(area.height >= 2)),
    ])
    .split(area);
    let body = vertical[1];

    let sidebar_width = ((area.width as u32 * 28) / 100).clamp(10, 40) as u16;
    let wide = album_panel && area.width >= WIDE_MIN && body.height >= 12;
    let album_width = if wide {
        ((area.width as u32 * 26) / 100).clamp(28, 40) as u16
    } else {
        0
    };
    let columns = Layout::horizontal([
        Constraint::Length(sidebar_width),
        Constraint::Length(1),
        Constraint::Min(10),
        Constraint::Length(u16::from(wide)),
        Constraint::Length(album_width),
    ])
    .split(body);

    // Liste başlıkları için birer satır.
    let below_title = |rect: Rect| Rect {
        y: rect.y.saturating_add(1).min(rect.y + rect.height),
        height: rect.height.saturating_sub(1),
        ..rect
    };
    Areas {
        header: vertical[0],
        folders: below_title(columns[0]),
        tracks: below_title(columns[2]),
        album: wide.then_some(columns[4]),
        now: Rect {
            y: vertical[3].y,
            height: vertical[3].height,
            ..vertical[3]
        },
        footer: vertical[4],
        body,
    }
}

/// `mm:ss` biçimi.
pub fn format_duration(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    let full = frame.area();
    frame.render_widget(Block::default().style(app.styles.panel), full);
    let areas = layout_with(full, app.prefs.album_panel);
    app.art_target = match app.current_view() {
        View::Library => areas.album.map(album_art_size),
        _ => None,
    };

    draw_tabs(frame, app, areas.header);
    match app.current_view() {
        View::Library => {
            draw_sidebar(frame, app, &areas);
            draw_vrule(
                frame,
                app,
                areas.body,
                areas.folders.x + areas.folders.width,
            );
            draw_tracks(frame, app, &areas);
            if let Some(album) = areas.album {
                draw_vrule(frame, app, areas.body, album.x.saturating_sub(1));
                draw_album(frame, app, album);
            }
        }
        View::Queue => draw_queue_view(frame, app, areas.body),
        View::Stats => draw_stats_view(frame, app, areas.body),
    }
    if areas.body.y + areas.body.height < areas.now.y {
        draw_hrule(frame, app, areas.body.y + areas.body.height, full);
    }
    draw_player(frame, app, areas.now);
    draw_status(frame, app, areas.footer);

    if app.command_active {
        draw_command_palette(frame, app, areas.footer);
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
    #[cfg(feature = "games")]
    if app.show_blackjack {
        draw_blackjack(frame, app);
    }
    if app.show_store {
        draw_store(frame, app);
    }
}

// ---- metin yardımcıları -------------------------------------------------

fn width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

/// Metni `max` sütuna sığdırır; taşarsa sonuna `…` koyar.
fn fit(text: &str, max: usize) -> String {
    fit_with(text, max, "…")
}

fn fit_with(text: &str, max: usize, ellipsis: &str) -> String {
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
        if used + ch_width + width(ellipsis) > max {
            break;
        }
        out.push(ch);
        used += ch_width;
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out.push_str(ellipsis);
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
/// Sığmazsa sağ grup düşer.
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

fn row(area: Rect, offset: u16) -> Rect {
    Rect {
        y: area.y + offset,
        height: 1,
        ..area
    }
}

/// Seçimi görünür tutan kaydırma ofseti. Mevcut ofset seçimi gösteriyorsa
/// korunur; böylece liste her tuşta zıplamaz.
pub fn scroll_offset(len: usize, selected: usize, height: usize, current: usize) -> usize {
    if height == 0 || len <= height {
        return 0;
    }
    let max_offset = len - height;
    let mut offset = current.min(max_offset);
    if selected < offset {
        offset = selected;
    } else if selected >= offset + height {
        offset = selected + 1 - height;
    }
    offset.min(max_offset)
}

/// Sanal liste: yalnız görünen pencereyi çizer ve ofseti durum nesnesine
/// yazar (fare isabet testi oradan okur).
fn draw_virtual<F>(
    frame: &mut Frame,
    area: Rect,
    state: &mut ListState,
    len: usize,
    selected: usize,
    mut line_at: F,
) where
    F: FnMut(usize) -> Line<'static>,
{
    let height = area.height as usize;
    let offset = scroll_offset(len, selected, height, state.offset());
    *state.offset_mut() = offset;
    state.select(Some(selected));
    let end = (offset + height).min(len);
    let lines: Vec<Line> = (offset..end).map(&mut line_at).collect();
    frame.render_widget(Paragraph::new(lines), area);
}

fn draw_vrule(frame: &mut Frame, app: &App, body: Rect, x: u16) {
    if x >= body.x + body.width {
        return;
    }
    let buffer = frame.buffer_mut();
    for y in body.y..body.y + body.height {
        buffer.set_string(x, y, app.glyphs.vrule, app.styles.panel_border);
    }
}

fn draw_hrule(frame: &mut Frame, app: &App, y: u16, full: Rect) {
    let line = app.glyphs.rule.repeat(full.width as usize);
    frame
        .buffer_mut()
        .set_string(full.x, y, line, app.styles.panel_border);
}

/// Bölüm başlığı: etkin bölümde vurgulu, sağda sayaç.
fn section_title(app: &App, area: Rect, title: &str, count: &str, active: bool) -> Line<'static> {
    let style = if active {
        app.styles.title
    } else {
        app.styles.dim
    };
    spread(
        vec![Span::styled(fit(title, area.width as usize), style)],
        vec![Span::styled(count.to_string(), app.styles.dim)],
        area.width as usize,
    )
}

/// Bir eylemin ilk tuşu (ipuçlarında yeniden atanmış tuşu göstermek için).
fn key_of(app: &App, action: Action) -> String {
    let label = app.keymap.label(action);
    label.split(" / ").next().unwrap_or_default().to_string()
}

fn overlay_block(app: &App) -> Block<'static> {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(app.styles.panel_active)
        .style(app.styles.panel)
        .padding(Padding::horizontal(1));
    if app.glyphs.rounded {
        block.border_type(BorderType::Rounded)
    } else {
        block.border_set(ASCII_BORDER)
    }
}

// ---- sekme satırı -------------------------------------------------------

fn draw_tabs(frame: &mut Frame, app: &App, area: Rect) {
    if area.height == 0 {
        return;
    }
    let styles = &app.styles;
    let current = app.current_view();
    let mut left = vec![Span::styled(
        format!(" {} pmusic ", app.glyphs.brand),
        styles.brand,
    )];
    let compact = area.width < 60;
    for view in View::ALL {
        let label = if compact {
            format!(" {} ", view.number())
        } else {
            format!(" {} {} ", view.number(), view.label())
        };
        let style = if view == current {
            styles.selected
        } else {
            styles.dim
        };
        left.push(Span::raw(" "));
        left.push(Span::styled(label, style));
    }
    let mut right = Vec::new();
    if area.width >= 80 {
        right.push(Span::styled(
            format!("{} parça ", app.track_count()),
            styles.dim,
        ));
    }
    frame.render_widget(
        Paragraph::new(spread(left, right, area.width as usize)).style(styles.header),
        area,
    );
}

// ---- kütüphane: kenar çubuğu --------------------------------------------

fn draw_sidebar(frame: &mut Frame, app: &mut App, areas: &Areas) {
    let area = areas.folders;
    if area.width < 4 {
        return;
    }
    let title_area = Rect {
        y: area.y.saturating_sub(1),
        height: 1,
        ..area
    };
    let active = app.focused == Panel::Folders && !app.search_active;
    let title = section_title(
        app,
        title_area,
        " Klasörler",
        &format!("{} ", app.folders.len()),
        active,
    );
    frame.render_widget(Paragraph::new(title), title_area);
    if area.height == 0 {
        return;
    }

    let styles = app.styles.clone();
    let glyphs = app.glyphs;
    let playlists = app.playlist_names();
    let folder_count = app.folders.len();
    let total = folder_count + playlists.len();
    // Sağdaki ayraçla arada bir boşluk kalsın.
    let inner = area.width.saturating_sub(1) as usize;
    if total == 0 {
        frame.render_widget(
            Paragraph::new(Span::styled(
                fit(" müzik yok — :reload library", inner),
                styles.dim,
            )),
            row(area, 0),
        );
        return;
    }

    let rows: Vec<(String, String, bool)> = (0..total)
        .map(|index| {
            if index < folder_count {
                let folder = &app.folders[index];
                (folder.name.clone(), folder.tracks.len().to_string(), false)
            } else {
                (playlists[index - folder_count].clone(), String::new(), true)
            }
        })
        .collect();
    let cursor = app.left_cursor.min(total - 1);
    let selected_folder = app.folder_idx;
    let showing_playlist = app.catalog_view.is_some();
    draw_virtual(frame, area, &mut app.folder_state, total, cursor, |index| {
        let (name, count, playlist) = &rows[index];
        let selected = index == cursor;
        let open = if *playlist {
            showing_playlist && index == cursor
        } else {
            !showing_playlist && index == selected_folder
        };
        let base = if selected && active {
            styles.selected
        } else if open {
            styles.accent
        } else if *playlist {
            styles.key
        } else {
            styles.normal
        };
        let marker = if selected {
            format!("{} ", glyphs.marker)
        } else if *playlist {
            if glyphs.rounded { "♫ " } else { "* " }.to_string()
        } else {
            "  ".to_string()
        };
        let count_width = if count.is_empty() { 0 } else { count.len() + 1 };
        let name_width = inner.saturating_sub(1 + width(&marker) + count_width);
        let mut spans = vec![
            Span::styled(" ".to_string(), base),
            Span::styled(marker, base),
            Span::styled(fit_pad(name, name_width), base),
        ];
        if count_width > 0 {
            let count_style = if selected && active {
                styles.selected
            } else {
                styles.dim
            };
            spans.push(Span::styled(fit_pad_start(count, count_width), count_style));
        }
        Line::from(spans)
    });
}

// ---- kütüphane: parça listesi -------------------------------------------

/// Parça listesinin sütun genişlikleri.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TrackColumns {
    number: usize,
    marker: usize,
    title: usize,
    artist: usize,
    duration: usize,
}

fn track_columns(inner: usize) -> TrackColumns {
    let number = if inner >= 30 { 4 } else { 0 };
    let marker = 2;
    let duration = if inner >= 36 { 6 } else { 0 };
    let artist = if inner >= 50 {
        (inner / 4).clamp(10, 24)
    } else {
        0
    };
    TrackColumns {
        number,
        marker,
        title: inner.saturating_sub(number + marker + artist + duration),
        artist,
        duration,
    }
}

fn draw_tracks(frame: &mut Frame, app: &mut App, areas: &Areas) {
    let area = areas.tracks;
    if area.width < 4 {
        return;
    }
    let styles = app.styles.clone();
    let glyphs = app.glyphs;
    let active = app.focused == Panel::Tracks || app.search_active;
    let inner = area.width.saturating_sub(1) as usize;
    let columns = track_columns(inner);

    let header_area = Rect {
        y: area.y.saturating_sub(1),
        height: 1,
        ..area
    };
    let title = if app.search_active {
        format!(" Arama · {}", app.search_input)
    } else if app.search_filter_active() {
        format!(" Arama · {} · esc: temizle", app.search_input)
    } else {
        format!(" {}", app.view_title())
    };
    let count = app.current_tracks().len();
    frame.render_widget(
        Paragraph::new(section_title(
            app,
            header_area,
            &title,
            &format!("{count} "),
            active,
        )),
        header_area,
    );
    if area.height == 0 {
        return;
    }

    if count == 0 {
        let message = if app.search_active {
            "eşleşme yok — esc ile aramayı kapat"
        } else {
            "bu görünümde parça yok"
        };
        frame.render_widget(
            Paragraph::new(Span::styled(fit(&format!(" {message}"), inner), styles.dim)),
            row(area, 0),
        );
        return;
    }

    let now_path = app.now_playing.as_ref().map(|track| track.path.clone());
    let selected = app.track_idx.min(count - 1);
    let height = area.height as usize;
    let offset = scroll_offset(count, selected, height, app.track_state.offset());
    *app.track_state.offset_mut() = offset;
    app.track_state.select(Some(selected));
    let end = (offset + height).min(count);
    let lines: Vec<Line> = {
        let tracks = &app.current_tracks()[offset..end];
        tracks
            .iter()
            .enumerate()
            .map(|(position, track)| {
                let index = offset + position;
                let is_now = now_path.as_ref() == Some(&track.path);
                track_row(
                    &styles,
                    &glyphs,
                    index,
                    track,
                    app.track_info(&track.path),
                    index == selected && active,
                    is_now,
                    columns,
                )
            })
            .collect()
    };
    frame.render_widget(Paragraph::new(lines), area);
}

#[allow(clippy::too_many_arguments)]
fn track_row(
    styles: &crate::theme::Styles,
    glyphs: &Glyphs,
    index: usize,
    track: &Track,
    info: Option<&TrackInfo>,
    selected: bool,
    is_now: bool,
    columns: TrackColumns,
) -> Line<'static> {
    let pick = |selected_style: Style, other: Style| {
        if selected { selected_style } else { other }
    };
    let dim = pick(styles.selected, styles.dim);
    let title_style = if selected {
        styles.selected
    } else if is_now {
        styles.now_playing
    } else {
        styles.normal
    };
    let marker_style = if selected {
        styles.selected
    } else {
        styles.now_playing
    };

    let title = info
        .map(|info| info.meta.title.as_str())
        .filter(|title| !title.is_empty())
        .unwrap_or(&track.name)
        .to_string();
    let duration = info
        .and_then(|info| info.duration)
        .map(|value| format_duration(value.as_secs()))
        .unwrap_or_default();
    let artist = info
        .map(|info| info.meta.artist.clone())
        .unwrap_or_default();

    let mut spans = vec![Span::styled(" ".to_string(), title_style)];
    if columns.number > 0 {
        spans.push(Span::styled(
            fit_pad(&format!("{:>3}", index + 1), columns.number),
            dim,
        ));
    }
    spans.push(Span::styled(
        fit_pad(if is_now { glyphs.now } else { "" }, columns.marker),
        marker_style,
    ));
    spans.push(Span::styled(fit_pad(&title, columns.title), title_style));
    if columns.artist > 0 {
        spans.push(Span::styled(fit_pad(&artist, columns.artist), dim));
    }
    if columns.duration > 0 {
        spans.push(Span::styled(
            fit_pad_start(&duration, columns.duration),
            dim,
        ));
    }
    Line::from(spans)
}

// ---- albüm paneli (geniş yerleşim) --------------------------------------

/// Kapak için ayrılan alan: panelin altındaki künyeye yer bırakır.
fn album_art_size(area: Rect) -> (u16, u16) {
    let inner = inset(area, 1, 1);
    let max_height = inner.height.saturating_sub(6);
    let height = ((inner.width as u32 * 55) / 100) as u16;
    (inner.width.max(1), height.max(1).min(max_height))
}

fn draw_album(frame: &mut Frame, app: &App, area: Rect) {
    let styles = app.styles.clone();
    let inner = inset(area, 1, 1);
    let title_area = Rect { height: 1, ..area };
    let Some(track) = app.now_playing.as_ref() else {
        frame.render_widget(
            Paragraph::new(Span::styled(" Albüm", styles.dim)),
            title_area,
        );
        frame.render_widget(
            Paragraph::new(Span::styled("çalan parça yok", styles.dim))
                .alignment(Alignment::Center),
            row(inner, inner.height / 2),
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
    frame.render_widget(
        Paragraph::new(section_title(app, title_area, " Albüm", "", false)),
        title_area,
    );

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
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), meta_area);

    if mascot_height > 0 {
        let lines: Vec<Line> = app
            .mascot()
            .iter()
            .map(|line| Line::from(Span::styled((*line).to_string(), styles.mascot)))
            .collect();
        frame.render_widget(
            Paragraph::new(lines),
            Rect {
                x: inner.x + inner.width.saturating_sub(9),
                y: inner.y + inner.height - mascot_height,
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
    let initials = if loading {
        app.glyphs.ellipsis.to_string()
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
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(styles.bar_track);
        let block = if app.glyphs.rounded {
            block.border_type(BorderType::Rounded)
        } else {
            block.border_set(ASCII_BORDER)
        };
        frame.render_widget(block, rect);
        frame.render_widget(
            Paragraph::new(Span::styled(initials, styles.title)).alignment(Alignment::Center),
            inset(rect, 2, 1),
        );
        if !loading {
            frame.render_widget(
                Paragraph::new(Span::styled("kapak yok", styles.dim)).alignment(Alignment::Center),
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

    let text = if loading {
        app.glyphs.ellipsis
    } else {
        "kapak yok"
    };
    frame.render_widget(
        Paragraph::new(Span::styled(text, styles.dim)).alignment(Alignment::Center),
        row(area, area.height / 2),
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
    let lossy = matches!(ext.as_str(), "MP3" | "WAV" | "AAC" | "OGG" | "OPUS" | "M4A");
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

// ---- kuyruk görünümü ----------------------------------------------------

fn draw_queue_view(frame: &mut Frame, app: &mut App, body: Rect) {
    if body.height == 0 {
        return;
    }
    let styles = app.styles.clone();
    let title_area = row(body, 0);
    frame.render_widget(
        Paragraph::new(section_title(
            app,
            title_area,
            " Kuyruk",
            &format!("{} ", app.queue.len()),
            true,
        )),
        title_area,
    );
    let list = Rect {
        y: body.y + 1,
        height: body.height.saturating_sub(1),
        ..body
    };
    if list.height == 0 {
        return;
    }
    if app.queue.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                fit(
                    &format!(
                        " kuyruk boş — kütüphanede {} ile ekle",
                        key_of(app, Action::Enqueue)
                    ),
                    list.width as usize,
                ),
                styles.dim,
            )),
            row(list, 0),
        );
        return;
    }
    let inner = list.width.saturating_sub(1) as usize;
    let cursor = app.queue_cursor.min(app.queue.len() - 1);
    let names: Vec<String> = app.queue.iter().map(|track| track.name.clone()).collect();
    let len = names.len();
    draw_virtual(frame, list, &mut app.queue_state, len, cursor, |index| {
        let style = if index == cursor {
            styles.selected
        } else {
            styles.normal
        };
        Line::from(vec![
            Span::styled(
                fit_pad(&format!(" {:>3}  ", index + 1), 7),
                styles.dim.patch(if index == cursor {
                    styles.selected
                } else {
                    Style::default()
                }),
            ),
            Span::styled(fit_pad(&names[index], inner.saturating_sub(7)), style),
        ])
    });
}

// ---- istatistik görünümü ------------------------------------------------

fn draw_stats_view(frame: &mut Frame, app: &App, body: Rect) {
    let Some(stats) = app.stats_view.as_ref() else {
        return;
    };
    if body.height == 0 {
        return;
    }
    let styles = &app.styles;
    let mut tabs = vec![Span::styled(" İstatistik ", styles.title)];
    for (period, label) in [("today", "Bugün"), ("week", "Bu hafta"), ("all", "Tümü")] {
        let style = if stats.artist.is_none() && stats.period == period {
            styles.selected
        } else {
            styles.dim
        };
        tabs.push(Span::raw(" "));
        tabs.push(Span::styled(format!(" {label} "), style));
    }
    if let Some(artist) = &stats.artist {
        tabs.push(Span::styled(format!("  sanatçı: {artist}"), styles.accent));
    }
    frame.render_widget(Paragraph::new(Line::from(tabs)), row(body, 0));
    if body.height > 1 {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                format!(" {}", stats.title),
                styles.accent,
            ))),
            row(body, 1),
        );
    }
    let lines: Vec<Line> = stats
        .lines
        .iter()
        .skip(app.stats_scroll)
        .take(body.height.saturating_sub(2) as usize)
        .map(|line| Line::from(Span::styled(format!(" {line}"), styles.normal)))
        .collect();
    frame.render_widget(
        Paragraph::new(lines),
        Rect {
            y: body.y + 2,
            height: body.height.saturating_sub(2),
            ..body
        },
    );
}

// ---- mini oynatıcı ------------------------------------------------------

fn state_icon(app: &App) -> Span<'static> {
    let styles = &app.styles;
    match app.state() {
        State::Playing => Span::styled(app.glyphs.playing, styles.playing),
        State::Paused => Span::styled(app.glyphs.paused, styles.paused),
        State::Stopped => Span::styled(app.glyphs.stopped, styles.stopped),
    }
}

fn draw_player(frame: &mut Frame, app: &App, area: Rect) {
    if area.height == 0 || area.width < 8 {
        return;
    }
    let styles = &app.styles;
    let max = area.width.saturating_sub(2) as usize;
    let content = Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(2),
        ..area
    };

    let (title, artist) = match app.now_playing.as_ref() {
        Some(track) => (
            if app.now_meta.title.is_empty() {
                track.name.clone()
            } else {
                app.now_meta.title.clone()
            },
            app.now_meta.artist.clone(),
        ),
        None => (String::new(), String::new()),
    };
    let (ratio, elapsed, total) = app.progress();
    let mut status = Vec::new();
    if app.loop_enabled {
        status.push(Span::styled(
            format!("{}  ", app.glyphs.loop_on),
            styles.accent,
        ));
    }
    status.push(Span::styled(
        format!("{}%", (app.volume * 100.0).round() as u32),
        styles.dim,
    ));
    if area.width >= 96 && app.now_playing.is_some() {
        status.push(Span::styled(
            format!("  {}", app.mascot_line()),
            styles.mascot,
        ));
    }

    let mut left = vec![state_icon(app), Span::raw(" ")];
    if app.now_playing.is_some() {
        left.push(Span::styled(title, styles.now_playing));
        if !artist.is_empty() {
            left.push(Span::styled(format!(" — {artist}"), styles.dim));
        }
        if area.width >= 100 && !app.now_meta.album.is_empty() {
            left.push(Span::styled(
                format!(" {} {}", app.glyphs.dot, app.now_meta.album),
                styles.dim,
            ));
        }
    } else {
        left.push(Span::styled(
            format!("parça seç, {} ile çal", key_of(app, Action::Activate)),
            styles.dim,
        ));
    }
    let status_width: usize = status.iter().map(|span| width(&span.content)).sum();
    let time = format!(
        "{} / {}",
        format_duration(elapsed.as_secs()),
        format_duration(total.as_secs())
    );

    if area.height == 1 {
        // Tek satır: durum, başlık, zaman ve ses.
        let mut right = Vec::new();
        if app.now_playing.is_some() && max >= 40 {
            right.push(Span::styled(format!("{time}  "), styles.dim));
        }
        right.extend(status);
        let left = truncate_spans(left, max.saturating_sub(right_width(&right) + 1));
        frame.render_widget(Paragraph::new(spread(left, right, max)), content);
        return;
    }

    let left = truncate_spans(left, max.saturating_sub(status_width + 1));
    frame.render_widget(Paragraph::new(spread(left, status, max)), row(content, 0));
    if app.now_playing.is_none() {
        return;
    }
    let bar_width = max.saturating_sub(width(&time) + 2);
    let mut line = Vec::new();
    if bar_width >= 6 {
        line.extend(progress_spans(ratio, bar_width, &app.glyphs, styles));
        line.push(Span::raw("  "));
    }
    line.push(Span::styled(time, styles.dim));
    frame.render_widget(Paragraph::new(Line::from(line)), row(content, 1));
}

fn right_width(spans: &[Span]) -> usize {
    spans.iter().map(|span| width(&span.content)).sum()
}

/// Span dizisini toplam `max` sütuna sığdırır; taşan son parça `…` alır.
fn truncate_spans(spans: Vec<Span<'static>>, max: usize) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    let mut used = 0;
    for span in spans {
        let span_width = width(&span.content);
        if used + span_width <= max {
            used += span_width;
            out.push(span);
            continue;
        }
        let room = max.saturating_sub(used);
        if room > 0 {
            out.push(Span::styled(fit(&span.content, room), span.style));
        }
        break;
    }
    out
}

fn progress_spans(
    ratio: f32,
    width: usize,
    glyphs: &Glyphs,
    styles: &crate::theme::Styles,
) -> Vec<Span<'static>> {
    let ratio = ratio.clamp(0.0, 1.0);
    let filled = ((ratio * width as f32).round() as usize).min(width);
    let mut spans = Vec::new();
    if filled > 0 {
        spans.push(Span::styled(
            glyphs.bar_fill.repeat(filled),
            styles.bar_fill,
        ));
    }
    if filled < width {
        if filled > 0 {
            spans.push(Span::styled(glyphs.bar_knob, styles.bar_fill));
        }
        let rest = width - filled - usize::from(filled > 0);
        if rest > 0 {
            spans.push(Span::styled(glyphs.bar_rest.repeat(rest), styles.bar_track));
        }
    }
    spans
}

// ---- durum satırı -------------------------------------------------------

/// Bilinen hata mesajları için kısa çözüm önerisi (kurallar.md madde 10).
pub fn hint_for(message: &str) -> Option<&'static str> {
    let lower = message.to_lowercase();
    let rules: &[(&[&str], &str)] = &[
        (
            &["ses cihazı", "audio:", "could not play"],
            "ses sunucusu (PipeWire/PulseAudio) çalışıyor mu? `pactl info` ile bakın",
        ),
        (
            &["yt-dlp", "youtube"],
            "yt-dlp kurulu ve PATH'te mi? (ör. `pacman -S yt-dlp`)",
        ),
        (&["chafa"], "kapak görseli için chafa kurun"),
        (&["genlang"], "GenLang listeleri için genlang kurulu olmalı"),
        (
            &["ui.json"],
            "~/.config/pmusic/ui.json dosyasını düzeltin ya da silin",
        ),
        (
            &["lua"],
            "~/.config/pmusic altındaki Lua dosyalarını kontrol edin; ctrl+r yeniden yükler",
        ),
        (
            &["library watcher", "rescan"],
            "müzik klasörü erişilebilir mi? :reload library ile yeniden deneyin",
        ),
    ];
    rules
        .iter()
        .find(|(needles, _)| needles.iter().any(|needle| lower.contains(needle)))
        .map(|(_, hint)| *hint)
}

fn is_error(message: &str) -> bool {
    let lower = message.to_lowercase();
    [
        "error",
        "hata",
        "fail",
        "could not",
        "okunamadı",
        "kaydedilemedi",
        "bulunamadı",
        "açılamadı",
        "unavailable",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn draw_status(frame: &mut Frame, app: &App, area: Rect) {
    if area.height == 0 {
        return;
    }
    let styles = &app.styles;
    let max = area.width as usize;
    if app.command_active {
        let line = Line::from(vec![
            Span::styled(":", styles.accent),
            Span::styled(app.command_input.clone(), styles.normal),
            Span::styled(app.glyphs.cursor, styles.accent),
            Span::styled("  tab tamamla · ↑↓ geçmiş · esc iptal", styles.dim),
        ]);
        frame.render_widget(Paragraph::new(line).style(styles.status_bar), area);
        return;
    }
    if app.search_active {
        let line = Line::from(vec![
            Span::styled(" /", styles.accent),
            Span::styled(app.search_input.clone(), styles.normal),
            Span::styled(app.glyphs.cursor, styles.accent),
            Span::styled(
                format!("   {} sonuç · enter/esc kapat", app.current_tracks().len()),
                styles.dim,
            ),
        ]);
        frame.render_widget(Paragraph::new(line).style(styles.status_bar), area);
        return;
    }
    if let Some(message) = app.notification() {
        let hint = hint_for(message).filter(|_| is_error(message));
        let style = if hint.is_some() || is_error(message) {
            styles.error
        } else {
            styles.notify
        };
        let mut spans = vec![Span::styled(format!(" {message}"), style)];
        if let Some(hint) = hint {
            spans.push(Span::styled(
                format!("  {} ipucu: {hint}", app.glyphs.dot),
                styles.dim,
            ));
        }
        frame.render_widget(
            Paragraph::new(Line::from(truncate_spans(spans, max))).style(styles.status_bar),
            area,
        );
        return;
    }

    let mut spans = vec![Span::raw(" ")];
    let mut used = 1;
    for (index, (key, label)) in footer_hints(app).into_iter().enumerate() {
        let separator = if index > 0 {
            format!(" {} ", app.glyphs.dot)
        } else {
            String::new()
        };
        let chunk = width(&separator) + width(&key) + 1 + width(label);
        if used + chunk > max {
            break;
        }
        if index > 0 {
            spans.push(Span::styled(separator, styles.bar_track));
        }
        spans.push(Span::styled(key, styles.key));
        spans.push(Span::styled(format!(" {label}"), styles.dim));
        used += chunk;
    }
    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(styles.status_bar),
        area,
    );
}

fn footer_hints(app: &App) -> Vec<(String, &'static str)> {
    let key = |action| key_of(app, action);
    let fixed = |text: &str| text.to_string();
    if app.show_help {
        return vec![(fixed("yaz"), "süz"), (fixed("esc"), "kapat")];
    }
    if app.online_search_active {
        return vec![(fixed("enter"), "ara/seç"), (fixed("esc"), "kapat")];
    }
    if app.show_cover || app.show_store || app.show_blackjack {
        return vec![(fixed("esc"), "kapat")];
    }
    match app.current_view() {
        View::Queue => vec![
            (fixed("j/k"), "seç"),
            (fixed("J/K"), "taşı"),
            (fixed("enter"), "çal"),
            (fixed("x"), "çıkar"),
            (fixed("c"), "temizle"),
            (key(Action::TogglePause), "duraklat"),
            (fixed("esc"), "kütüphane"),
        ],
        View::Stats => vec![
            (fixed("h/l"), "dönem"),
            (fixed("j/k"), "kaydır"),
            (fixed("esc"), "kütüphane"),
        ],
        View::Library => match app.focused {
            Panel::Folders => vec![
                (key(Action::Activate), "aç"),
                (key(Action::Right), "parçalar"),
                (key(Action::Enqueue), "kuyruğa"),
                (key(Action::Search), "ara"),
                (key(Action::OpenCommand), "komut"),
                (key(Action::Help), "yardım"),
            ],
            Panel::Tracks => vec![
                (key(Action::Activate), "çal"),
                (key(Action::TogglePause), "duraklat"),
                (
                    format!("{}/{}", key(Action::Next), key(Action::Prev)),
                    "sonraki/önceki",
                ),
                (key(Action::Enqueue), "kuyruğa"),
                (key(Action::Search), "ara"),
                (key(Action::OpenCommand), "komut"),
                (key(Action::Help), "yardım"),
            ],
        },
    }
}

/// Komut paleti: yazılan girdiye uyan komutlar, özetleriyle, durum
/// satırının hemen üstünde.
fn draw_command_palette(frame: &mut Frame, app: &App, footer: Rect) {
    let input = app.command_input.trim_start();
    let name = input.split_whitespace().next().unwrap_or_default();
    let typing_args = input.contains(' ');
    let mut matches: Vec<(i32, &crate::command::Command)> = crate::command::registry()
        .iter()
        .filter_map(|command| {
            if typing_args {
                return command.matches(name).then_some((0, command));
            }
            let best = std::iter::once(command.name)
                .chain(command.aliases.iter().copied())
                .filter_map(|candidate| {
                    if candidate.starts_with(name) {
                        Some(100 - candidate.len() as i32)
                    } else {
                        fuzzy_score(name, candidate)
                    }
                })
                .max()?;
            Some((best, command))
        })
        .collect();
    matches.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    let rows = matches.len().min(8).min(footer.y as usize) as u16;
    if rows == 0 {
        return;
    }
    let width_limit = frame.area().width.min(72);
    let area = Rect {
        x: footer.x,
        y: footer.y - rows,
        width: width_limit,
        height: rows,
    };
    frame.render_widget(Clear, area);
    let styles = &app.styles;
    let lines: Vec<Line> = matches
        .iter()
        .take(rows as usize)
        .enumerate()
        .map(|(index, (_, command))| {
            let selected = index == 0;
            let base = if selected {
                styles.selected
            } else {
                styles.panel
            };
            let detail = if typing_args {
                command.usage
            } else {
                command.summary
            };
            Line::from(vec![
                Span::styled(format!(" :{:<10}", command.name), base.patch(styles.key)),
                Span::styled(
                    fit_pad(
                        &format!(" {detail}"),
                        width_limit.saturating_sub(12) as usize,
                    ),
                    if selected {
                        styles.selected
                    } else {
                        styles.dim
                    },
                ),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(lines).style(styles.status_bar), area);
}

// ---- üst katmanlar ------------------------------------------------------

/// Ortalanmış dikdörtgen (üst katmanlar için).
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

/// Yardım satırları: (tuşlar, açıklama, ui.json eylem adı); süzgece uyanlar.
pub fn help_rows(app: &App) -> Vec<(String, &'static str, &'static str)> {
    let filter = app.help_filter.trim();
    let mut rows = app.keymap.help_rows();
    // Kuyruk sekmesine özgü sabit tuşlar.
    rows.extend([
        ("J / K".to_string(), "kuyrukta taşı", ""),
        ("x".to_string(), "kuyruktan çıkar", ""),
        ("c".to_string(), "kuyruğu temizle (kuyruk sekmesi)", ""),
        ("h / l".to_string(), "istatistik dönemi", ""),
    ]);
    if filter.is_empty() {
        return rows;
    }
    let mut scored: Vec<(i32, (String, &'static str, &'static str))> = rows
        .into_iter()
        .filter_map(|row| {
            let text = format!("{} {} {}", row.0, row.1, row.2);
            fuzzy_score(filter, &text).map(|score| (score, row))
        })
        .collect();
    scored.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    scored.into_iter().map(|(_, row)| row).collect()
}

fn draw_help(frame: &mut Frame, app: &App) {
    let styles = &app.styles;
    let area = centered(frame.area(), 70, 84);
    let rows = help_rows(app);
    let mut lines = vec![
        Line::from(vec![
            Span::styled(" ara: ", styles.dim),
            Span::styled(app.help_filter.clone(), styles.normal),
            Span::styled(app.glyphs.cursor, styles.accent),
        ]),
        Line::from(""),
    ];
    if rows.is_empty() {
        lines.push(Line::from(Span::styled(" eşleşme yok", styles.dim)));
    }
    let visible = area.height.saturating_sub(7) as usize;
    let scroll = app
        .help_scroll
        .min(rows.len().saturating_sub(visible.max(1)));
    let more = rows.len() > scroll + visible;
    for (keys, description, name) in rows.into_iter().skip(scroll).take(visible) {
        let mut spans = vec![
            Span::styled(format!(" {}", fit_pad(&keys, 16)), styles.key),
            Span::styled(description.to_string(), styles.normal),
        ];
        if !name.is_empty() {
            spans.push(Span::styled(format!("  {name}"), styles.dim));
        }
        lines.push(Line::from(spans));
    }
    lines.push(Line::from(Span::styled(
        if more {
            format!(" {} daha fazlası için ↓", app.glyphs.ellipsis)
        } else {
            String::new()
        },
        styles.dim,
    )));
    lines.push(Line::from(Span::styled(
        " komutlar için :help · tuşlar ~/.config/pmusic/ui.json \"keys\" ile değişir",
        styles.dim,
    )));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            overlay_block(app)
                .title(Span::styled(" YARDIM ", styles.title))
                .title_bottom(Span::styled(
                    " yaz: süz · ↑↓: kaydır · esc: kapat ",
                    styles.dim,
                )),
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
    let mut lines: Vec<Line> = vec![Line::from(vec![
        Span::styled(" ara: ", styles.dim),
        Span::styled(app.online_query.clone(), styles.normal),
        Span::styled(
            if app.online_results.is_empty() {
                app.glyphs.cursor
            } else {
                ""
            },
            styles.accent,
        ),
    ])];
    lines.push(Line::from(""));
    if app.online_results.is_empty() {
        lines.push(Line::from(Span::styled(
            if app.online_state.is_empty() {
                " sorgu yazıp enter'a bas".to_string()
            } else {
                format!(" {}", app.online_state)
            },
            styles.dim,
        )));
    } else {
        for (index, result) in app.online_results.iter().enumerate() {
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
            lines.push(Line::from(Span::styled(
                fit_pad(
                    &format!(
                        " {:>2}. {} {dot} {} {dot} {}",
                        index + 1,
                        result.title,
                        result.uploader,
                        duration,
                        dot = app.glyphs.dot
                    ),
                    inner,
                ),
                style,
            )));
        }
        if !app.online_state.is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                format!(" {}", app.online_state),
                styles.dim,
            )));
        }
    }
    let title = if let Some(result) = &app.online_selected {
        format!(" SEÇİLDİ · {} ", result.title)
    } else {
        " ÇEVRİMİÇİ ARAMA · yt-dlp ".to_string()
    };
    let footer = if app.online_selected.is_some() {
        " enter/d: indir · esc: sonuçlara dön "
    } else if app.online_results.is_empty() {
        " enter: ara · esc: kapat "
    } else {
        " j/k: seç · enter: seç · esc: kapat "
    };
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            overlay_block(app)
                .title(Span::styled(title, styles.title))
                .title_bottom(Span::styled(footer, styles.dim)),
        ),
        area,
    );
}

fn draw_cover(frame: &mut Frame, app: &App) {
    let styles = app.styles.clone();
    let area = centered(frame.area(), 72, 76);
    let lines: Vec<Line> = app
        .cover_lines
        .iter()
        .map(|line| Line::from(Span::styled(line.clone(), styles.normal)))
        .collect();
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            overlay_block(app)
                .title(Span::styled(
                    format!(
                        " KAPAK · {} ",
                        app.cover_source.as_deref().unwrap_or("bilinmiyor")
                    ),
                    styles.title,
                ))
                .title_bottom(Span::styled(" esc / c / q: kapat ", styles.dim)),
        ),
        area,
    );
}

#[cfg(feature = "games")]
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
                    "[###]".to_string()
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
        crate::blackjack::Phase::Menu => "n: dağıt · +/-: bahis · b: çık",
        crate::blackjack::Phase::Playing => "h: kart · s: dur · d: ikiye katla · b: çık",
        crate::blackjack::Phase::Result => "n: yeni el · +/-: bahis · b: çık",
        crate::blackjack::Phase::Dealer => "b: çık",
    };
    let lines = vec![
        Line::from(Span::styled(
            format!("Bakiye: ${}   Bahis: ${}", game.balance, game.bet),
            styles.normal,
        )),
        Line::from(""),
        Line::from(Span::styled(
            format!("KRUPİYE  {dealer_score}"),
            styles.accent,
        )),
        Line::from(Span::styled(hand(&game.dealer_hand), styles.normal)),
        Line::from(""),
        Line::from(Span::styled(format!("SEN  {player_score}"), styles.accent)),
        Line::from(Span::styled(hand(&game.player_hand), styles.normal)),
        Line::from(""),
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
    let lines: Vec<Line> = app
        .store_items()
        .iter()
        .enumerate()
        .map(|(index, (name, description))| {
            let marker = if app.store_busy() == Some(*name) {
                if app.glyphs.rounded { "…" } else { "~" }
            } else if app.store_is_enabled(name) {
                if app.glyphs.rounded { "✓" } else { "*" }
            } else if !app.store_is_installed(name) {
                if app.glyphs.rounded { "↓" } else { "v" }
            } else {
                app.glyphs.dot
            };
            let style = if index == app.store_cursor {
                styles.selected
            } else {
                styles.normal
            };
            Line::from(Span::styled(
                fit_pad(&format!(" {marker} {name:<18} {description}"), inner),
                style,
            ))
        })
        .collect();
    let category = ["EKLENTİLER", "TEMALAR", "KATALOGLAR"][app.store_category.min(2)];
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            overlay_block(app)
                .title(Span::styled(format!(" MAĞAZA · {category} "), styles.title))
                .title_bottom(Span::styled(
                    match app.store_busy() {
                        Some(name) => format!(" {name} indiriliyor… · esc: iptal "),
                        None => " h/l: kategori · j/k: seç · enter: kur/aç · esc: kapat · ↓ indirilecek "
                            .to_string(),
                    },
                    styles.dim,
                )),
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
        let mut app = App::new_offline(dir.path()).unwrap();
        app.glyphs = Glyphs::UNICODE;
        (dir, app)
    }

    fn render(app: &mut App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        buffer_text(&terminal)
    }

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        let buffer = terminal.backend().buffer();
        let mut text = String::new();
        for y in 0..buffer.area.height {
            let mut line = String::new();
            for x in 0..buffer.area.width {
                if let Some(cell) = buffer.cell((x, y)) {
                    line.push_str(cell.symbol());
                }
            }
            text.push_str(line.trim_end());
            text.push('\n');
        }
        text
    }

    /// Görsel regresyon: `src/snapshots/<ad>.txt` ile karşılaştırır.
    /// `PMUSIC_UPDATE_SNAPSHOTS=1` ya da dosya yoksa yazar.
    fn assert_snapshot(name: &str, text: &str) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/snapshots")
            .join(format!("{name}.txt"));
        let update = std::env::var_os("PMUSIC_UPDATE_SNAPSHOTS").is_some();
        if update || !path.exists() {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            return;
        }
        let expected = fs::read_to_string(&path).unwrap();
        assert_eq!(
            text, expected,
            "{name} değişti; bilinçliyse PMUSIC_UPDATE_SNAPSHOTS=1 ile güncelleyin"
        );
    }

    #[test]
    fn snapshots_at_standard_sizes() {
        for (width, height) in [(80, 24), (100, 30), (120, 34), (160, 40)] {
            let (_dir, mut app) = test_app();
            app.focus_tracks();
            let text = render(&mut app, width, height);
            assert_snapshot(&format!("library-{width}x{height}"), &text);
        }
        let (_dir, mut app) = test_app();
        app.glyphs = Glyphs::ASCII;
        let text = render(&mut app, 80, 24);
        for glyph in ["─", "│", "▶", "━", "●", "♪", "·", "›", "╭", "♫", "▏"] {
            assert!(
                !text.contains(glyph),
                "ASCII kipinde {glyph} olmamalı:\n{text}"
            );
        }
        assert_snapshot("library-80x24-ascii", &text);

        let (_dir, mut app) = test_app();
        app.set_view(View::Queue);
        assert_snapshot("queue-80x24", &render(&mut app, 80, 24));

        // Çalan parça: oynatıcı satırı ve liste işareti.
        let (_dir, mut app) = test_app();
        app.focus_tracks();
        app.play_selected();
        assert_snapshot("playing-100x30", &render(&mut app, 100, 30));
    }

    /// README önizlemesi: gerçek çizimi renkleriyle SVG'ye döker.
    /// `cargo test -p pmusic-tui readme_preview -- --ignored`
    #[test]
    #[ignore = "assets/pmusic-tui-preview.svg dosyasını yeniden yazar"]
    fn readme_preview() {
        use std::time::Duration;
        let dir = tempfile::tempdir().unwrap();
        // (klasör, sanatçı, albüm, [(başlık, saniye)])
        type Album<'a> = (&'a str, &'a str, &'a str, &'a [(&'a str, u64)]);
        let library: &[Album] = &[
            (
                "Caz",
                "Deniz Aksu Kuarteti",
                "Gece Yarısı Seansları",
                &[
                    ("Liman Işıkları", 412),
                    ("Mavi Saat", 365),
                    ("Kaldırım Taşları", 298),
                    ("Son Vapur", 521),
                    ("Sis", 337),
                    ("Eve Dönüş", 446),
                ],
            ),
            (
                "Anadolu Rock",
                "Bozkır Ekspres",
                "Toz ve Rüzgâr",
                &[("Yayla Yolu", 254), ("Kervan", 301), ("Demir Kapı", 276)],
            ),
            (
                "Ambient",
                "Ova",
                "Uzun Pozlama",
                &[("Kuzey Penceresi", 603), ("Kar Altı", 488)],
            ),
            ("Klasik", "Oda Orkestrası", "Sonbahar", &[("Andante", 344)]),
        ];
        for (folder, _, _, tracks) in library {
            for (index, (title, _)) in tracks.iter().enumerate() {
                let path = dir
                    .path()
                    .join(folder)
                    .join(format!("{:02} {title}.flac", index + 1));
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, b"").unwrap();
            }
        }
        let mut app = App::new_offline(dir.path()).unwrap();
        app.glyphs = Glyphs::UNICODE;
        for (folder, artist, album, tracks) in library {
            for (index, (title, seconds)) in tracks.iter().enumerate() {
                let path = dir
                    .path()
                    .join(folder)
                    .join(format!("{:02} {title}.flac", index + 1));
                app.probe.insert_for_test(
                    &path,
                    TrackInfo {
                        meta: pmusic_core::Meta {
                            title: (*title).into(),
                            artist: (*artist).into(),
                            album: (*album).into(),
                        },
                        duration: Some(Duration::from_secs(*seconds)),
                        sample_rate: Some(44_100),
                        ..Default::default()
                    },
                );
            }
        }
        // "Caz" klasörü (alfabetik sırada üçüncü), ikinci parça çalıyor.
        app.move_down();
        app.move_down();
        app.focus_tracks();
        app.move_down();
        let playing = app.current_tracks()[1].path.clone();
        write_silent_wav(&playing, 365);
        // Dosya sessiz; ses düzeyi yalnız görünüm için.
        app.set_player_for_test(pmusic_audio::Player::new().unwrap());
        app.set_volume(0.7);
        app.play_selected();
        app.seek_to(Duration::from_secs(137));
        app.now_meta = pmusic_core::Meta {
            title: "Mavi Saat".into(),
            artist: "Deniz Aksu Kuarteti".into(),
            album: "Gece Yarısı Seansları".into(),
        };
        app.move_down();
        app.enqueue_selected();
        app.move_down();
        app.enqueue_selected();
        app.move_up();
        app.move_up();
        app.move_up();
        std::thread::sleep(Duration::from_millis(300));
        app.tick();
        app.clear_notification();

        let (width, height) = (140u16, 30u16);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, &mut app)).unwrap();
        let svg = buffer_svg(terminal.backend().buffer());
        app.shutdown();
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/pmusic-tui-preview.svg");
        fs::write(out, svg).unwrap();
    }

    /// 8 kHz tek kanallı sessiz WAV (önizlemede gerçek ilerleme için).
    fn write_silent_wav(path: &std::path::Path, seconds: u32) {
        let rate = 8_000u32;
        let data = rate * 2 * seconds;
        let mut bytes = Vec::with_capacity(44 + data as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        bytes.resize(44 + data as usize, 0);
        fs::write(path, bytes).unwrap();
    }

    /// Tampon hücrelerini aynı stilli parçalar hâlinde SVG metnine çevirir.
    fn buffer_svg(buffer: &ratatui::buffer::Buffer) -> String {
        use ratatui::style::{Color, Modifier};
        const CELL_W: f32 = 8.4;
        const CELL_H: f32 = 18.0;
        const BG: &str = "#1e1e2e";
        const FG: &str = "#cdd6f4";
        fn hex(color: Color, fallback: &str) -> String {
            match color {
                Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
                Color::Black => "#181825".into(),
                Color::Red | Color::LightRed => "#f38ba8".into(),
                Color::Green | Color::LightGreen => "#a6e3a1".into(),
                Color::Yellow | Color::LightYellow => "#f9e2af".into(),
                Color::Blue | Color::LightBlue => "#89b4fa".into(),
                Color::Magenta | Color::LightMagenta => "#cba6f7".into(),
                Color::Cyan | Color::LightCyan => "#89dceb".into(),
                Color::Gray => "#a6adc8".into(),
                Color::DarkGray => "#6c7086".into(),
                Color::White => "#f5f5f5".into(),
                _ => fallback.into(),
            }
        }
        fn escape(text: &str) -> String {
            text.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        }
        let (cols, rows) = (buffer.area.width, buffer.area.height);
        let (w, h) = (
            f32::from(cols) * CELL_W + 24.0,
            f32::from(rows) * CELL_H + 24.0,
        );
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {w:.0} {h:.0}\" role=\"img\" aria-label=\"pmusic terminal arayüzü\">\n\
             <rect width=\"100%\" height=\"100%\" rx=\"10\" fill=\"{BG}\"/>\n\
             <g transform=\"translate(12 12)\" font-family=\"'JetBrains Mono','DejaVu Sans Mono',Menlo,monospace\" font-size=\"14\" xml:space=\"preserve\">\n"
        );
        let mut texts = String::new();
        for y in 0..rows {
            let mut x = 0;
            while x < cols {
                let cell = &buffer[(x, y)];
                let (fg, bg, bold) = (
                    hex(cell.fg, FG),
                    hex(cell.bg, BG),
                    cell.modifier.contains(Modifier::BOLD),
                );
                let start = x;
                let mut run = String::new();
                while x < cols {
                    let next = &buffer[(x, y)];
                    if hex(next.fg, FG) != fg
                        || hex(next.bg, BG) != bg
                        || next.modifier.contains(Modifier::BOLD) != bold
                    {
                        break;
                    }
                    run.push_str(next.symbol());
                    x += 1;
                }
                let px = f32::from(start) * CELL_W;
                let py = f32::from(y) * CELL_H;
                if bg != BG {
                    out.push_str(&format!(
                        "<rect x=\"{px:.1}\" y=\"{py:.1}\" width=\"{:.1}\" height=\"{CELL_H}\" fill=\"{bg}\"/>\n",
                        f32::from(x - start) * CELL_W
                    ));
                }
                if !run.trim().is_empty() {
                    texts.push_str(&format!(
                        "<text x=\"{px:.1}\" y=\"{:.1}\" fill=\"{fg}\"{} textLength=\"{:.1}\" lengthAdjust=\"spacingAndGlyphs\">{}</text>\n",
                        py + CELL_H * 0.75,
                        if bold { " font-weight=\"bold\"" } else { "" },
                        f32::from(x - start) * CELL_W,
                        escape(&run)
                    ));
                }
            }
        }
        out.push_str(&texts);
        out.push_str("</g>\n</svg>\n");
        out
    }

    #[test]
    fn draws_tabs_lists_player_and_hints() {
        let (_dir, mut app) = test_app();
        let text = render(&mut app, 100, 30);
        assert!(text.contains("pmusic"), "{text}");
        assert!(text.contains("1 Kütüphane") && text.contains("2 Kuyruk"));
        assert!(text.contains("Klasörler"));
        assert!(text.contains("So What"));
        assert!(text.contains("Jazz"));
        assert!(text.contains("yardım"), "kısayol ipuçları");
        assert!(!text.contains('╭'), "ana görünümde kutu yok");
    }

    #[test]
    fn wide_layout_adds_album_panel_and_columns() {
        let (_dir, mut app) = test_app();
        assert!(layout(Rect::new(0, 0, 140, 34)).album.is_some());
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
        let text = render(&mut app, 140, 34);
        assert!(text.contains("Albüm"));
        assert!(text.contains("Miles Davis"));
        assert!(text.contains("9:05"));

        app.set_album_panel(false);
        let text = render(&mut app, 140, 34);
        assert!(!text.contains("Albüm"), "kapatılan panel çizilmez");
        assert_eq!(app.art_target, None, "kapalı panel kapak işi istemez");
    }

    #[test]
    fn narrow_and_tiny_layouts_do_not_panic() {
        let (_dir, mut app) = test_app();
        for view in View::ALL {
            app.set_view(view);
            for (width, height) in [
                (90, 24),
                (60, 16),
                (40, 10),
                (20, 6),
                (12, 4),
                (5, 2),
                (1, 1),
            ] {
                render(&mut app, width, height);
            }
        }
    }

    #[test]
    fn virtual_list_renders_only_visible_window() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Büyük");
        fs::create_dir_all(&folder).unwrap();
        for index in 0..500 {
            fs::write(folder.join(format!("{index:03} parça.mp3")), b"").unwrap();
        }
        let mut app = App::new_offline(dir.path()).unwrap();
        app.focus_tracks();
        for _ in 0..250 {
            app.move_down();
        }
        let text = render(&mut app, 100, 30);
        assert!(text.contains("250 parça"), "seçim görünür olmalı:\n{text}");
        assert!(!text.contains("000 parça"), "pencere dışı satır çizilmez");
        let offset = app.track_state.offset();
        assert!(offset > 200 && offset <= 250, "ofset {offset}");
    }

    #[test]
    fn scroll_offset_keeps_selection_visible_without_jumping() {
        assert_eq!(scroll_offset(10, 3, 20, 0), 0);
        assert_eq!(scroll_offset(100, 50, 10, 0), 41);
        assert_eq!(
            scroll_offset(100, 45, 10, 41),
            41,
            "görünürse ofset korunur"
        );
        assert_eq!(scroll_offset(100, 10, 10, 41), 10);
        assert_eq!(scroll_offset(100, 99, 10, 95), 90);
        assert_eq!(scroll_offset(5, 0, 0, 3), 0);
    }

    #[test]
    fn help_is_searchable_and_shows_remapped_keys() {
        let (_dir, mut app) = test_app();
        app.open_help();
        let text = render(&mut app, 100, 34);
        assert!(text.contains("YARDIM"));
        assert!(text.contains("yukarı"), "ilk satırlar görünür");
        assert!(
            text.contains("daha fazlası"),
            "sığmayan satırlar için kaydırma ipucu"
        );
        app.help_scroll = 100;
        let text = render(&mut app, 100, 34);
        assert!(
            text.contains("blackjack"),
            "kaydırınca son satırlar görünür:\n{text}"
        );
        app.help_scroll = 0;
        app.help_filter = "kuyruk".into();
        let rows = help_rows(&app);
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|(keys, description, name)| {
            format!("{keys} {description} {name}")
                .to_lowercase()
                .contains('k')
        }));
        assert!(rows[0].1.contains("kuyruk"), "{rows:?}");
    }

    #[test]
    fn command_palette_lists_matches_with_summaries() {
        let (_dir, mut app) = test_app();
        app.open_command();
        for ch in "the".chars() {
            app.command_push(ch);
        }
        let text = render(&mut app, 100, 30);
        assert!(text.contains(":theme"), "{text}");
        assert!(text.contains("Switch theme"));
    }

    #[test]
    fn queue_and_stats_views_render() {
        let (_dir, mut app) = test_app();
        app.focus_tracks();
        app.enqueue_selected();
        app.set_view(View::Queue);
        let text = render(&mut app, 100, 30);
        assert!(
            text.contains("Kuyruk") && text.contains("So What"),
            "{text}"
        );
        app.set_view(View::Stats);
        // Çevrimdışı uygulamada istatistik deposu yok; görünüm bildirimle kalır.
        render(&mut app, 100, 30);
    }

    #[test]
    fn search_status_shows_result_count() {
        let (_dir, mut app) = test_app();
        app.open_search();
        app.set_search_input("fade");
        let text = render(&mut app, 100, 30);
        assert!(text.contains("/fade"));
        assert!(text.contains("1 sonuç"));
    }

    #[test]
    fn errors_get_hints() {
        assert!(
            hint_for("audio: ses cihazı açılamadı: x")
                .unwrap()
                .contains("PipeWire")
        );
        assert!(hint_for("yt-dlp: not found").is_some());
        assert!(hint_for("queue cleared").is_none());
        let (_dir, mut app) = test_app();
        app.notify("ui.json okunamadı (bozuk)");
        let text = render(&mut app, 160, 30);
        assert!(text.contains("ipucu"), "{text}");
    }

    #[test]
    fn footer_hints_follow_focus_and_keymap() {
        let (_dir, mut app) = test_app();
        app.focus_tracks();
        assert!(
            footer_hints(&app)
                .iter()
                .any(|(_, label)| *label == "duraklat")
        );
        app.focus_folders();
        assert!(footer_hints(&app).iter().any(|(_, label)| *label == "aç"));
        let mut overrides = std::collections::BTreeMap::new();
        overrides.insert("search".to_string(), "ctrl+f".to_string());
        app.keymap = crate::keys::KeyMap::new(&overrides).0;
        assert!(
            footer_hints(&app)
                .iter()
                .any(|(key, label)| key == "ctrl+f" && *label == "ara")
        );
    }

    #[test]
    fn selection_pads_to_full_width() {
        let styles = crate::theme::Styles::from_theme(&Theme::default());
        let track = Track {
            name: "So What".into(),
            path: "/tmp/so what.mp3".into(),
            ext: ".mp3".into(),
        };
        let columns = track_columns(60);
        let line = track_row(
            &styles,
            &Glyphs::UNICODE,
            0,
            &track,
            None,
            true,
            false,
            columns,
        );
        let total: usize = line.spans.iter().map(|span| width(&span.content)).sum();
        assert_eq!(total, 61, "baştaki boşluk + 60 sütun");
        assert!(
            line.spans
                .iter()
                .all(|span| span.style.bg == styles.selected.bg),
            "seçili satırın tamamı aynı arka planı taşımalı"
        );
    }

    #[test]
    fn layout_switches_to_wide_mode_at_threshold() {
        assert!(layout(Rect::new(0, 0, 109, 30)).album.is_none());
        let wide = layout(Rect::new(0, 0, 110, 30));
        assert!(wide.album.is_some());
        assert!(wide.tracks.width >= 10);
        assert!(layout(Rect::new(0, 0, 140, 14)).album.is_none());
        assert!(layout_with(Rect::new(0, 0, 140, 34), false).album.is_none());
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
