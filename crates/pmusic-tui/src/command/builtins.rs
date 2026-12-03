//! Yerleşik komutlar (Go `internal/ui/command/builtin/builtins.go` karşılığı).
//!
//! Bağımlı olduğu crate henüz hazır olmayan komutlar açıkça `NotImplemented`
//! döner; kullanıcıya "taşınmadı" yerine neyin eksik olduğu söylenir.

use std::time::Duration;

use crate::app::App;
use crate::command::{Command, Outcome, ParsedCommand};

fn command(
    name: &'static str,
    aliases: &'static [&'static str],
    category: &'static str,
    summary: &'static str,
    usage: &'static str,
    completions: &'static [&'static str],
    execute: fn(&mut App, &ParsedCommand) -> Result<Outcome, String>,
) -> Command {
    Command {
        name,
        aliases,
        category,
        summary,
        usage,
        examples: &[],
        completions,
        value_flags: &[],
        execute,
    }
}

pub fn commands() -> &'static [Command] {
    static COMMANDS: std::sync::OnceLock<Vec<Command>> = std::sync::OnceLock::new();
    COMMANDS.get_or_init(|| {
        vec![
            command(
                "play",
                &["pl"],
                "Playback",
                "Play selected or specified track",
                ":play [track|index]",
                &[],
                play,
            ),
            command(
                "pause",
                &["pa"],
                "Playback",
                "Pause playback",
                ":pause",
                &[],
                pause,
            ),
            command(
                "toggle",
                &["t"],
                "Playback",
                "Toggle play/pause",
                ":toggle",
                &[],
                toggle,
            ),
            command(
                "next",
                &["n"],
                "Playback",
                "Play next track",
                ":next",
                &[],
                next,
            ),
            command(
                "prev",
                &["previous", "p"],
                "Playback",
                "Play previous track",
                ":prev",
                &[],
                prev,
            ),
            command(
                "seek",
                &["sk"],
                "Playback",
                "Move within the current track",
                ":seek <+seconds|-seconds|mm:ss|percent|start|end>",
                &["+5", "+30", "-5", "-30", "start", "50%", "end"],
                seek,
            ),
            command(
                "volume",
                &["vol", "v"],
                "Audio",
                "Inspect or change volume",
                ":volume [0-100|+N|-N|mute|unmute|toggle]",
                &["25", "50", "75", "100", "mute", "unmute", "toggle"],
                volume,
            ),
            command(
                "loop",
                &["repeat"],
                "Audio",
                "Inspect or change looping",
                ":loop [on|off|toggle]",
                &["on", "off", "toggle"],
                loop_cmd,
            ),
            command(
                "queue",
                &[],
                "Queue",
                "Open or clear the play queue",
                ":queue [show|clear]",
                &["show", "clear"],
                queue,
            ),
            command(
                "search",
                &["find"],
                "Library",
                "Search the local music library",
                ":search [query]",
                &[],
                search,
            ),
            command(
                "playlist",
                &["tag", "lists"],
                "Library",
                "Open or queue a GenLang playlist",
                ":playlist [list|show|queue] [name]",
                &["list", "show", "queue"],
                playlist,
            ),
            command(
                "type",
                &["tur"],
                "Library",
                "Browse tracks by GenLang type",
                ":type [name]",
                &[],
                type_cmd,
            ),
            command(
                "inspect",
                &["dyaz"],
                "Library",
                "Show catalog types and sets for a track",
                ":inspect",
                &[],
                inspect,
            ),
            command(
                "online",
                &["yt"],
                "Library",
                "Search YouTube for music",
                ":online [query]",
                &[],
                online,
            ),
            Command {
                execute: download,
                value_flags: &["f", "folder"],
                ..command(
                    "download",
                    &["dl"],
                    "Library",
                    "Open the search/download flow",
                    ":download <query|url> [-f <folder>]",
                    &[],
                    download,
                )
            },
            command(
                "reload",
                &["source"],
                "Application",
                "Reload configuration or library",
                ":reload [lua|library]",
                &["lua", "library"],
                reload,
            ),
            command(
                "quit",
                &["q"],
                "Application",
                "Quit pmusic",
                ":quit[!]",
                &[],
                quit,
            ),
            command(
                "help",
                &["h"],
                "Application",
                "Browse command help",
                ":help [commands|keys|command]",
                &["commands", "keys"],
                help,
            ),
            command(
                "history",
                &["hist"],
                "Application",
                "View or clear command history",
                ":history [N|clear]",
                &["clear", "20"],
                history,
            ),
            command(
                "stats",
                &["statistics"],
                "Application",
                "Show listening activity",
                ":stats [today|week|all|artist <name>]",
                &["today", "week", "all", "artist"],
                stats,
            ),
            command(
                "who",
                &["profile"],
                "Application",
                "Show the creator's profile",
                ":who",
                &[],
                who,
            ),
            command(
                "art",
                &["cover"],
                "Library",
                "Show the current track's cover art",
                ":art",
                &[],
                art,
            ),
            command(
                "theme",
                &["tema"],
                "Interface",
                "Switch theme (koyu, acik, kontrast, 16renk, renksiz, lua)",
                ":theme <name>",
                &["koyu", "acik", "kontrast", "16renk", "renksiz", "lua"],
                theme,
            ),
            command(
                "ascii",
                &[],
                "Interface",
                "Use ASCII-only borders and symbols",
                ":ascii on|off",
                &["on", "off"],
                ascii,
            ),
            command(
                "album",
                &[],
                "Interface",
                "Show or hide the album/cover panel",
                ":album on|off",
                &["on", "off"],
                album,
            ),
            command(
                "view",
                &["v"],
                "Interface",
                "Switch view (library, queue, stats)",
                ":view library|queue|stats",
                &["library", "queue", "stats"],
                view,
            ),
        ]
    })
}

fn play(app: &mut App, parsed: &ParsedCommand) -> Result<Outcome, String> {
    let Some(query) = parsed.arg(0) else {
        app.play_selected();
        return Ok(Outcome::None);
    };

    // Sayıysa geçerli listedeki sıra (1 tabanlı).
    if let Ok(index) = query.parse::<usize>() {
        let tracks = app.current_tracks().to_vec();
        let Some(track) = index.checked_sub(1).and_then(|i| tracks.get(i)).cloned() else {
            return Err(format!("geçersiz sıra: {index}"));
        };
        app.play_track(track);
        return Ok(Outcome::None);
    }

    // Değilse kütüphanede ilk ad eşleşmesi.
    let needle = query.to_lowercase();
    let found = app
        .folders
        .iter()
        .flat_map(|folder| folder.tracks.iter())
        .find(|track| track.name.to_lowercase().contains(&needle))
        .cloned();
    match found {
        Some(track) => {
            app.play_track(track);
            Ok(Outcome::None)
        }
        None => Err(format!("parça bulunamadı: {query}")),
    }
}

fn pause(app: &mut App, _: &ParsedCommand) -> Result<Outcome, String> {
    app.pause();
    Ok(Outcome::None)
}

fn toggle(app: &mut App, _: &ParsedCommand) -> Result<Outcome, String> {
    app.toggle_pause();
    Ok(Outcome::None)
}

fn next(app: &mut App, _: &ParsedCommand) -> Result<Outcome, String> {
    app.play_next();
    Ok(Outcome::None)
}

fn prev(app: &mut App, _: &ParsedCommand) -> Result<Outcome, String> {
    app.play_prev();
    Ok(Outcome::None)
}

/// `:seek` konumu: göreli saniye, `mm:ss`, yüzde, `start`/`end`.
pub fn parse_position(input: &str, total: Duration, elapsed: Duration) -> Result<Duration, String> {
    let text = input.trim();
    if text.eq_ignore_ascii_case("start") {
        return Ok(Duration::ZERO);
    }
    if text.eq_ignore_ascii_case("end") {
        return Ok(total);
    }
    if let Some(percent) = text.strip_suffix('%') {
        let value: f64 = percent
            .parse()
            .map_err(|_| format!("geçersiz yüzde: {text}"))?;
        if !(0.0..=100.0).contains(&value) {
            return Err("yüzde 0-100 arasında olmalı".to_string());
        }
        return Ok(total.mul_f64(value / 100.0));
    }
    if let Some((minutes, seconds)) = text.split_once(':') {
        let minutes: u64 = minutes
            .parse()
            .map_err(|_| format!("geçersiz süre: {text}"))?;
        let seconds: u64 = seconds
            .parse()
            .map_err(|_| format!("geçersiz süre: {text}"))?;
        return Ok(Duration::from_secs(minutes * 60 + seconds));
    }

    let signed = text.starts_with('+') || text.starts_with('-');
    let value: i64 = text
        .parse()
        .map_err(|_| format!("geçersiz konum: {text}"))?;
    if signed {
        let base = elapsed.as_secs() as i64 + value;
        return Ok(Duration::from_secs(base.max(0) as u64));
    }
    Ok(Duration::from_secs(value.max(0) as u64))
}

fn seek(app: &mut App, parsed: &ParsedCommand) -> Result<Outcome, String> {
    let Some(input) = parsed.arg(0) else {
        return Err("kullanım: :seek <+seconds|-seconds|mm:ss|percent|start|end>".to_string());
    };
    let (_, elapsed, total) = app.progress();
    let target = parse_position(input, total, elapsed)?;
    if app.seek_to(target) {
        Ok(Outcome::None)
    } else {
        Ok(Outcome::Error(
            "çalan parça yok ya da süre bilinmiyor".into(),
        ))
    }
}

fn volume(app: &mut App, parsed: &ParsedCommand) -> Result<Outcome, String> {
    let Some(input) = parsed.arg(0) else {
        return Ok(Outcome::Message(format!(
            "volume: {}%",
            app.volume_percent()
        )));
    };
    match input {
        "mute" => {
            app.mute();
            Ok(Outcome::None)
        }
        "unmute" => {
            app.unmute();
            Ok(Outcome::None)
        }
        "toggle" => {
            app.toggle_mute();
            Ok(Outcome::None)
        }
        other => {
            if let Some(rest) = other.strip_prefix('+') {
                let delta: f32 = rest.parse().map_err(|_| format!("geçersiz ses: {other}"))?;
                app.set_volume(app.volume + delta / 100.0);
            } else if let Some(rest) = other.strip_prefix('-') {
                let delta: f32 = rest.parse().map_err(|_| format!("geçersiz ses: {other}"))?;
                app.set_volume(app.volume - delta / 100.0);
            } else {
                let percent: f32 = other
                    .parse()
                    .map_err(|_| format!("geçersiz ses: {other}"))?;
                if !(0.0..=100.0).contains(&percent) {
                    return Err("ses 0-100 arasında olmalı".to_string());
                }
                app.set_volume(percent / 100.0);
            }
            Ok(Outcome::Message(format!(
                "volume: {}%",
                app.volume_percent()
            )))
        }
    }
}

fn loop_cmd(app: &mut App, parsed: &ParsedCommand) -> Result<Outcome, String> {
    match parsed.arg(0) {
        None => Ok(Outcome::Message(format!(
            "loop: {}",
            if app.loop_enabled { "on" } else { "off" }
        ))),
        Some("on") => {
            app.loop_enabled = true;
            Ok(Outcome::None)
        }
        Some("off") => {
            app.loop_enabled = false;
            Ok(Outcome::None)
        }
        Some("toggle") => {
            app.toggle_loop();
            Ok(Outcome::None)
        }
        Some(other) => Err(format!("geçersiz loop değeri: {other}")),
    }
}

fn queue(app: &mut App, parsed: &ParsedCommand) -> Result<Outcome, String> {
    match parsed.arg(0) {
        None | Some("show") => Ok(Outcome::OpenQueue),
        Some("clear") => {
            app.queue_clear();
            Ok(Outcome::None)
        }
        Some(other) => Err(format!("geçersiz queue alt komutu: {other}")),
    }
}

fn search(_app: &mut App, parsed: &ParsedCommand) -> Result<Outcome, String> {
    Ok(Outcome::OpenSearch(parsed.args.join(" ")))
}

fn online(_app: &mut App, parsed: &ParsedCommand) -> Result<Outcome, String> {
    Ok(Outcome::OpenOnlineSearch {
        query: parsed.args.join(" "),
        download: false,
        folder: None,
    })
}

fn download(_app: &mut App, parsed: &ParsedCommand) -> Result<Outcome, String> {
    Ok(Outcome::OpenOnlineSearch {
        query: parsed.args.join(" "),
        download: true,
        folder: parsed
            .flag("f")
            .or_else(|| parsed.flag("folder"))
            .map(str::to_string),
    })
}

fn playlist(app: &mut App, parsed: &ParsedCommand) -> Result<Outcome, String> {
    let names = app.playlist_names();
    match parsed.arg(0) {
        None | Some("list") => {
            if names.is_empty() {
                Ok(Outcome::Message("no GenLang playlists loaded".into()))
            } else {
                Ok(Outcome::Message(format!(
                    "playlists: {}",
                    names.join(" · ")
                )))
            }
        }
        Some("show") => {
            let name = parsed.args.get(1..).unwrap_or_default().join(" ");
            if name.is_empty() {
                return Err("kullanım: :playlist show <name>".into());
            }
            Ok(Outcome::ShowPlaylist(name))
        }
        Some("queue") => {
            let name = parsed.args.get(1..).unwrap_or_default().join(" ");
            if name.is_empty() {
                return Err("kullanım: :playlist queue <name>".into());
            }
            Ok(Outcome::QueuePlaylist(name))
        }
        Some(name) => Ok(Outcome::ShowPlaylist(name.to_string())),
    }
}

fn type_cmd(app: &mut App, parsed: &ParsedCommand) -> Result<Outcome, String> {
    let Some(name) = parsed.arg(0) else {
        let names = app
            .catalog
            .as_ref()
            .map(|catalog| catalog.type_names())
            .unwrap_or_default();
        return Ok(Outcome::Message(if names.is_empty() {
            "no GenLang types loaded".into()
        } else {
            format!("types: {}", names.join(" · "))
        }));
    };
    Ok(Outcome::ShowType(name.to_string()))
}

fn inspect(app: &mut App, _: &ParsedCommand) -> Result<Outcome, String> {
    app.inspect_selected();
    Ok(Outcome::None)
}

fn art(_app: &mut App, _: &ParsedCommand) -> Result<Outcome, String> {
    Ok(Outcome::OpenCover)
}

fn reload(_app: &mut App, parsed: &ParsedCommand) -> Result<Outcome, String> {
    match parsed.arg(0) {
        None | Some("lua") => Ok(Outcome::ReloadLua),
        Some("library") => Ok(Outcome::RescanLibrary),
        Some(other) => Err(format!("geçersiz reload hedefi: {other}")),
    }
}

fn quit(_app: &mut App, _: &ParsedCommand) -> Result<Outcome, String> {
    Ok(Outcome::Quit)
}

fn help(_app: &mut App, parsed: &ParsedCommand) -> Result<Outcome, String> {
    Ok(Outcome::OpenHelp(parsed.arg(0).map(str::to_string)))
}

fn history(app: &mut App, parsed: &ParsedCommand) -> Result<Outcome, String> {
    match parsed.arg(0) {
        Some("clear") => {
            app.clear_command_history();
            Ok(Outcome::Message("history cleared".into()))
        }
        Some(limit) => {
            let count: usize = limit
                .parse()
                .map_err(|_| format!("geçersiz sayı: {limit}"))?;
            Ok(Outcome::Message(app.history_summary(count)))
        }
        None => Ok(Outcome::Message(app.history_summary(20))),
    }
}

/// Go `stats`: varsayılan kapsam bugün, kapsam büyük/küçük harf duyarsız.
fn stats(_app: &mut App, parsed: &ParsedCommand) -> Result<Outcome, String> {
    let scope = parsed
        .arg(0)
        .map(str::to_lowercase)
        .unwrap_or_else(|| "today".into());
    if scope == "artist" {
        let artist = parsed
            .args
            .iter()
            .skip(1)
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        if artist.trim().is_empty() {
            return Err("Missing artist name. Usage: :stats artist <name>".into());
        }
        return Ok(Outcome::OpenStats {
            period: "all".into(),
            artist: Some(artist),
        });
    }
    if !matches!(scope.as_str(), "today" | "week" | "all") {
        return Err(format!(
            "Unknown statistics scope: {scope}. Usage: :stats [today|week|all|artist <name>]"
        ));
    }
    Ok(Outcome::OpenStats {
        period: scope,
        artist: None,
    })
}

fn who(_app: &mut App, _: &ParsedCommand) -> Result<Outcome, String> {
    Ok(Outcome::Message(
        "pmusic · Padros (Padrosum) — github.com/Padrosum/pmusic · Rust portu: pmusic-rs".into(),
    ))
}

fn on_off(value: Option<&str>, current: bool) -> Result<bool, String> {
    match value {
        None => Ok(!current),
        Some("on" | "açık" | "acik" | "1" | "true") => Ok(true),
        Some("off" | "kapalı" | "kapali" | "0" | "false") => Ok(false),
        Some(other) => Err(format!("on ya da off bekleniyor: {other}")),
    }
}

fn theme(app: &mut App, cmd: &ParsedCommand) -> Result<Outcome, String> {
    let Some(name) = cmd.arg(0) else {
        let current = if app.prefs.theme.is_empty() {
            "lua"
        } else {
            app.prefs.theme.as_str()
        };
        let names: Vec<&str> = crate::theme::PRESETS
            .iter()
            .map(|(name, _)| *name)
            .collect();
        return Ok(Outcome::Message(format!(
            "tema: {current} · seçenekler: {}",
            names.join(", ")
        )));
    };
    app.set_theme(name)?;
    Ok(Outcome::Message(format!("tema: {name}")))
}

fn ascii(app: &mut App, cmd: &ParsedCommand) -> Result<Outcome, String> {
    let enabled = on_off(cmd.arg(0), app.prefs.ascii)?;
    app.set_ascii(enabled);
    Ok(Outcome::Message(format!(
        "ascii: {}",
        if enabled { "açık" } else { "kapalı" }
    )))
}

fn album(app: &mut App, cmd: &ParsedCommand) -> Result<Outcome, String> {
    let enabled = on_off(cmd.arg(0), app.prefs.album_panel)?;
    app.set_album_panel(enabled);
    Ok(Outcome::Message(format!(
        "albüm paneli: {}",
        if enabled { "açık" } else { "kapalı" }
    )))
}

fn view(app: &mut App, cmd: &ParsedCommand) -> Result<Outcome, String> {
    let view = match cmd.arg(0).unwrap_or("library") {
        "library" | "kutuphane" | "kütüphane" | "1" => crate::ui::View::Library,
        "queue" | "kuyruk" | "2" => crate::ui::View::Queue,
        "stats" | "istatistik" | "3" => crate::ui::View::Stats,
        other => return Err(format!("bilinmeyen görünüm: {other}")),
    };
    app.set_view(view);
    Ok(Outcome::None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_seek_positions() {
        let total = Duration::from_secs(200);
        let elapsed = Duration::from_secs(50);
        assert_eq!(
            parse_position("+30", total, elapsed).unwrap(),
            Duration::from_secs(80)
        );
        assert_eq!(
            parse_position("-30", total, elapsed).unwrap(),
            Duration::from_secs(20)
        );
        assert_eq!(
            parse_position("2:15", total, elapsed).unwrap(),
            Duration::from_secs(135)
        );
        assert_eq!(
            parse_position("50%", total, elapsed).unwrap(),
            Duration::from_secs(100)
        );
        assert_eq!(
            parse_position("start", total, elapsed).unwrap(),
            Duration::ZERO
        );
        assert_eq!(parse_position("end", total, elapsed).unwrap(), total);
        assert_eq!(
            parse_position("90", total, elapsed).unwrap(),
            Duration::from_secs(90)
        );
        assert!(parse_position("150%", total, elapsed).is_err());
        assert!(parse_position("bozuk", total, elapsed).is_err());
    }

    #[test]
    fn stats_scope_defaults_to_today_and_ignores_case() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new_offline(dir.path()).unwrap();
        let run = |app: &mut App, input: &str| {
            let parsed = crate::command::parser::parse(input, &[]).unwrap();
            stats(app, &parsed)
        };
        let period = |outcome: Result<Outcome, String>| match outcome {
            Ok(Outcome::OpenStats { period, artist }) => (period, artist),
            _ => panic!("OpenStats bekleniyordu"),
        };
        assert_eq!(period(run(&mut app, "stats")), ("today".into(), None));
        assert_eq!(period(run(&mut app, "stats WEEK")), ("week".into(), None));
        assert_eq!(
            period(run(&mut app, "stats Artist Duman")),
            ("all".into(), Some("Duman".into()))
        );
        assert!(
            run(&mut app, "stats artist")
                .unwrap_err()
                .contains("Missing artist name")
        );
        assert!(
            run(&mut app, "stats yarın")
                .unwrap_err()
                .contains("Unknown statistics scope")
        );
    }

    #[test]
    fn registry_has_all_go_command_names() {
        let names: Vec<&str> = commands().iter().map(|command| command.name).collect();
        for expected in [
            "play", "pause", "toggle", "next", "prev", "seek", "volume", "loop", "queue", "search",
            "playlist", "type", "inspect", "online", "download", "reload", "quit", "help",
            "history", "stats", "who", "art",
        ] {
            assert!(names.contains(&expected), "eksik komut: {expected}");
        }
        // Go'nun 22 komutu + arayüz komutları (theme, ascii, album, view).
        assert_eq!(commands().len(), 26);
    }
}
