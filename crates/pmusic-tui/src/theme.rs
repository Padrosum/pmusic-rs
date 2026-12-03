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

/// Hazır tema adları (`:theme`, `ui.json`). `lua` boş değere, yani Lua
/// temasına karşılık gelir.
pub const PRESETS: &[(&str, &str)] = &[
    ("lua", "Lua teması (theme.lua; yoksa koyu)"),
    ("koyu", "koyu, 24-bit renk"),
    ("acik", "açık, 24-bit renk"),
    ("kontrast", "yüksek kontrast"),
    (
        "16renk",
        "terminalin 16 rengi; eski terminal ve konsollar için",
    ),
    (
        "renksiz",
        "renk yok; yalnız kalın/ters/soluk (NO_COLOR ile aynı)",
    ),
];

impl Theme {
    /// 24-bit hazır temalar; `16renk` ve `renksiz` `Styles` düzeyindedir.
    pub fn preset(name: &str) -> Option<Theme> {
        let theme = |values: [&str; 10]| Theme {
            accent: values[0].into(),
            dim: values[1].into(),
            selected_bg: values[2].into(),
            now_playing: values[3].into(),
            border: values[4].into(),
            border_active: values[5].into(),
            title: values[6].into(),
            status_bg: values[7].into(),
            panel_bg: values[8].into(),
            key: values[9].into(),
        };
        match name {
            "koyu" => Some(Theme::default()),
            // Catppuccin Latte esintili.
            "acik" => Some(theme([
                "#1E66F5", "#8C8FA1", "#CCD0DA", "#40A02B", "#BCC0CC", "#1E66F5", "#FE640B",
                "#E6E9EF", "#EFF1F5", "#8839EF",
            ])),
            "kontrast" => Some(theme([
                "#00FFFF", "#D0D0D0", "#FFFF00", "#00FF00", "#FFFFFF", "#00FFFF", "#FFFF00",
                "#000000", "#000000", "#FF00FF",
            ])),
            _ => None,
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
    /// Hazır ad ya da Lua temasından stiller; `NO_COLOR` her şeyi ezer.
    pub fn resolve(preset: &str, lua_theme: &Theme, no_color: bool) -> Self {
        if no_color || preset == "renksiz" {
            return Self::monochrome();
        }
        if preset == "16renk" {
            return Self::ansi16();
        }
        match Theme::preset(preset) {
            Some(theme) => Self::from_theme(&theme),
            None => Self::from_theme(lua_theme),
        }
    }

    pub fn from_theme(theme: &Theme) -> Self {
        let bg = parse_hex(&theme.panel_bg);
        let light = is_light(bg);
        // Açık zeminde koyu metin; Macchiato / Latte "Text" tonları.
        let fg = if light {
            Color::Rgb(0x4C, 0x4F, 0x69)
        } else {
            Color::Rgb(0xCA, 0xD3, 0xF5)
        };
        let selected_bg = parse_hex(&theme.selected_bg);
        let fg2 = if is_light(selected_bg) {
            Color::Rgb(0x11, 0x11, 0x1B)
        } else {
            Color::Rgb(0xF4, 0xDB, 0xD6)
        };
        let amber = if light {
            Color::Rgb(0xDF, 0x8E, 0x1D)
        } else {
            Color::Rgb(0xEE, 0xD4, 0x9F)
        };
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

    /// Terminalin kendi 16 rengi; arka plan terminale bırakılır. Eski
    /// terminallerde ve Linux konsolunda 24-bit renk yoktur.
    pub fn ansi16() -> Self {
        let plain = Style::default();
        let bold = Modifier::BOLD;
        Self {
            header: plain,
            brand: plain.fg(Color::Black).bg(Color::Cyan).add_modifier(bold),
            logo: plain.fg(Color::Black).bg(Color::Cyan).add_modifier(bold),
            header_meta: plain.fg(Color::DarkGray),
            panel: plain,
            panel_border: plain.fg(Color::DarkGray),
            panel_active: plain.fg(Color::Cyan),
            title: plain.fg(Color::Yellow).add_modifier(bold),
            selected: plain.fg(Color::Black).bg(Color::Cyan).add_modifier(bold),
            normal: plain,
            dim: plain.fg(Color::DarkGray),
            now_playing: plain.fg(Color::Green).add_modifier(bold),
            playing: plain.fg(Color::Green),
            paused: plain.fg(Color::Yellow),
            stopped: plain.fg(Color::DarkGray),
            key: plain.fg(Color::Magenta).add_modifier(bold),
            status_bar: plain,
            notify: plain.fg(Color::Yellow).add_modifier(bold),
            mascot: plain.fg(Color::Cyan).add_modifier(bold),
            error: plain.fg(Color::Red).add_modifier(bold),
            accent: plain.fg(Color::Cyan),
            bar_fill: plain.fg(Color::Cyan),
            bar_track: plain.fg(Color::DarkGray),
        }
    }

    /// Renksiz: yalnız kalın, ters ve soluk (`NO_COLOR`).
    pub fn monochrome() -> Self {
        let plain = Style::default();
        let bold = plain.add_modifier(Modifier::BOLD);
        let dim = plain.add_modifier(Modifier::DIM);
        let reversed = plain.add_modifier(Modifier::REVERSED | Modifier::BOLD);
        Self {
            header: plain,
            brand: reversed,
            logo: reversed,
            header_meta: dim,
            panel: plain,
            panel_border: dim,
            panel_active: bold,
            title: bold,
            selected: reversed,
            normal: plain,
            dim,
            now_playing: bold.add_modifier(Modifier::UNDERLINED),
            playing: bold,
            paused: plain,
            stopped: dim,
            key: bold,
            status_bar: plain,
            notify: bold,
            mascot: bold,
            error: bold.add_modifier(Modifier::UNDERLINED),
            accent: bold,
            bar_fill: bold,
            bar_track: dim,
        }
    }
}

/// Algısal parlaklık yarının üstündeyse açık renk sayılır.
fn is_light(color: Color) -> bool {
    match color {
        Color::Rgb(r, g, b) => {
            (0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)) / 255.0 > 0.5
        }
        _ => false,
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
    fn presets_resolve_and_light_theme_uses_dark_text() {
        let lua = Theme::default();
        let light = Styles::resolve("acik", &lua, false);
        assert_eq!(light.normal.fg, Some(Color::Rgb(0x4C, 0x4F, 0x69)));
        let dark = Styles::resolve("", &lua, false);
        assert_eq!(dark.normal.fg, Some(Color::Rgb(0xCA, 0xD3, 0xF5)));
        let contrast = Styles::resolve("kontrast", &lua, false);
        assert_eq!(
            contrast.selected.fg,
            Some(Color::Rgb(0x11, 0x11, 0x1B)),
            "sarı seçimde koyu metin"
        );
        let ansi = Styles::resolve("16renk", &lua, false);
        assert_eq!(ansi.accent.fg, Some(Color::Cyan));
        assert_eq!(ansi.panel.bg, None, "arka plan terminale kalır");
    }

    #[test]
    fn no_color_overrides_every_preset() {
        for (name, _) in PRESETS {
            let styles = Styles::resolve(name, &Theme::default(), true);
            for style in [styles.normal, styles.selected, styles.accent, styles.dim] {
                assert_eq!(style.fg, None, "{name}: ön plan rengi olmamalı");
                assert_eq!(style.bg, None, "{name}: arka plan rengi olmamalı");
            }
        }
    }

    #[test]
    fn styles_build_from_theme() {
        let styles = Styles::from_theme(&Theme::default());
        assert_eq!(styles.accent.fg, Some(Color::Rgb(0x8A, 0xAD, 0xF4)));
        assert_eq!(styles.panel.bg, Some(Color::Rgb(0x24, 0x27, 0x3A)));
    }
}
