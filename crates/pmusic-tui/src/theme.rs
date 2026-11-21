//! Tema renkleri ve ratatui stilleri.
//!
//! Go sürümündeki `internal/lua/api.go` (`Theme`, `DefaultTheme`) ve
//! `internal/ui/styles.go` (`applyTheme`) karşılığı. Lua köprüsü bağlandığında
//! tema buradan beslenecek.

use ratatui::style::{Color, Modifier, Style};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub accent: String,
    pub dim: String,
    pub selected_bg: String,
    pub now_playing: String,
    pub border: String,
    pub border_active: String,
    pub title: String,
    pub status_bg: String,
    pub panel_bg: String,
    pub key: String,
}

impl Default for Theme {
    /// Catppuccin Macchiato esintili varsayılan palet (Go ile aynı).
    fn default() -> Self {
        Self {
            accent: "#8AADF4".into(),
            dim: "#5B6078".into(),
            selected_bg: "#363A4F".into(),
            now_playing: "#A6DA95".into(),
            border: "#494D64".into(),
            border_active: "#8AADF4".into(),
            title: "#F5A97F".into(),
            status_bg: "#1E2030".into(),
            panel_bg: "#24273A".into(),
            key: "#C6A0F6".into(),
        }
    }
}

impl From<pmusic_lua::Theme> for Theme {
    fn from(theme: pmusic_lua::Theme) -> Self {
        Self {
            accent: theme.accent,
            dim: theme.dim,
            selected_bg: theme.selected_bg,
            now_playing: theme.now_playing,
            border: theme.border,
            border_active: theme.border_active,
            title: theme.title,
            status_bg: theme.status_bg,
            panel_bg: theme.panel_bg,
            key: theme.key,
        }
    }
}

/// `#RRGGBB` dizgesini ratatui rengine çevirir; bozuksa `Color::Reset`.
pub fn parse_hex(value: &str) -> Color {
    let hex = value.trim_start_matches('#');
    if hex.len() != 6 {
        return Color::Reset;
    }
    let Ok(rgb) = u32::from_str_radix(hex, 16) else {
        return Color::Reset;
    };
    Color::Rgb(
        ((rgb >> 16) & 0xFF) as u8,
        ((rgb >> 8) & 0xFF) as u8,
        (rgb & 0xFF) as u8,
    )
}

#[derive(Clone, Debug)]
pub struct Styles {
    pub header: Style,
    pub brand: Style,
    pub logo: Style,
    pub header_meta: Style,
    pub panel: Style,
    pub panel_border: Style,
    pub panel_active: Style,
    pub title: Style,
    pub selected: Style,
    pub normal: Style,
    pub dim: Style,
    pub now_playing: Style,
    pub playing: Style,
    pub paused: Style,
    pub stopped: Style,
    pub key: Style,
    pub status_bar: Style,
    pub notify: Style,
    pub mascot: Style,
    pub error: Style,
    pub accent: Style,
    pub bar_fill: Style,
    pub bar_track: Style,
}

impl Styles {
    pub fn from_theme(theme: &Theme) -> Self {
        let fg = Color::Rgb(0xCA, 0xD3, 0xF5); // Macchiato Text
        let fg2 = Color::Rgb(0xF4, 0xDB, 0xD6); // Macchiato Rosewater
        let amber = Color::Rgb(0xEE, 0xD4, 0x9F); // Macchiato Yellow
        let bg = parse_hex(&theme.panel_bg);
        let accent = parse_hex(&theme.accent);
        let dim = parse_hex(&theme.dim);
        let selected = parse_hex(&theme.selected_bg);
        let np = parse_hex(&theme.now_playing);
        let status = parse_hex(&theme.status_bg);

        Self {
            header: Style::default().bg(status).fg(fg),
            brand: Style::default()
                .bg(accent)
                .fg(Color::Rgb(0x18, 0x18, 0x25))
                .add_modifier(Modifier::BOLD),
            logo: Style::default()
                .bg(accent)
                .fg(Color::Rgb(0x18, 0x18, 0x25))
                .add_modifier(Modifier::BOLD),
            header_meta: Style::default().fg(dim),
            panel: Style::default().bg(bg).fg(fg),
            panel_border: Style::default().bg(bg).fg(parse_hex(&theme.border)),
            panel_active: Style::default().bg(bg).fg(accent),
            title: Style::default()
                .fg(parse_hex(&theme.title))
                .add_modifier(Modifier::BOLD),
            selected: Style::default()
                .bg(selected)
                .fg(fg2)
                .add_modifier(Modifier::BOLD),
            normal: Style::default().fg(fg),
            dim: Style::default().fg(dim),
            now_playing: Style::default().fg(np).add_modifier(Modifier::BOLD),
            playing: Style::default().fg(np),
            paused: Style::default().fg(amber),
            stopped: Style::default().fg(dim),
            key: Style::default()
                .fg(parse_hex(&theme.key))
                .add_modifier(Modifier::BOLD),
            status_bar: Style::default().bg(status).fg(fg),
            notify: Style::default().fg(amber).add_modifier(Modifier::BOLD),
            mascot: Style::default().fg(accent).add_modifier(Modifier::BOLD),
            error: Style::default()
                .fg(Color::Rgb(0xED, 0x87, 0x96))
                .add_modifier(Modifier::BOLD),
            accent: Style::default().fg(accent),
            bar_fill: Style::default().fg(accent),
            bar_track: Style::default().fg(dim),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_theme_matches_go_palette() {
        let theme = Theme::default();
        assert_eq!(theme.accent, "#8AADF4");
        assert_eq!(theme.now_playing, "#A6DA95");
        assert_eq!(theme.panel_bg, "#24273A");
    }

    #[test]
    fn parses_hex_colors() {
        assert_eq!(parse_hex("#8AADF4"), Color::Rgb(0x8A, 0xAD, 0xF4));
        assert_eq!(parse_hex("8AADF4"), Color::Rgb(0x8A, 0xAD, 0xF4));
        assert_eq!(parse_hex("#FFF"), Color::Reset);
        assert_eq!(parse_hex("bozuk"), Color::Reset);
    }

    #[test]
    fn styles_build_from_theme() {
        let styles = Styles::from_theme(&Theme::default());
        assert_eq!(styles.accent.fg, Some(Color::Rgb(0x8A, 0xAD, 0xF4)));
        assert_eq!(styles.panel.bg, Some(Color::Rgb(0x24, 0x27, 0x3A)));
    }
}
