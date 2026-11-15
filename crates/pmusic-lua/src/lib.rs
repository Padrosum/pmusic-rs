//! Lua 5.1 eklenti köprüsü (`mlua` vendored).
//!
//! Go `internal/lua` API'sinin tek iş parçacığında sahiplenilen karşılığı.
//! `Lua` ve callback'ler `Send` olmadığı için `Engine` bilerek `!Send` kalır;
//! TUI ana olay döngüsünden eşzamanlı çağrılır.

use mlua::{Function, Lua, Table, Value};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CurrentTrack {
    pub name: String,
    pub path: String,
    pub folder: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Enabled {
    #[serde(default)]
    plugins: Vec<String>,
    #[serde(default)]
    themes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
struct State {
    theme: Theme,
    keymaps: HashMap<String, String>,
    key_functions: HashMap<String, Function>,
    music_dir: String,
    current: CurrentTrack,
    notifications: Vec<String>,
    song_hooks: Vec<Function>,
    state_hooks: Vec<Function>,
}

#[derive(Debug, thiserror::Error)]
pub enum LuaError {
    #[error("Lua yapılandırma yolu belirlenemedi")]
    ConfigPath,
    #[error("Lua dosyası okunamadı {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("Lua betiği başarısız {path}: {reason}")]
    Script { path: PathBuf, reason: String },
    #[error("Lua API hatası: {0}")]
    Api(String),
}

impl From<mlua::Error> for LuaError {
    fn from(error: mlua::Error) -> Self {
        Self::Api(error.to_string())
    }
}

/// Lua VM sahibi. `Lua` !Send olduğundan bu nesne tek olay döngüsünde tutulmalı.
pub struct Engine {
    lua: Option<Lua>,
    state: Rc<RefCell<State>>,
    config_dir: PathBuf,
    music_dir: String,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Self {
            lua: None,
            state: Rc::new(RefCell::new(State::default())),
            config_dir: default_config_dir().unwrap_or_default(),
            music_dir: String::new(),
        }
    }

    pub fn with_config_dir(path: impl Into<PathBuf>) -> Self {
        let mut engine = Self::new();
        engine.config_dir = path.into();
        engine
    }

    pub fn set_music_dir(&mut self, path: impl Into<String>) {
        let path = path.into();
        self.music_dir = path.clone();
        self.state.borrow_mut().music_dir = path;
    }

    pub fn music_dir(&self) -> String {
        self.music_dir.clone()
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    /// `~/.config/pmusic/lua/init.lua` yüklenir; önceki VM ve hook'lar sıfırlanır.
    pub fn load(&mut self) -> Result<(), LuaError> {
        let path = self.config_dir.join("lua/init.lua");
        self.load_from(&path)
    }

    /// Test/portable kurulumlar için belirli init yolu.
    pub fn load_from(&mut self, init_path: &Path) -> Result<(), LuaError> {
        let current = self.state.borrow().current.clone();
        let music_dir = self.music_dir.clone();
        self.lua = None;
        *self.state.borrow_mut() = State {
            current,
            music_dir,
            ..State::default()
        };

        let lua = Lua::new();
        self.register_api(&lua)?;
        let lua_dir = init_path.parent().unwrap_or_else(|| Path::new("."));
        extend_package_path(&lua, lua_dir)?;

        let enabled = self.read_enabled();
        for name in enabled.plugins {
            self.run_optional(
                &lua,
                &lua_dir.join("plugins").join(format!("{name}.lua")),
                "plugin",
            )?;
        }
        for name in enabled.themes {
            self.run_optional(
                &lua,
                &lua_dir.join("themes").join(format!("{name}.lua")),
                "theme",
            )?;
        }

        if init_path.exists() {
            let source = fs::read_to_string(init_path).map_err(|source| LuaError::Read {
                path: init_path.to_path_buf(),
                source,
            })?;
            lua.load(&source)
                .set_name(init_path.to_string_lossy())
                .exec()
                .map_err(|err| LuaError::Script {
                    path: init_path.to_path_buf(),
                    reason: err.to_string(),
                })?;
        }
        self.lua = Some(lua);
        Ok(())
    }

    fn read_enabled(&mut self) -> Enabled {
        let path = self.config_dir.join("enabled.json");
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn run_optional(&self, lua: &Lua, path: &Path, kind: &str) -> Result<(), LuaError> {
        if !path.exists() {
            return Ok(());
        }
        let source = fs::read_to_string(path).map_err(|source| LuaError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        if let Err(err) = lua.load(&source).set_name(path.to_string_lossy()).exec() {
            self.state
                .borrow_mut()
                .notifications
                .push(format!("{kind} {}: {err}", path.display()));
        }
        Ok(())
    }

    fn register_api(&self, lua: &Lua) -> Result<(), LuaError> {
        let api = lua.create_table().map_err(api_error)?;
        api.set("version", "0.2.0").map_err(api_error)?;

        let state = Rc::clone(&self.state);
        api.set(
            "set_theme",
            lua.create_function(move |_, values: Table| {
                let mut state = state.borrow_mut();
                set_theme_field(&values, "accent", &mut state.theme.accent)?;
                set_theme_field(&values, "dim", &mut state.theme.dim)?;
                set_theme_field(&values, "selected_bg", &mut state.theme.selected_bg)?;
                set_theme_field(&values, "now_playing", &mut state.theme.now_playing)?;
                set_theme_field(&values, "border", &mut state.theme.border)?;
                set_theme_field(&values, "border_active", &mut state.theme.border_active)?;
                set_theme_field(&values, "title", &mut state.theme.title)?;
                set_theme_field(&values, "status_bg", &mut state.theme.status_bg)?;
                set_theme_field(&values, "panel_bg", &mut state.theme.panel_bg)?;
                set_theme_field(&values, "key", &mut state.theme.key)?;
                Ok(())
            })
            .map_err(api_error)?,
        )
        .map_err(api_error)?;

        let state = Rc::clone(&self.state);
        api.set(
            "get_theme",
            lua.create_function(move |lua, ()| {
                let state = state.borrow();
                let table = lua.create_table()?;
                let theme = &state.theme;
                table.set("accent", theme.accent.clone())?;
                table.set("dim", theme.dim.clone())?;
                table.set("selected_bg", theme.selected_bg.clone())?;
                table.set("now_playing", theme.now_playing.clone())?;
                table.set("border", theme.border.clone())?;
                table.set("border_active", theme.border_active.clone())?;
                table.set("title", theme.title.clone())?;
                table.set("status_bg", theme.status_bg.clone())?;
                table.set("panel_bg", theme.panel_bg.clone())?;
                table.set("key", theme.key.clone())?;
                Ok(table)
            })
            .map_err(api_error)?,
        )
        .map_err(api_error)?;

        let state = Rc::clone(&self.state);
        api.set(
            "register_keymap",
            lua.create_function(move |_, (key, action): (String, Value)| {
                let mut state = state.borrow_mut();
                match action {
                    Value::String(action) => {
                        let action = action.to_str()?.to_string();
                        if valid_action(&action) {
                            state.keymaps.insert(key, action);
                        } else {
                            state
                                .notifications
                                .push(format!("unknown keymap action: {action}"));
                        }
                    }
                    Value::Function(function) => {
                        state.key_functions.insert(key, function);
                    }
                    _ => state
                        .notifications
                        .push("register_keymap: arg2 must be a string action or a function".into()),
                }
                Ok(())
            })
            .map_err(api_error)?,
        )
        .map_err(api_error)?;

        let state = Rc::clone(&self.state);
        api.set(
            "on_song_change",
            lua.create_function(move |_, function: Function| {
                state.borrow_mut().song_hooks.push(function);
                Ok(())
            })
            .map_err(api_error)?,
        )
        .map_err(api_error)?;
        let state = Rc::clone(&self.state);
        api.set(
            "on_state_change",
            lua.create_function(move |_, function: Function| {
                state.borrow_mut().state_hooks.push(function);
                Ok(())
            })
            .map_err(api_error)?,
        )
        .map_err(api_error)?;
        let state = Rc::clone(&self.state);
        api.set(
            "notify",
            lua.create_function(move |_, message: String| {
                state.borrow_mut().notifications.push(message);
                Ok(())
            })
            .map_err(api_error)?,
        )
        .map_err(api_error)?;

        let config_dir = self.config_dir.join("lua").to_string_lossy().to_string();
        api.set(
            "config_dir",
            lua.create_function(move |_, ()| Ok(config_dir.clone()))
                .map_err(api_error)?,
        )
        .map_err(api_error)?;
        let state = Rc::clone(&self.state);
        api.set(
            "music_dir",
            lua.create_function(move |_, ()| Ok(state.borrow().music_dir.clone()))
                .map_err(api_error)?,
        )
        .map_err(api_error)?;
        let state = Rc::clone(&self.state);
        api.set(
            "current_track",
            lua.create_function(move |lua, ()| {
                let current = state.borrow().current.clone();
                let table = lua.create_table()?;
                table.set("name", current.name)?;
                table.set("path", current.path)?;
                table.set("folder", current.folder)?;
                Ok(table)
            })
            .map_err(api_error)?,
        )
        .map_err(api_error)?;
        lua.globals().set("pmusic", api).map_err(api_error)?;
        Ok(())
    }

    pub fn theme(&self) -> Theme {
        self.state.borrow().theme.clone()
    }

    pub fn keymap(&self, key: &str) -> Option<String> {
        self.state.borrow().keymaps.get(key).cloned()
    }

    pub fn has_key_function(&self, key: &str) -> bool {
        self.state.borrow().key_functions.contains_key(key)
    }

    pub fn call_key_function(&self, key: &str) -> Result<(), LuaError> {
        let Some(lua) = &self.lua else { return Ok(()) };
        let function = self.state.borrow().key_functions.get(key).cloned();
        if let Some(function) = function {
            function.call::<()>(()).map_err(api_error)?;
        }
        let _ = lua;
        Ok(())
    }

    pub fn pop_notification(&mut self) -> Option<String> {
        if self.state.borrow().notifications.is_empty() {
            return None;
        }
        Some(self.state.borrow_mut().notifications.remove(0))
    }

    pub fn call_on_song_change(&mut self, name: &str, path: &str, folder: &str) {
        self.state.borrow_mut().current = CurrentTrack {
            name: name.into(),
            path: path.into(),
            folder: folder.into(),
        };
        let Some(lua) = &self.lua else { return };
        let hooks = self.state.borrow().song_hooks.clone();
        for hook in hooks {
            let table = lua.create_table();
            let result = table.and_then(|table| {
                table.set("name", name)?;
                table.set("path", path)?;
                table.set("folder", folder)?;
                hook.call::<()>(table)
            });
            if let Err(err) = result {
                self.state
                    .borrow_mut()
                    .notifications
                    .push(format!("lua on_song_change: {err}"));
            }
        }
    }

    pub fn call_on_state_change(&mut self, state_name: &str) {
        if self.lua.is_none() {
            return;
        }
        let hooks = self.state.borrow().state_hooks.clone();
        for hook in hooks {
            if let Err(err) = hook.call::<()>(state_name) {
                self.state
                    .borrow_mut()
                    .notifications
                    .push(format!("lua on_state_change: {err}"));
            }
        }
    }

    pub fn close(&mut self) {
        self.lua = None;
    }
}

fn default_config_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("pmusic"))
}

fn api_error(error: impl std::fmt::Display) -> mlua::Error {
    mlua::Error::external(error.to_string())
}

fn set_theme_field(table: &Table, field: &str, target: &mut String) -> mlua::Result<()> {
    let value: Value = table.get(field)?;
    *target = match value {
        Value::Nil => return Ok(()),
        Value::String(value) => value.to_string_lossy().to_string(),
        Value::Number(value) => value.to_string(),
        Value::Integer(value) => value.to_string(),
        Value::Boolean(value) => value.to_string(),
        _ => return Ok(()),
    };
    Ok(())
}

fn extend_package_path(lua: &Lua, lua_dir: &Path) -> Result<(), LuaError> {
    let globals = lua.globals();
    let package: Table = globals.get("package").map_err(api_error)?;
    let current: String = package.get("path").map_err(api_error)?;
    let path = format!(
        "{current};{};{}",
        lua_dir.join("?.lua").display(),
        lua_dir.join("?/init.lua").display()
    );
    package.set("path", path).map_err(api_error)?;
    Ok(())
}

fn valid_action(action: &str) -> bool {
    matches!(
        action,
        "toggle_pause"
            | "next"
            | "prev"
            | "loop"
            | "focus_folders"
            | "focus_tracks"
            | "reload_lua"
            | "quit"
            | "vol_up"
            | "vol_down"
            | "seek_back5"
            | "seek_fwd5"
            | "seek_back30"
            | "seek_fwd30"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lua_fixture() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("lua");
        fs::create_dir_all(root.join("plugins")).unwrap();
        fs::create_dir_all(root.join("themes")).unwrap();
        let init = root.join("init.lua");
        (dir, init)
    }

    #[test]
    fn default_theme_matches_go_palette() {
        let theme = Theme::default();
        assert_eq!(theme.accent, "#8AADF4");
        assert_eq!(theme.dim, "#5B6078");
        assert_eq!(theme.key, "#C6A0F6");
    }

    #[test]
    fn theme_api_keymaps_notify_and_live_current_track() {
        let (_dir, init) = lua_fixture();
        fs::write(
            &init,
            r##"
            pmusic.set_theme({accent="#123456", panel_bg="#010203"})
            pmusic.register_keymap("x", "next")
            pmusic.register_keymap("z", function() pmusic.notify("function key") end)
            pmusic.on_song_change(function(track)
                pmusic.notify(track.name .. " @ " .. track.folder)
            end)
            pmusic.on_state_change(function(state) pmusic.notify("state=" .. state) end)
        "##,
        )
        .unwrap();
        let mut engine = Engine::new();
        engine.load_from(&init).unwrap();
        assert_eq!(engine.theme().accent, "#123456");
        assert_eq!(engine.keymap("x").as_deref(), Some("next"));
        engine.call_on_song_change("Song", "/m/song.mp3", "Jazz");
        assert_eq!(engine.pop_notification().as_deref(), Some("Song @ Jazz"));
        engine.call_on_state_change("paused");
        assert_eq!(engine.pop_notification().as_deref(), Some("state=paused"));
        assert!(engine.has_key_function("z"));
        engine.call_key_function("z").unwrap();
        assert_eq!(engine.pop_notification().as_deref(), Some("function key"));
    }

    #[test]
    fn require_uses_plugins_and_theme_paths_and_reload_clears_hooks() {
        let (_dir, init) = lua_fixture();
        let lua_dir = init.parent().unwrap();
        fs::write(lua_dir.join("plugins/sample.lua"), "pmusic.notify('plugin loaded')\npmusic.on_song_change(function(t) pmusic.notify('hook:' .. t.name) end)").unwrap();
        fs::write(
            &init,
            "require('plugins/sample')\npmusic.set_theme({accent='#abcdef'})",
        )
        .unwrap();
        let mut engine = Engine::new();
        engine.load_from(&init).unwrap();
        assert_eq!(engine.pop_notification().as_deref(), Some("plugin loaded"));
        assert_eq!(engine.theme().accent, "#abcdef");
        engine.call_on_song_change("one", "a", "f");
        assert_eq!(engine.pop_notification().as_deref(), Some("hook:one"));

        fs::write(&init, "pmusic.notify('fresh')").unwrap();
        engine.load_from(&init).unwrap();
        engine.call_on_song_change("two", "b", "f");
        assert_eq!(engine.pop_notification().as_deref(), Some("fresh"));
        assert_eq!(engine.theme(), Theme::default());
    }

    #[test]
    fn current_track_remains_live_across_reload() {
        let (_dir, init) = lua_fixture();
        fs::write(&init, "pmusic.notify('loaded')").unwrap();
        let mut engine = Engine::new();
        engine.call_on_song_change("Before", "/before", "Jazz");
        engine.load_from(&init).unwrap();
        let lua = engine.lua.as_ref().unwrap();
        let value: String = lua
            .load(
                "local t=pmusic.current_track(); return t.name .. ':' .. t.path .. ':' .. t.folder",
            )
            .eval()
            .unwrap();
        assert_eq!(value, "Before:/before:Jazz");
    }

    #[test]
    fn bundled_listen_time_plugin_runs() {
        let (_dir, init) = lua_fixture();
        let plugin = init.parent().unwrap().join("plugins/listen-time.lua");
        fs::write(
            &plugin,
            r#"
            pmusic.on_song_change(function(track)
                pmusic.notify("listening " .. track.name)
            end)
        "#,
        )
        .unwrap();
        fs::write(&init, "require('plugins/listen-time')").unwrap();
        let mut engine = Engine::new();
        engine.load_from(&init).unwrap();
        engine.call_on_song_change("Track", "/t", "Folder");
        assert_eq!(
            engine.pop_notification().as_deref(),
            Some("listening Track")
        );
    }

    #[test]
    fn bad_action_notifies_instead_of_registering() {
        let (_dir, init) = lua_fixture();
        fs::write(&init, "pmusic.register_keymap('x', 'nxt')").unwrap();
        let mut engine = Engine::new();
        engine.load_from(&init).unwrap();
        assert_eq!(engine.keymap("x"), None);
        assert!(
            engine
                .pop_notification()
                .unwrap()
                .contains("unknown keymap action")
        );
    }
}
