//! Go deposundaki Lua eklentileri ve temaları Rust motorunda tek tek çalışır.
//!
//! Fixture'lar `tests/go-lua/` altında, Go `lua/` klasörünün kopyası. Yan etkiler
//! hermetik: `os.execute` kayıt tutan bir taslakla değiştirilir, dosya yazan
//! eklentiler geçici dizine yönlendirilir.
#![cfg(feature = "lua")]

use std::fs;
use std::path::{Path, PathBuf};

use pmusic_lua::{Engine, Theme};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/go-lua")
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// `require(module)` eden bir config hazırlar ve motoru yükler.
fn engine_with(module: &str) -> (tempfile::TempDir, Engine) {
    let dir = tempfile::tempdir().unwrap();
    let lua_dir = dir.path().join("lua");
    copy_dir(&fixture().join("plugins"), &lua_dir.join("plugins"));
    copy_dir(&fixture().join("themes"), &lua_dir.join("themes"));
    let out = dir.path().display();
    let init = format!(
        r#"
__commands = {{}}
os.execute = function(cmd) table.insert(__commands, cmd); return 0 end
PMUSIC_LOG = "{out}/plays.log"
PMUSIC_STATUS_FILE = "{out}/status.json"
PMUSIC_NOTIFIER = "true"
require("{module}")
"#
    );
    fs::write(lua_dir.join("init.lua"), init).unwrap();
    let mut engine = Engine::with_config_dir(dir.path());
    engine.set_music_dir("/muzik");
    engine
        .load()
        .unwrap_or_else(|err| panic!("{module} yüklenemedi: {err}"));
    (dir, engine)
}

/// Kancaları tetikler ve hata bildirimi olmadığını doğrular; bildirimleri döner.
fn exercise(engine: &mut Engine, module: &str) -> Vec<String> {
    engine.call_on_song_change("So What", "/muzik/Jazz/So What.mp3", "Jazz");
    for state in ["playing", "paused", "playing", "stopped"] {
        engine.call_on_state_change(state);
    }
    engine.call_on_song_change("Blue in Green", "/muzik/Jazz/Blue in Green.mp3", "Jazz");
    let mut notes = Vec::new();
    while let Some(note) = engine.pop_notification() {
        assert!(
            !note.starts_with("lua "),
            "{module} kancası hata verdi: {note}"
        );
        notes.push(note);
    }
    notes
}

#[test]
fn every_go_plugin_loads_and_runs_its_hooks() {
    let plugins: Vec<String> = fs::read_dir(fixture().join("plugins"))
        .unwrap()
        .map(|entry| {
            entry
                .unwrap()
                .path()
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(plugins.len(), 7, "Go deposundaki yedi eklenti");
    for plugin in plugins {
        let module = format!("plugins/{plugin}");
        let (_dir, mut engine) = engine_with(&module);
        exercise(&mut engine, &module);
    }
}

#[test]
fn logger_appends_each_track() {
    let (dir, mut engine) = engine_with("plugins/logger");
    exercise(&mut engine, "logger");
    let log = fs::read_to_string(dir.path().join("plays.log")).unwrap();
    assert_eq!(log.lines().count(), 2, "{log}");
    assert!(log.contains("Jazz / So What"));
}

#[test]
fn statusline_writes_status_file() {
    let (dir, mut engine) = engine_with("plugins/statusline");
    exercise(&mut engine, "statusline");
    let status = fs::read_to_string(dir.path().join("status.json")).unwrap();
    assert!(status.contains("Blue in Green"), "{status}");
}

#[test]
fn keymaps_plugin_registers_reload() {
    let (_dir, engine) = engine_with("plugins/keymaps");
    assert_eq!(engine.keymap("ctrl+l").as_deref(), Some("reload_lua"));
}

#[test]
fn stats_plugin_counts_replays() {
    let (_dir, mut engine) = engine_with("plugins/stats");
    exercise(&mut engine, "stats");
    engine.call_on_song_change("So What", "/muzik/Jazz/So What.mp3", "Jazz");
    assert_eq!(
        engine.pop_notification().as_deref(),
        Some("♻  played 2× this session")
    );
}

#[test]
fn listen_time_plugin_reports_on_each_track() {
    let (_dir, mut engine) = engine_with("plugins/listen-time");
    let notes = exercise(&mut engine, "listen-time");
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes.iter().all(|note| note.starts_with("Listened: ")));
}

#[test]
fn every_go_theme_changes_the_palette() {
    for theme in ["catppuccin", "gruvbox", "tokyo-night"] {
        let (_dir, engine) = engine_with(&format!("themes/{theme}"));
        assert_ne!(engine.theme(), Theme::default(), "{theme} uygulanmadı");
    }
}

#[test]
fn go_sample_init_runs() {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&fixture(), &dir.path().join("lua"));
    let mut engine = Engine::with_config_dir(dir.path());
    engine.load().unwrap();
    assert_eq!(engine.theme().accent, "#88C0D0");
    engine.call_on_song_change("So What", "/m/So What.mp3", "Jazz");
    assert_eq!(engine.pop_notification().as_deref(), Some("▶  So What"));
}
