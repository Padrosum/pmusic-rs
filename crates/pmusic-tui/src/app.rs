//! Uygulama durumu ve davranışı (Go `internal/ui/model.go` karşılığı).
//!
//! Çizimden ve terminalden bağımsız; böylece gezinme, kuyruk, arama ve
//! oynatma akışı birim testleriyle doğrulanabilir. Ses cihazı bulunmayan
//! ortamlarda `App::new_offline` ile aynı mantık çalışır.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use chrono::Local;
use pmusic_audio::{Player, State};
use pmusic_catalog::{Options as CatalogOptions, Overlay as CatalogOverlay};
use pmusic_core::config;
use pmusic_core::library::{self, Folder, Track};
use pmusic_listen::{
    Store as ListenStore, Summary as ListenSummary, Track as ListenTrack,
    default_path as listening_default_path,
};
use pmusic_lua::Engine as LuaEngine;
use pmusic_search::{Downloader, InputKind, ResultItem as OnlineResult, YouTube, classify_input};
use serde::{Deserialize, Serialize};

use crate::command::{self, History, Outcome};
use crate::keys::KeyMap;
use crate::theme::{Styles, Theme};
use crate::ui::{Glyphs, UiPrefs, View, fuzzy_score};
use crate::wake::Waker;

const NOTIFY_TTL: Duration = Duration::from_secs(5);
/// Süresi bilinmeyen parçada bitişi yoklama aralığı.
const UNKNOWN_LENGTH_POLL: Duration = Duration::from_millis(250);
/// Parçanın son saniyesinde bitişi yoklama aralığı; sıradaki parçaya geçişte
/// duyulabilir boşluk kalmasın.
const TRACK_END_POLL: Duration = Duration::from_millis(40);
/// Kütüphane değişikliği bu kadar sessiz kalınca yeniden taranır; indirme ya
/// da kopyalama gibi art arda gelen olaylar tek taramada birleşir.
const RESCAN_DEBOUNCE: Duration = Duration::from_millis(300);

/// Görünür parça listesi. `App` alanlarını ayrı ayrı ödünç alır; böylece liste
/// okunurken künye indeksi değiştirilebilir.
fn visible_tracks<'a>(
    search_input: &str,
    search_results: &'a [Track],
    catalog_view: Option<&'a (String, Vec<Track>)>,
    folders: &'a [Folder],
    folder_idx: usize,
) -> &'a [Track] {
    if !search_input.is_empty() {
        return search_results;
    }
    if let Some((_, tracks)) = catalog_view {
        return tracks;
    }
    folders
        .get(folder_idx)
        .map(|folder| folder.tracks.as_slice())
        .unwrap_or(&[])
}

fn longest_common_prefix(values: &[String]) -> String {
    let Some(first) = values.first() else {
        return String::new();
    };
    let mut end = first.len();
    for value in values.iter().skip(1) {
        end = first
            .char_indices()
            .map(|(index, ch)| (index, ch.len_utf8()))
            .take_while(|(index, len)| {
                index + len <= end
                    && value.get(*index..index + len) == first.get(*index..index + len)
            })
            .map(|(index, len)| index + len)
            .last()
            .unwrap_or(0);
    }
    first[..end].to_string()
}

/// Maskot kareleri (Go `model.go` ile aynı).
pub const MASCOT_PLAYING: [[&str; 3]; 4] = [
    [r"/\_/\", "(^.^)", ">♪ < "],
    [r"/\_/\", "(^o^)", ">♫ < "],
    [r"/\_/\", "(>.~)", ">♪ < "],
    [r"/\_/\", "(^-^)", ">♫ < "],
];
pub const MASCOT_PAUSED: [&str; 3] = [r"/\_/\", "(-_-)", "~♩~ "];
pub const MASCOT_STOPPED: [&str; 3] = [r"/\_/\", "(z.z)", " zzz"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Folders,
    Tracks,
}

/// `:help` görünümünün durumu: komut filtresi ve kaydırma.
#[derive(Clone, Debug, Default)]
pub struct CommandHelp {
    pub filter: Option<String>,
    pub scroll: usize,
}

#[derive(Clone, Debug)]
struct Notification {
    text: String,
    until: Instant,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct EnabledStoreItems {
    #[serde(default)]
    plugins: Vec<String>,
    #[serde(default)]
    themes: Vec<String>,
}

/// Arka planda süren tek mağaza indirmesi.
struct StoreJob {
    kind: &'static str,
    name: &'static str,
    cancel: Arc<AtomicBool>,
    rx: Receiver<Result<PathBuf, String>>,
}

const STORE_KINDS: [&str; 3] = ["plugin", "theme", "catalog"];

#[derive(Clone, Debug)]
pub struct StatsView {
    pub title: String,
    pub lines: Vec<String>,
    /// `all`, `week` ya da `today`; sanatçı görünümünde de dönem seçilebilir.
    pub period: String,
    pub artist: Option<String>,
}

enum OnlineJobResult {
    Search {
        generation: u64,
        result: Result<Vec<OnlineResult>, String>,
    },
    Download {
        generation: u64,
        title: String,
        result: Result<(), String>,
    },
}

/// Kütüphane üzerinde bulanık arama: parça adı, klasör adı ve (varsa)
/// katalog metni. Sonuçlar en iyi eşleşmeden başlayarak sıralanır; eşit
/// puanlılar kütüphane sırasını korur.
///
/// Her klasör bir kez gezilir: büyük kütüphanede her tuş vuruşunda çalıştığı
/// için parça başına iş sabit tutulur.
pub fn search_tracks(
    folders: &[Folder],
    catalog: Option<&CatalogOverlay>,
    query: &str,
) -> Vec<Track> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(i32, &Track)> = Vec::new();
    let mut combined = String::new();
    for folder in folders {
        for track in &folder.tracks {
            let mut best = fuzzy_score(query, &track.name);
            if best.is_none() {
                combined.clear();
                combined.push_str(&folder.name);
                combined.push(' ');
                combined.push_str(&track.name);
                best = fuzzy_score(query, &combined).map(|score| score - 4);
            }
            if best.is_none()
                && let Some(catalog) = catalog
            {
                best = fuzzy_score(query, &catalog.search_text(&track.path)).map(|score| score - 8);
            }
            if let Some(score) = best {
                scored.push((score, track));
            }
        }
    }
    scored.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    scored.into_iter().map(|(_, track)| track.clone()).collect()
}

/// Katalogsuz bulanık arama (geriye uyum için korunan giriş noktası).
pub fn filter_tracks(folders: &[Folder], query: &str) -> Vec<Track> {
    search_tracks(folders, None, &query.to_lowercase())
}

pub struct App {
    pub root_dir: PathBuf,
    /// Parça içeren klasörlerin düz listesi (Go `folders`). Tarama ağacı
    /// kopyalanmadan buraya taşınır; `children` alanları boştur.
    pub folders: Vec<Folder>,
    pub focused: Panel,
    pub folder_idx: usize,
    pub left_cursor: usize,
    pub track_idx: usize,

    player: Option<Player>,
    pub lua_engine: Option<LuaEngine>,
    pub listening: Option<ListenStore>,
    pub catalog: Option<CatalogOverlay>,
    pub catalog_view: Option<(String, Vec<Track>)>,
    previous_state: State,
    last_listen_tick: Option<Instant>,
    pub now_playing: Option<Track>,
    pub now_meta: pmusic_core::Meta,
    pub now_folder: usize,
    pub now_track: usize,
    pub loop_enabled: bool,
    pub volume: f32,

    pub queue: Vec<Track>,
    pub show_queue: bool,
    pub queue_cursor: usize,

    pub show_help: bool,
    /// `:` komut satırı ve yardım görünümü.
    pub command_active: bool,
    pub command_input: String,
    pub command_history: History,
    pub command_help: Option<CommandHelp>,
    muted_volume: Option<f32>,
    /// Liste kaydırma durumları; çizim ve fare isabet testi paylaşır.
    pub folder_state: ratatui::widgets::ListState,
    pub track_state: ratatui::widgets::ListState,
    pub queue_state: ratatui::widgets::ListState,
    pub search_active: bool,
    pub search_input: String,
    search_query: String,
    search_results: Vec<Track>,
    pub online_search_active: bool,
    pub online_query: String,
    pub online_results: Vec<OnlineResult>,
    pub online_cursor: usize,
    pub online_selected: Option<OnlineResult>,
    pub download_after_search: bool,
    pub online_folder: Option<PathBuf>,
    pub online_state: String,
    pub online_busy: bool,
    online_generation: u64,
    online_cancel: Option<Arc<AtomicBool>>,
    online_tx: mpsc::Sender<OnlineJobResult>,
    online_rx: Receiver<OnlineJobResult>,
    online_binary: PathBuf,
    pub show_cover: bool,
    pub cover_lines: Vec<String>,
    pub cover_source: Option<String>,
    pub show_blackjack: bool,
    #[cfg(feature = "games")]
    pub blackjack: Option<crate::blackjack::Game>,
    pub show_store: bool,
    pub store_category: usize,
    pub store_cursor: usize,
    store_enabled: EnabledStoreItems,
    /// Mağaza dosyalarının kökü (`~/.config/pmusic`); testlerde geçici dizin.
    pub store_dir: Option<PathBuf>,
    /// İndirme manifesti; testler ağsız bir adrese yönlendirir.
    pub store_manifest: pmusic_catalog::Manifest,
    store_job: Option<StoreJob>,
    pub stats_view: Option<StatsView>,
    pub stats_scroll: usize,

    /// Arka planda toplanan etiket/süre bilgisi.
    pub probe: crate::probe::ProbeIndex,
    /// Geniş yerleşimde albüm paneli kapağı.
    pub artwork: crate::artwork::Artwork,
    /// Çizimin albüm paneli için önerdiği kapak boyutu.
    pub art_target: Option<(u16, u16)>,

    pub mascot_frame: usize,
    /// Maskot karesinin son ilerlediği oynatma saniyesi.
    mascot_second: Option<u64>,
    /// Künyesi tamamen kuyruğa alınmış görünür liste (adres, uzunluk);
    /// liste değişmedikçe her olayda yeniden taranmaz.
    meta_view_key: Option<(usize, usize)>,
    /// Arka plan işlerinin olay döngüsünü uyandırdığı tutamaç.
    waker: Waker,
    pub should_quit: bool,
    pub theme: Theme,
    pub styles: Styles,
    /// `ui.json` tercihleri; dosya okunamadıysa yol `None` kalır ve bozuk
    /// dosya ezilmez.
    pub prefs: UiPrefs,
    prefs_path: Option<PathBuf>,
    pub keymap: KeyMap,
    pub glyphs: Glyphs,
    /// Yardım ekranındaki arama metni ve kaydırma.
    pub help_filter: String,
    pub help_scroll: usize,

    notification: Option<Notification>,
    watcher: Option<crate::watch::LibraryWatcher>,
    /// Masaüstü medya kontrolleri; açıkken ekran engellemesini de taşır.
    mpris: Option<crate::mpris::Mpris>,
    /// D-Bus ScreenSaver yoksa `systemd-inhibit` yedeğine geçilir.
    dbus_inhibit_failed: bool,
    /// Her başlayan parçada artar (MPRIS `trackid`).
    track_serial: u64,
    /// Oynatıcı önceden yüklenen bu parçaya boşluksuz geçti; `start_playback`
    /// onu yeniden açmaz.
    gapless_pending: Option<PathBuf>,
    /// Önden yüklenemeyen parça; aynı parça her tikte yeniden denenmez.
    preload_failed: Option<PathBuf>,
    /// Bekleyen yeniden taramanın zamanı (debounce).
    rescan_at: Option<Instant>,
    inhibitor: crate::inhibit::Inhibitor,
    /// Kuyruk kalıcılığı hedefi; `None` ise diske dokunulmaz (testler).
    queue_path: Option<PathBuf>,
}

impl App {
    /// Gerçek uygulama: kütüphaneyi tarar, ses cihazını açar, kuyruğu yükler.
    pub fn new(root_dir: impl AsRef<Path>) -> anyhow::Result<Self> {
        let mut app = Self::new_offline(root_dir)?;
        if std::env::var_os("PMUSIC_NO_META_CACHE").is_none() {
            app.probe
                .set_cache_dir(pmusic_core::meta_cache::default_dir());
        }
        app.start_watcher();
        if std::env::var_os("PMUSIC_NO_MPRIS").is_none() {
            app.mpris = crate::mpris::Mpris::start(app.waker.clone());
        }
        app.store_dir = config::app_dir();
        app.queue_path = config::queue_path();
        app.load_saved_queue();
        app.reload_catalog();
        let mut lua = LuaEngine::new();
        lua.set_music_dir(app.root_dir.to_string_lossy().to_string());
        if let Err(err) = lua.load() {
            app.notify(format!("lua: {err}"));
        }
        app.theme = lua.theme().into();
        app.lua_engine = Some(lua);
        let prefs_path = UiPrefs::default_path();
        match UiPrefs::load(prefs_path.as_ref()) {
            Ok(prefs) => {
                app.prefs = prefs;
                app.prefs_path = prefs_path;
            }
            Err(err) => app.notify(format!(
                "ui.json okunamadı ({err}); varsayılanlar kullanılıyor, dosya değiştirilmedi"
            )),
        }
        let (keymap, key_errors) = KeyMap::new(&app.prefs.keys);
        app.keymap = keymap;
        if let Some(error) = key_errors.first() {
            app.notify(format!("ui.json keys: {error}"));
        }
        app.apply_style_prefs();
        match listening_default_path() {
            Ok(path) => match ListenStore::load(&path) {
                Ok(store) => app.listening = Some(store),
                Err(err) => app.notify(format!("listening stats: {err}")),
            },
            Err(err) => app.notify(format!("listening stats: {err}")),
        }
        match History::load(History::default_path()) {
            Ok(history) => app.command_history = history,
            Err(err) => app.notify(format!("history: {err}")),
        }
        match Player::with_options(app.prefs.audio_options()) {
            Ok(player) => {
                app.player = Some(player);
                app.player_set_volume(app.volume);
            }
            Err(err) => app.notify(format!("audio: {err}")),
        }
        Ok(app)
    }

    /// Ses cihazı olmadan kurulum (testler ve başsız ortamlar).
    pub fn new_offline(root_dir: impl AsRef<Path>) -> anyhow::Result<Self> {
        let root_dir = root_dir.as_ref().to_path_buf();
        let folders = library::into_flat(library::scan(&root_dir)?);
        let theme = Theme::default();
        let (online_tx, online_rx) = mpsc::channel();

        let mut app = Self {
            root_dir,
            folders,
            focused: Panel::Folders,
            folder_idx: 0,
            left_cursor: 0,
            track_idx: 0,
            player: None,
            lua_engine: None,
            listening: None,
            catalog: None,
            catalog_view: None,
            previous_state: State::Stopped,
            last_listen_tick: None,
            now_playing: None,
            now_meta: pmusic_core::Meta::default(),
            now_folder: 0,
            now_track: 0,
            loop_enabled: false,
            volume: 1.0,
            queue: Vec::new(),
            show_queue: false,
            queue_cursor: 0,
            show_help: false,
            command_active: false,
            command_input: String::new(),
            command_history: History::default(),
            command_help: None,
            muted_volume: None,
            folder_state: ratatui::widgets::ListState::default(),
            track_state: ratatui::widgets::ListState::default(),
            queue_state: ratatui::widgets::ListState::default(),
            search_active: false,
            search_input: String::new(),
            search_query: String::new(),
            search_results: Vec::new(),
            online_search_active: false,
            online_query: String::new(),
            online_results: Vec::new(),
            online_cursor: 0,
            online_selected: None,
            download_after_search: false,
            online_folder: None,
            online_state: String::new(),
            online_busy: false,
            online_generation: 0,
            online_cancel: None,
            online_tx,
            online_rx,
            online_binary: PathBuf::from("yt-dlp"),
            show_cover: false,
            cover_lines: Vec::new(),
            cover_source: None,
            show_blackjack: false,
            #[cfg(feature = "games")]
            blackjack: None,
            show_store: false,
            store_category: 0,
            store_cursor: 0,
            store_enabled: EnabledStoreItems::default(),
            store_dir: None,
            store_manifest: pmusic_catalog::store::default_manifest(),
            store_job: None,
            stats_view: None,
            stats_scroll: 0,
            probe: crate::probe::ProbeIndex::default(),
            artwork: crate::artwork::Artwork::default(),
            art_target: None,
            mascot_frame: 0,
            mascot_second: None,
            meta_view_key: None,
            waker: Waker::default(),
            should_quit: false,
            styles: Styles::from_theme(&theme),
            theme,
            prefs: UiPrefs::default(),
            prefs_path: None,
            keymap: KeyMap::default(),
            glyphs: if UiPrefs::ascii_forced() {
                Glyphs::ASCII
            } else {
                Glyphs::UNICODE
            },
            help_filter: String::new(),
            help_scroll: 0,
            notification: None,
            watcher: None,
            mpris: None,
            dbus_inhibit_failed: false,
            track_serial: 0,
            gapless_pending: None,
            preload_failed: None,
            rescan_at: None,
            inhibitor: crate::inhibit::Inhibitor::new(),
            queue_path: None,
        };
        app.probe.set_waker(app.waker.clone());
        app.artwork.set_waker(app.waker.clone());
        Ok(app)
    }

    /// Olay döngüsünün kanalını takmak için arka plan işlerinin tutamacı.
    pub fn waker(&self) -> &Waker {
        &self.waker
    }

    /// Kuyruk kalıcılığını açar (gerçek kullanım) veya kapatır (test).
    pub fn set_queue_path(&mut self, path: Option<PathBuf>) {
        self.queue_path = path;
    }

    /// Kalıcı kuyruğu diskten yükler; yol yoksa hiçbir şey yapmaz.
    pub fn load_saved_queue(&mut self) {
        let Some(path) = self.queue_path.clone() else {
            return;
        };
        match pmusic_core::persistence::load_json(&path) {
            Ok(Some(queue)) => self.queue = queue,
            Ok(None) => {}
            Err(err) => self.notify(format!("queue: {err}")),
        }
    }

    pub fn state(&self) -> State {
        self.player
            .as_ref()
            .map(Player::state)
            .unwrap_or(State::Stopped)
    }

    pub fn track_count(&self) -> usize {
        self.folders.iter().map(|folder| folder.tracks.len()).sum()
    }

    /// Geçerli parça listesi: arama açıkken sonuçlar, değilse seçili klasör.
    pub fn current_tracks(&self) -> &[Track] {
        visible_tracks(
            &self.search_input,
            &self.search_results,
            self.catalog_view.as_ref(),
            &self.folders,
            self.folder_idx,
        )
    }

    pub fn selected_track(&self) -> Option<Track> {
        self.current_tracks().get(self.track_idx).cloned()
    }

    /// Seçili görünümün adı: klasör, playlist ya da arama.
    pub fn view_title(&self) -> String {
        if self.search_active {
            return if self.search_input.is_empty() {
                "arama".to_string()
            } else {
                format!("arama · {}", self.search_input)
            };
        }
        if let Some((name, _)) = self.catalog_view.as_ref() {
            return name.clone();
        }
        self.folders
            .get(self.folder_idx)
            .map(|folder| folder.name.clone())
            .unwrap_or_default()
    }

    /// Başlık çubuğundaki kırıntı yolu.
    pub fn breadcrumb(&self) -> String {
        if self.search_active {
            return "search".to_string();
        }
        if self.catalog_view.is_some() {
            return format!("playlists / {}", self.view_title());
        }
        let title = self.view_title();
        if title.is_empty() {
            "library".to_string()
        } else {
            format!("library / {title}")
        }
    }

    /// Arka plan taramasının bu dosya için bulduğu bilgi.
    pub fn track_info(&self, path: &Path) -> Option<&pmusic_core::TrackInfo> {
        self.probe.get(path)
    }

    pub fn move_up(&mut self) {
        match self.focused {
            Panel::Folders => {
                self.left_cursor = self.left_cursor.saturating_sub(1);
                self.select_left_cursor();
            }
            Panel::Tracks => self.track_idx = self.track_idx.saturating_sub(1),
        }
        self.clamp_selection();
    }

    pub fn move_down(&mut self) {
        match self.focused {
            Panel::Folders => {
                if self.left_cursor + 1 < self.left_len() {
                    self.left_cursor += 1;
                    self.select_left_cursor();
                }
            }
            Panel::Tracks => {
                if self.track_idx + 1 < self.current_tracks().len() {
                    self.track_idx += 1;
                }
            }
        }
        self.clamp_selection();
    }

    fn clamp_selection(&mut self) {
        self.left_cursor = self.left_cursor.min(self.left_len().saturating_sub(1));
        if self.folder_idx >= self.folders.len() {
            self.folder_idx = self.folders.len().saturating_sub(1);
        }
        let len = self.current_tracks().len();
        if self.track_idx >= len {
            self.track_idx = len.saturating_sub(1);
        }
    }

    pub(crate) fn left_len(&self) -> usize {
        self.folders.len() + self.playlist_names().len()
    }

    pub(crate) fn select_left_cursor(&mut self) {
        if self.left_cursor < self.folders.len() {
            self.folder_idx = self.left_cursor;
            self.clear_catalog_view();
        } else if let Some(name) = self
            .playlist_names()
            .get(self.left_cursor - self.folders.len())
            .cloned()
            && let Some(playlist) = self
                .catalog
                .as_ref()
                .and_then(|catalog| catalog.playlist(&name))
                .cloned()
        {
            self.meta_view_key = None;
            self.catalog_view = Some((playlist.name, playlist.tracks));
        }
        self.track_idx = 0;
    }

    pub fn focus_folders(&mut self) {
        self.focused = Panel::Folders;
    }

    pub fn focus_tracks(&mut self) {
        self.focused = Panel::Tracks;
    }

    pub fn toggle_focus(&mut self) {
        self.focused = match self.focused {
            Panel::Folders => Panel::Tracks,
            Panel::Tracks => Panel::Folders,
        };
    }

    /// Enter: parça panelindeyse çalar, klasör panelindeyse odağı kaydırır.
    pub fn activate(&mut self) {
        if self.focused == Panel::Folders {
            self.focus_tracks();
        } else {
            self.play_selected();
        }
    }

    pub fn locate_track(&self, path: &Path) -> Option<(usize, usize)> {
        self.folders.iter().enumerate().find_map(|(fi, folder)| {
            folder
                .tracks
                .iter()
                .position(|track| track.path == path)
                .map(|ti| (fi, ti))
        })
    }

    pub fn play_selected(&mut self) {
        let Some(track) = self.selected_track() else {
            return;
        };
        let (fi, ti) = self
            .locate_track(&track.path)
            .unwrap_or((self.folder_idx, self.track_idx));
        self.start_playback(track, fi, ti);
    }

    pub fn play_next(&mut self) {
        let (mut fi, mut ti) = match self.now_playing {
            Some(_) => (self.now_folder, self.now_track + 1),
            None => (self.folder_idx, self.track_idx),
        };
        if let Some(folder) = self.folders.get(fi)
            && ti >= folder.tracks.len()
        {
            fi += 1;
            ti = 0;
        }
        self.play_at(fi, ti);
    }

    pub fn play_prev(&mut self) {
        let (mut fi, mut ti): (isize, isize) = match self.now_playing {
            Some(_) => (self.now_folder as isize, self.now_track as isize - 1),
            None => (self.folder_idx as isize, self.track_idx as isize),
        };
        if ti < 0 {
            fi -= 1;
            if fi < 0 {
                fi = 0;
                ti = 0;
            } else {
                ti = self
                    .folders
                    .get(fi as usize)
                    .map(|folder| folder.tracks.len())
                    .unwrap_or(0) as isize
                    - 1;
            }
        }
        if fi < 0 || ti < 0 {
            return;
        }
        self.play_at(fi as usize, ti as usize);
    }

    fn play_at(&mut self, fi: usize, ti: usize) {
        let Some(track) = self
            .folders
            .get(fi)
            .and_then(|folder| folder.tracks.get(ti))
            .cloned()
        else {
            return;
        };
        self.start_playback(track, fi, ti);
    }

    pub fn replay_current(&mut self) {
        let Some(track) = self.now_playing.clone() else {
            return;
        };
        let (fi, ti) = self
            .locate_track(&track.path)
            .unwrap_or((self.now_folder, self.now_track));
        self.start_playback(track, fi, ti);
    }

    fn start_playback(&mut self, track: Track, fi: usize, ti: usize) {
        let already_playing = self
            .gapless_pending
            .take_if(|path| *path == track.path)
            .is_some();
        let started = match self.player.as_mut() {
            Some(_) if already_playing => true,
            Some(player) => match player.play(&track.path) {
                Ok(()) => true,
                Err(err) => {
                    self.notify(format!("Could not play {}: {err}", track.name));
                    false
                }
            },
            // Cihazsız ortamda da seçim ve kuyruk mantığı çalışsın.
            None => true,
        };
        if !started {
            return;
        }
        self.now_folder = fi;
        self.now_track = ti;
        self.track_serial += 1;
        self.now_playing = Some(track.clone());
        let metadata = pmusic_core::meta::read(&track.path);
        self.now_meta = metadata.clone();
        let folder = self
            .folders
            .get(fi)
            .map(|item| item.name.clone())
            .unwrap_or_default();
        if let Some(lua) = self.lua_engine.as_mut() {
            lua.call_on_song_change(&track.name, &track.path.to_string_lossy(), &folder);
        }
        if let Some(stats) = self.listening.as_mut() {
            stats.restart(
                ListenTrack {
                    path: track.path.to_string_lossy().to_string(),
                    name: track.name,
                    artist: metadata.artist,
                    album: metadata.album,
                },
                Local::now(),
            );
        }
        self.last_listen_tick = Some(Instant::now());
    }

    pub fn toggle_pause(&mut self) {
        if let Some(player) = self.player.as_mut() {
            player.toggle_pause();
        }
    }

    pub fn toggle_loop(&mut self) {
        self.loop_enabled = !self.loop_enabled;
    }

    fn player_set_volume(&mut self, value: f32) {
        self.volume = value.clamp(0.0, 1.0);
        if let Some(player) = self.player.as_mut() {
            player.set_volume(self.volume);
        }
    }

    pub fn volume_up(&mut self) {
        self.player_set_volume(self.volume + 0.1);
    }

    pub fn volume_down(&mut self) {
        self.player_set_volume(self.volume - 0.1);
    }

    pub fn seek(&mut self, seconds: u64, backward: bool) {
        if let Some(player) = self.player.as_mut() {
            player.seek(Duration::from_secs(seconds), backward);
        }
    }

    pub fn seek_to(&mut self, position: Duration) -> bool {
        self.player
            .as_mut()
            .map(|player| player.seek_to(position))
            .unwrap_or(false)
    }

    pub fn progress(&self) -> (f32, Duration, Duration) {
        self.player
            .as_ref()
            .map(Player::progress)
            .unwrap_or((0.0, Duration::ZERO, Duration::ZERO))
    }

    /// Her tikte çağrılır: animasyon, bildirim süresi, parça bitişi.
    pub fn tick(&mut self) {
        // Maskot oynatma saniyesiyle ilerler: ekran saniyede bir kez değişir,
        // ayrı bir animasyon uyanması gerekmez.
        if self.state() == State::Playing {
            let second = self.progress().1.as_secs();
            if self.mascot_second != Some(second) {
                if self.mascot_second.is_some() {
                    self.mascot_frame = (self.mascot_frame + 1) % MASCOT_PLAYING.len();
                }
                self.mascot_second = Some(second);
            }
        } else {
            self.mascot_second = None;
        }
        self.probe.poll();
        self.artwork.poll();
        self.poll_store_job();
        self.poll_mpris();
        if let Some(lua) = self.lua_engine.as_mut()
            && let Some(message) = lua.pop_notification()
        {
            self.notify(message);
        }
        let mut online_results = Vec::new();
        while let Ok(result) = self.online_rx.try_recv() {
            online_results.push(result);
        }
        for result in online_results {
            match result {
                OnlineJobResult::Search { generation, result }
                    if generation == self.online_generation =>
                {
                    self.online_busy = false;
                    self.online_cancel = None;
                    match result {
                        Ok(results) => {
                            self.online_results = results;
                            self.online_cursor = 0;
                            self.online_selected = None;
                            self.online_state = format!("{} results", self.online_results.len());
                        }
                        Err(err) => self.online_state = err,
                    }
                }
                OnlineJobResult::Download {
                    generation,
                    title,
                    result,
                } if generation == self.online_generation => {
                    self.online_busy = false;
                    self.online_cancel = None;
                    match result {
                        Ok(()) => {
                            self.online_state = format!("downloaded: {title}");
                            self.rescan();
                        }
                        Err(err) => self.online_state = err,
                    }
                }
                _ => {}
            }
        }
        let (changed, watch_errors) = self
            .watcher
            .as_ref()
            .map(crate::watch::LibraryWatcher::drain)
            .unwrap_or_default();
        for error in watch_errors {
            self.notify(format!("library watcher: {error}"));
        }
        if changed {
            self.rescan_at = Some(Instant::now() + RESCAN_DEBOUNCE);
        }
        if self.rescan_at.is_some_and(|at| Instant::now() >= at) {
            self.rescan_at = None;
            self.rescan();
        }
        let state = self.state();
        if state != self.previous_state {
            let state_name = match state {
                State::Playing => "playing",
                State::Paused => "paused",
                State::Stopped => "stopped",
            };
            if let Some(lua) = self.lua_engine.as_mut() {
                lua.call_on_state_change(state_name);
            }
            match state {
                State::Playing => self.set_screen_inhibit(true),
                State::Paused | State::Stopped => self.set_screen_inhibit(false),
            }
        }
        let now = Local::now();
        if state == State::Playing
            && self.previous_state == State::Playing
            && let Some(last) = self.last_listen_tick
            && let Some(stats) = self.listening.as_mut()
        {
            stats.listen(
                chrono::Duration::from_std(last.elapsed()).unwrap_or_default(),
                now,
            );
        }
        if let Some(stats) = self.listening.as_mut()
            && stats.should_save(now)
            && let Err(err) = stats.save()
        {
            self.notify(format!("listening stats: {err}"));
        }
        self.previous_state = state;
        self.last_listen_tick = Some(Instant::now());
        if let Some(notification) = &self.notification
            && Instant::now() > notification.until
        {
            self.notification = None;
        }

        // Görünür listedeki ve çalan parçanın künyesi arka planda toplanır.
        // Liste değişmedikçe yeniden taranmaz: büyük klasörlerde her tuşta
        // tüm yolları kopyalayıp karıştırmak düşük donanımda hissedilir.
        let tracks = visible_tracks(
            &self.search_input,
            &self.search_results,
            self.catalog_view.as_ref(),
            &self.folders,
            self.folder_idx,
        );
        let view_key = (tracks.as_ptr() as usize, tracks.len());
        if self.meta_view_key != Some(view_key) {
            let covered = self.probe.ensure(tracks.iter().map(|track| &track.path));
            self.meta_view_key = covered.then_some(view_key);
        }
        if let Some(track) = self.now_playing.as_ref() {
            self.probe.ensure(std::iter::once(&track.path));
        }

        // Geniş yerleşim kapak istediyse yalnız o boyutu hazırla.
        let art_task = self.art_target.and_then(|(width, height)| {
            self.now_playing
                .as_ref()
                .map(|track| (track.path.clone(), width, height))
        });
        if let Some((path, width, height)) = art_task {
            self.artwork.request(&path, width, height);
        }

        let end = self
            .player
            .as_mut()
            .map(Player::poll_end)
            .unwrap_or(pmusic_audio::TrackEnd::None);
        match end {
            pmusic_audio::TrackEnd::None => self.preload_next(),
            pmusic_audio::TrackEnd::Finished => self.on_track_finished(),
            pmusic_audio::TrackEnd::Advanced(path) => {
                self.gapless_pending = Some(path);
                self.on_track_finished();
                // Önden yüklenen parça artık sıradaki değilse (kuyruk ya da
                // tekrar değişti) ve başka parça da başlamadıysa sustur.
                if self.gapless_pending.take().is_some()
                    && let Some(player) = self.player.as_mut()
                    && self.now_playing.as_ref().map(|track| &track.path)
                        != player.current_path().map(Path::to_path_buf).as_ref()
                {
                    player.stop();
                }
            }
        }

        // Boşta kalan ses cihazını kapat; açık akış hiçbir şey çalmasa da ses
        // sunucusunu saniyede yüzlerce kez uyandırır.
        if let Some(player) = self.player.as_mut() {
            player.release_idle_device(Instant::now());
        }
        self.publish_mpris();
    }

    /// Go gibi D-Bus ScreenSaver engellemesi; hizmet yoksa `systemd-inhibit`.
    fn set_screen_inhibit(&mut self, on: bool) {
        if let Some(mpris) = self.mpris.as_ref()
            && !self.dbus_inhibit_failed
        {
            mpris.set_inhibit(on);
            return;
        }
        if on {
            if let Err(err) = self.inhibitor.inhibit() {
                self.notify(format!("screen inhibit: {err}"));
            }
        } else {
            self.inhibitor.uninhibit();
        }
    }

    /// Medya tuşlarından gelen istekleri uygular.
    fn poll_mpris(&mut self) {
        let Some(mpris) = self.mpris.as_ref() else {
            return;
        };
        for event in mpris.drain() {
            match event {
                crate::mpris::BusEvent::Command(command) => self.apply_media_command(command),
                crate::mpris::BusEvent::Unavailable(_) => {
                    // Oturum veri yolu yok (ör. TTY): sessizce kapat.
                    self.mpris = None;
                    if self.state() == State::Playing {
                        self.set_screen_inhibit(true);
                    }
                    return;
                }
                crate::mpris::BusEvent::InhibitFailed(_) => {
                    self.dbus_inhibit_failed = true;
                    if self.state() == State::Playing {
                        self.set_screen_inhibit(true);
                    }
                }
            }
        }
    }

    pub fn apply_media_command(&mut self, command: crate::mpris::Command) {
        use crate::mpris::Command;
        match command {
            Command::PlayPause | Command::Play | Command::Pause => {
                let state = self.state();
                let wanted = match command {
                    Command::Play => state != State::Playing,
                    Command::Pause => state == State::Playing,
                    _ => true,
                };
                if !wanted {
                    return;
                }
                if state == State::Stopped || self.now_playing.is_none() {
                    if command != Command::Pause {
                        self.play_selected();
                    }
                } else {
                    self.toggle_pause();
                }
            }
            Command::Stop => {
                if let Some(player) = self.player.as_mut() {
                    player.stop();
                }
            }
            Command::Next => self.play_next(),
            Command::Previous => self.play_prev(),
            Command::SeekBy(offset) => {
                let seconds = offset.unsigned_abs().div_ceil(1_000_000);
                self.seek(seconds, offset < 0);
            }
            Command::SetPosition(position) => {
                self.seek_to(Duration::from_micros(position.max(0) as u64));
            }
            Command::Volume(volume) => self.player_set_volume(volume as f32),
            Command::Quit => self.shutdown(),
        }
    }

    /// Masaüstüne görünen durumu yayımlar; değişmeyen özellik mesaj üretmez.
    fn publish_mpris(&mut self) {
        if self.mpris.is_none() {
            return;
        }
        let status = match self.state() {
            State::Playing => crate::mpris::Status::Playing,
            State::Paused => crate::mpris::Status::Paused,
            State::Stopped => crate::mpris::Status::Stopped,
        };
        let (_, position, total) = self.progress();
        let mut snapshot = crate::mpris::Snapshot {
            status,
            volume: f64::from(self.volume),
            ..Default::default()
        };
        if let Some(track) = self.now_playing.as_ref()
            && status != crate::mpris::Status::Stopped
        {
            snapshot.track_id = self.track_serial;
            snapshot.path = track.path.to_string_lossy().into_owned();
            snapshot.title = if self.now_meta.title.is_empty() {
                track.name.clone()
            } else {
                self.now_meta.title.clone()
            };
            snapshot.artist = self.now_meta.artist.clone();
            snapshot.album = self.now_meta.album.clone();
            snapshot.length = (!total.is_zero()).then_some(total);
            snapshot.position = position;
        }
        if let Some(mpris) = self.mpris.as_mut() {
            mpris.publish(snapshot);
        }
    }

    /// Bitişe [`pmusic_audio::PRELOAD_LEAD`] kala sıradaki parçayı aynı akışa
    /// ekler. Çalarken tik zaten saniyede bir çalışır; ek uyanma gerekmez.
    fn preload_next(&mut self) {
        if !self.prefs.gapless || self.state() != State::Playing {
            return;
        }
        let (_, elapsed, total) = self.progress();
        if total.is_zero() || total.saturating_sub(elapsed) > pmusic_audio::PRELOAD_LEAD {
            return;
        }
        if self
            .player
            .as_ref()
            .is_none_or(|player| player.preloaded().is_some())
        {
            return;
        }
        let Some(next) = self.peek_next() else {
            return;
        };
        if self.preload_failed.as_ref() == Some(&next) {
            return;
        }
        if let Some(player) = self.player.as_mut()
            && player.preload(&next).is_err()
        {
            // Bozuk dosya: normal geçiş hata iletisini gösterecek.
            self.preload_failed = Some(next);
        }
    }

    /// `on_track_finished`'in seçeceği parça; durumu değiştirmez.
    pub fn peek_next(&self) -> Option<PathBuf> {
        let current = self.now_playing.as_ref()?;
        if self.loop_enabled {
            return Some(current.path.clone());
        }
        if let Some(track) = self.queue.first() {
            return Some(track.path.clone());
        }
        let (mut fi, mut ti) = (self.now_folder, self.now_track + 1);
        if let Some(folder) = self.folders.get(fi)
            && ti >= folder.tracks.len()
        {
            fi += 1;
            ti = 0;
        }
        self.folders
            .get(fi)
            .and_then(|folder| folder.tracks.get(ti))
            .map(|track| track.path.clone())
    }

    /// Parça kendiliğinden bitti: tekrar, kuyruk ya da sıradaki parça.
    pub fn on_track_finished(&mut self) {
        if self.now_playing.is_none() {
            return;
        }
        if let (Some(stats), Some(track)) = (self.listening.as_mut(), self.now_playing.as_ref()) {
            stats.finish_path(&track.path.to_string_lossy(), true, Local::now());
        }
        if self.loop_enabled {
            self.replay_current();
            return;
        }
        if self.play_from_queue() {
            return;
        }
        let before = self.now_playing.clone();
        self.play_next();
        if self.now_playing == before {
            // Listenin sonu: durum çubuğunu temizle.
            self.now_playing = None;
            self.now_meta = pmusic_core::Meta::default();
        }
    }

    /// Bir sonraki zamanlı uyanma: ekranda görünen saniye değişimi, parça
    /// sonu, bildirim süresi ya da boştaki cihazın kapanışı. Hiçbiri yoksa
    /// `None`; döngü yalnız olay gelince uyanır.
    pub fn next_wake(&self, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut consider = |at: Instant| {
            next = Some(next.map_or(at, |current| current.min(at)));
        };
        if let Some(notification) = &self.notification {
            consider(notification.until);
        }
        if let Some(at) = self.player.as_ref().and_then(Player::idle_release_at) {
            consider(at);
        }
        if let Some(at) = self.rescan_at {
            consider(at);
        }
        if self.state() == State::Playing {
            let (_, elapsed, total) = self.progress();
            let to_next_second = Duration::from_secs(1)
                .saturating_sub(Duration::from_nanos(u64::from(elapsed.subsec_nanos())))
                + Duration::from_millis(5);
            let wait = if total.is_zero() {
                UNKNOWN_LENGTH_POLL
            } else if total.saturating_sub(elapsed) <= Duration::from_secs(1) {
                TRACK_END_POLL
            } else {
                to_next_second
            };
            consider(now + wait);
        }
        next
    }

    pub fn notification(&self) -> Option<&str> {
        self.notification
            .as_ref()
            .filter(|notification| Instant::now() <= notification.until)
            .map(|notification| notification.text.as_str())
    }

    /// Önizleme için gerçek oynatıcı takar.
    #[cfg(test)]
    pub fn set_player_for_test(&mut self, player: Player) {
        self.player = Some(player);
    }

    /// Test ve önizleme için bildirimi kaldırır.
    #[cfg(test)]
    pub fn clear_notification(&mut self) {
        self.notification = None;
    }

    pub fn notify(&mut self, text: impl Into<String>) {
        self.notification = Some(Notification {
            text: text.into(),
            until: Instant::now() + NOTIFY_TTL,
        });
    }

    // ---- Arama ----

    pub fn open_search(&mut self) {
        self.search_active = true;
        self.search_input.clear();
        self.search_results.clear();
        self.search_query.clear();
        self.track_idx = 0;
    }

    /// `Enter`: yazmayı bitirir; süzülmüş liste kalır ve odak parçalara
    /// geçer (Go sürümündeki gibi). Boş aramada kutuyu kapatır.
    pub fn commit_search(&mut self) {
        if self.search_input.is_empty() {
            self.close_search();
            return;
        }
        self.search_active = false;
        self.focus_tracks();
    }

    /// Kutu kapalı ama liste hâlâ aramayla süzülü.
    pub fn search_filter_active(&self) -> bool {
        !self.search_active && !self.search_input.is_empty()
    }

    pub fn close_search(&mut self) {
        self.search_active = false;
        self.search_input.clear();
        self.search_results.clear();
        self.search_query.clear();
        self.clamp_selection();
    }

    pub fn search_push(&mut self, ch: char) {
        self.search_input.push(ch);
        self.refresh_search();
    }

    pub fn search_pop(&mut self) {
        self.search_input.pop();
        self.refresh_search();
    }

    pub fn set_search_input(&mut self, value: impl Into<String>) {
        self.search_input = value.into();
        self.refresh_search();
    }

    pub fn open_online_search(&mut self, query: impl Into<String>, download: bool) {
        self.open_online_search_in_folder(query, download, None);
    }

    pub fn set_online_binary(&mut self, binary: impl Into<PathBuf>) {
        self.online_binary = binary.into();
    }

    pub fn open_online_search_in_folder(
        &mut self,
        query: impl Into<String>,
        download: bool,
        folder: Option<PathBuf>,
    ) {
        self.cancel_online_job();
        self.online_search_active = true;
        self.online_query = query.into();
        self.online_results.clear();
        self.online_cursor = 0;
        self.online_selected = None;
        self.download_after_search = download;
        self.online_folder = folder;
        self.online_state.clear();
    }

    pub fn close_online_search(&mut self) {
        self.cancel_online_job();
        self.online_search_active = false;
        self.online_query.clear();
        self.online_results.clear();
        self.online_selected = None;
        self.online_folder = None;
        self.online_state.clear();
    }

    pub fn online_push(&mut self, ch: char) {
        self.online_query.push(ch);
    }
    pub fn online_pop(&mut self) {
        self.online_query.pop();
    }
    pub fn online_move(&mut self, delta: i32) {
        if self.online_results.is_empty() {
            self.online_cursor = 0;
            return;
        }
        self.online_cursor = (self.online_cursor as i32 + delta)
            .clamp(0, self.online_results.len() as i32 - 1) as usize;
    }

    /// İsteğe bağlı yt-dlp araması; kullanıcı açıkça tetikler.
    pub fn submit_online_search(&mut self) {
        if self.online_busy {
            return;
        }
        let classified = match classify_input(&self.online_query) {
            Ok(value) => value,
            Err(err) => {
                self.online_state = err.to_string();
                return;
            }
        };
        self.online_generation = self.online_generation.wrapping_add(1);
        let generation = self.online_generation;
        let cancel = Arc::new(AtomicBool::new(false));
        self.online_cancel = Some(Arc::clone(&cancel));
        self.online_busy = true;
        self.online_results.clear();
        self.online_selected = None;
        self.online_state = "searching… (esc cancels)".into();
        let sender = self.online_tx.clone();
        let query = classified.1;
        let kind = classified.0;
        let binary = self.online_binary.clone();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let provider = YouTube { binary };
            let result = match kind {
                InputKind::Query => provider.search_with_cancel(&query, 10, cancel),
                InputKind::Url => provider
                    .resolve_with_cancel(&query, cancel)
                    .map(|item| vec![item]),
            }
            .map_err(|err| err.to_string());
            let _ = sender.send(OnlineJobResult::Search { generation, result });
            waker.wake();
        });
    }

    pub fn select_online_result(&mut self) {
        let Some(result) = self.online_results.get(self.online_cursor).cloned() else {
            return;
        };
        self.online_selected = Some(result);
        self.online_state = "selected · d:download · esc:back".into();
    }

    pub fn download_online_result(&mut self) {
        if self.online_busy {
            return;
        }
        let Some(result) = self.online_selected.as_ref() else {
            self.online_state = "select a result first (enter)".into();
            return;
        };
        let downloader = Downloader {
            binary: self.online_binary.clone(),
        };
        let root = self.root_dir.clone();
        let folder = self.online_folder.clone();
        let url = result.url.clone();
        let title = result.title.clone();
        self.online_generation = self.online_generation.wrapping_add(1);
        let generation = self.online_generation;
        let cancel = Arc::new(AtomicBool::new(false));
        self.online_cancel = Some(Arc::clone(&cancel));
        self.online_busy = true;
        self.online_state = format!("downloading: {title} (esc cancels)");
        let sender = self.online_tx.clone();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = downloader
                .download_with_cancel(&root, folder.as_deref(), &url, cancel)
                .map_err(|err| err.to_string());
            let _ = sender.send(OnlineJobResult::Download {
                generation,
                title,
                result,
            });
            waker.wake();
        });
    }

    pub fn cancel_online_job(&mut self) {
        if let Some(cancel) = self.online_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
            self.online_state = "cancelling…".into();
        }
        self.online_generation = self.online_generation.wrapping_add(1);
        self.online_busy = false;
    }

    #[cfg(not(feature = "cover"))]
    pub fn open_cover(&mut self) {
        self.notify("kapak görünümü bu derlemede yok (cover özelliği kapalı)");
    }

    #[cfg(feature = "cover")]
    pub fn open_cover(&mut self) {
        let Some(track) = self.now_playing.clone() else {
            self.notify("no track is playing");
            return;
        };
        let metadata = pmusic_core::meta::read(&track.path);
        match pmusic_cover::resolve(&track.path, &metadata.artist, &metadata.album, None) {
            Ok(art) => match pmusic_cover::render(&art, 48, 18) {
                Ok(lines) => {
                    self.cover_lines = lines;
                    self.cover_source = Some(art.source.to_string());
                    self.show_cover = true;
                }
                Err(err) => self.notify(err.to_string()),
            },
            Err(err) => self.notify(err.to_string()),
        }
    }

    #[cfg(feature = "games")]
    pub fn open_blackjack(&mut self) {
        if self.blackjack.is_none() {
            self.blackjack = Some(crate::blackjack::Game::new());
        }
        self.show_blackjack = true;
    }

    #[cfg(not(feature = "games"))]
    pub fn open_blackjack(&mut self) {
        self.notify("blackjack bu derlemede yok (games özelliği kapalı)");
    }

    pub fn open_store(&mut self) {
        self.show_store = true;
        self.store_category = 0;
        self.store_cursor = 0;
        if let Some(path) = self.store_dir.clone().map(|dir| dir.join("enabled.json")) {
            match pmusic_core::persistence::load_json(&path) {
                Ok(Some(enabled)) => self.store_enabled = enabled,
                Ok(None) => self.store_enabled = EnabledStoreItems::default(),
                Err(err) => self.notify(format!("store state: {err}")),
            }
        }
    }

    pub fn close_store(&mut self) {
        self.show_store = false;
    }

    pub fn store_items(&self) -> Vec<(&'static str, &'static str)> {
        match self.store_category {
            0 => vec![
                ("logger", "Track play logger"),
                ("stats", "Session play-count stats"),
                ("keymaps", "Keymap presets"),
                ("listen-time", "Session listening time"),
                ("notify-send", "Desktop notifications"),
                ("statusline", "External status line"),
                ("theme-scheduler", "Time-based themes"),
            ],
            1 => vec![
                ("gruvbox", "Gruvbox Dark"),
                ("catppuccin", "Catppuccin Mocha"),
                ("tokyo-night", "Tokyo Night Storm"),
            ],
            _ => vec![("library", "Sample GenLang catalog")],
        }
    }

    pub fn store_change_category(&mut self, delta: i32) {
        self.store_category = (self.store_category as i32 + delta).rem_euclid(3) as usize;
        self.store_cursor = 0;
    }

    pub fn store_move(&mut self, delta: i32) {
        let len = self.store_items().len();
        if len > 0 {
            self.store_cursor =
                (self.store_cursor as i32 + delta).clamp(0, len as i32 - 1) as usize;
        }
    }

    pub fn store_is_enabled(&self, name: &str) -> bool {
        match self.store_category {
            0 => self.store_enabled.plugins.iter().any(|item| item == name),
            1 => self.store_enabled.themes.iter().any(|item| item == name),
            _ => self.catalog.is_some(),
        }
    }

    fn store_kind(&self) -> &'static str {
        STORE_KINDS[self.store_category.min(2)]
    }

    /// Öğenin dosyası yerelde var mı (ağa çıkmadan açılıp kapanabilir mi)?
    pub fn store_is_installed(&self, name: &str) -> bool {
        self.store_dir.as_ref().is_some_and(|dir| {
            pmusic_catalog::item_path(dir, self.store_kind(), name).is_ok_and(|path| path.exists())
        })
    }

    /// Süren indirmenin adı.
    pub fn store_busy(&self) -> Option<&'static str> {
        self.store_job.as_ref().map(|job| job.name)
    }

    /// Süren indirmeyi iptal eder; sonuç gelse de dosya yazılmaz.
    pub fn cancel_store_job(&mut self) {
        if let Some(job) = self.store_job.take() {
            job.cancel.store(true, Ordering::Relaxed);
            self.notify(format!("store: {} indirmesi iptal edildi", job.name));
        }
    }

    fn save_store_enabled(&mut self, message: String) {
        let Some(dir) = self.store_dir.clone() else {
            return;
        };
        match pmusic_core::persistence::save_json(&dir.join("enabled.json"), &self.store_enabled) {
            Ok(()) => {
                self.reload_lua();
                self.notify(message);
            }
            Err(err) => self.notify(format!("store state: {err}")),
        }
    }

    fn enable_store_item(&mut self, kind: &str, name: &str) {
        let list = match kind {
            "plugin" => &mut self.store_enabled.plugins,
            "theme" => &mut self.store_enabled.themes,
            _ => {
                self.reload_catalog();
                self.notify("örnek katalog kuruldu; ~/.config/pmusic/library.gl düzenlenebilir");
                return;
            }
        };
        if !list.iter().any(|item| item == name) {
            list.push(name.to_string());
        }
        self.save_store_enabled(format!("enabled {name}"));
    }

    /// Seçili öğeyi açar/kapatır; kurulu değilse yalnız o dosyayı arka planda
    /// indirir (`Esc` iptal eder). Kurulu öğeler için ağa çıkılmaz.
    pub fn store_activate(&mut self) {
        let Some((name, _)) = self.store_items().get(self.store_cursor).copied() else {
            return;
        };
        let Some(config_dir) = self.store_dir.clone() else {
            self.notify("store: config directory unavailable");
            return;
        };
        let kind = self.store_kind();
        if kind != "catalog" && self.store_is_enabled(name) {
            match kind {
                "plugin" => self.store_enabled.plugins.retain(|item| item != name),
                _ => self.store_enabled.themes.retain(|item| item != name),
            }
            self.save_store_enabled(format!("disabled {name}"));
            return;
        }
        if self.store_is_installed(name) {
            self.enable_store_item(kind, name);
            return;
        }
        if let Some(busy) = self.store_busy() {
            self.notify(format!("store: {busy} indiriliyor (esc: iptal)"));
            return;
        }

        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let waker = self.waker.clone();
        let flag = Arc::clone(&cancel);
        let manifest = self.store_manifest.clone();
        let spawned = std::thread::Builder::new()
            .name("pmusic-store".into())
            .spawn(move || {
                let result =
                    pmusic_catalog::install_item(&config_dir, &manifest, kind, name, &flag)
                        .map_err(|err| err.to_string());
                let _ = tx.send(result);
                waker.wake();
            });
        match spawned {
            Ok(_) => {
                self.store_job = Some(StoreJob {
                    kind,
                    name,
                    cancel,
                    rx,
                });
                self.notify(format!("{name} indiriliyor… (esc: iptal)"));
            }
            Err(err) => self.notify(format!("store: {err}")),
        }
    }

    fn poll_store_job(&mut self) {
        let Some(job) = self.store_job.as_ref() else {
            return;
        };
        let result = match job.rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("indirme yarıda kaldı".into()),
        };
        let Some(job) = self.store_job.take() else {
            return;
        };
        match result {
            Ok(_) => self.enable_store_item(job.kind, job.name),
            Err(err) => self.notify(format!("store: {err}")),
        }
    }

    fn refresh_search(&mut self) {
        let query = self.search_input.to_lowercase();
        if query == self.search_query {
            return;
        }
        self.search_query.clone_from(&query);
        self.meta_view_key = None;
        self.search_results = search_tracks(&self.folders, self.catalog.as_ref(), &query);
        self.track_idx = 0;
    }

    // ---- Kuyruk ----

    /// `a`: parça panelindeyse seçili parçayı, klasör panelindeyse klasörü ekler.
    pub fn enqueue_selected(&mut self) {
        if self.focused == Panel::Folders {
            let tracks = self.current_tracks().to_vec();
            if tracks.is_empty() {
                return;
            }
            let count = tracks.len();
            self.queue.extend(tracks);
            self.notify(format!(
                "folder queued: {count} tracks ({})",
                self.queue.len()
            ));
            // Kayıt hatası bilgi iletisini ezsin.
            self.save_queue();
            return;
        }
        let Some(track) = self.selected_track() else {
            return;
        };
        self.queue.push(track.clone());
        self.notify(format!("queued: {}  ({})", track.name, self.queue.len()));
        // Kayıt hatası bilgi iletisini ezsin.
        self.save_queue();
    }

    /// Kuyruğun başını çalar; kuyruk boşsa `false` (sıralı geçişe düşülür).
    pub fn play_from_queue(&mut self) -> bool {
        if self.queue.is_empty() {
            return false;
        }
        let track = self.queue.remove(0);
        self.save_queue();
        let (fi, ti) = self
            .locate_track(&track.path)
            .unwrap_or((self.now_folder, self.now_track));
        self.start_playback(track, fi, ti);
        true
    }

    pub fn open_queue(&mut self) {
        self.show_queue = true;
        self.queue_cursor = 0;
    }

    pub fn close_queue(&mut self) {
        self.show_queue = false;
    }

    /// Kuyrukta seçili parçayı çıkarır.
    pub fn queue_remove_selected(&mut self) {
        if self.queue_cursor >= self.queue.len() {
            return;
        }
        let removed = self.queue.remove(self.queue_cursor);
        self.queue_cursor = self.queue_cursor.min(self.queue.len().saturating_sub(1));
        self.notify(format!("kuyruktan çıkarıldı: {}", removed.name));
        // Kayıt hatası bilgi iletisini ezsin.
        self.save_queue();
    }

    pub fn queue_clear(&mut self) {
        self.queue.clear();
        self.queue_cursor = 0;
        self.notify("queue cleared");
        // Kayıt hatası bilgi iletisini ezsin.
        self.save_queue();
    }

    pub fn queue_move_cursor(&mut self, delta: i32) {
        let len = self.queue.len() as i32;
        if len == 0 {
            self.queue_cursor = 0;
            return;
        }
        self.queue_cursor = (self.queue_cursor as i32 + delta).clamp(0, len - 1) as usize;
    }

    /// Seçili kuyruk girdisini bir sıra yukarı/aşağı taşır.
    pub fn queue_reorder(&mut self, delta: i32) {
        let len = self.queue.len();
        if len == 0 {
            return;
        }
        let from = self.queue_cursor;
        let to = (from as i32 + delta).clamp(0, len as i32 - 1) as usize;
        if from == to {
            return;
        }
        let track = self.queue.remove(from);
        self.queue.insert(to, track);
        self.queue_cursor = to;
        self.save_queue();
    }

    /// Kuyruktaki seçili parçayı hemen çalar ve kuyruktan düşer.
    pub fn queue_play_selected(&mut self) {
        if self.queue_cursor >= self.queue.len() {
            return;
        }
        let track = self.queue.remove(self.queue_cursor);
        self.save_queue();
        let (fi, ti) = self
            .locate_track(&track.path)
            .unwrap_or((self.now_folder, self.now_track));
        self.start_playback(track, fi, ti);
        self.queue_cursor = self.queue_cursor.min(self.queue.len().saturating_sub(1));
    }

    pub fn save_queue(&mut self) {
        let Some(path) = self.queue_path.clone() else {
            return;
        };
        if let Err(err) = pmusic_core::persistence::save_json(&path, &self.queue) {
            self.notify(format!("queue save: {err}"));
        }
    }

    // ---- Kütüphane ----

    pub fn rescan(&mut self) {
        self.probe.clear();
        self.meta_view_key = None;
        self.artwork.clear();
        match library::scan(&self.root_dir) {
            Ok(root) => {
                self.folders = library::into_flat(root);
                self.search_query.clear();
                if let Some(catalog) = self.catalog.as_ref() {
                    let flat: Vec<&Folder> = self.folders.iter().collect();
                    self.catalog = Some(catalog.resolve(&self.root_dir, &flat));
                }
                self.refresh_search();
                self.clamp_selection();
            }
            Err(err) => self.notify(format!("rescan: {err}")),
        }
    }

    pub fn reload_catalog(&mut self) {
        let folders: Vec<&Folder> = self.folders.iter().collect();
        let options = CatalogOptions {
            music_dir: self.root_dir.clone(),
            config_dir: config::app_dir().unwrap_or_default(),
            converter: None,
        };
        match pmusic_catalog::load(&options, &folders) {
            Ok(overlay) => self.catalog = overlay,
            // GenLang is deliberately optional: a missing CLI does not break local playback.
            Err(pmusic_catalog::LoadError::Convert(
                pmusic_catalog::ConvertError::GenLangMissing,
            )) => {
                self.catalog = None;
            }
            Err(err) => self.notify(format!("catalog: {err}")),
        }
    }

    fn start_watcher(&mut self) {
        match crate::watch::LibraryWatcher::start(&self.root_dir, self.waker.clone()) {
            Ok(watcher) => self.watcher = watcher,
            Err(err) => self.notify(format!("library watcher: {err}")),
        }
    }

    pub fn playlist_names(&self) -> Vec<String> {
        self.catalog
            .as_ref()
            .map(|catalog| {
                catalog
                    .playlists
                    .iter()
                    .map(|playlist| playlist.name.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn view_playlist(&mut self, name: &str) -> Result<(), String> {
        let playlist = self
            .catalog
            .as_ref()
            .and_then(|catalog| catalog.playlist(name))
            .cloned()
            .ok_or_else(|| format!("playlist not found: {name}"))?;
        self.meta_view_key = None;
        self.catalog_view = Some((playlist.name.clone(), playlist.tracks));
        if let Some(index) = self
            .playlist_names()
            .iter()
            .position(|item| item.eq_ignore_ascii_case(name))
        {
            self.left_cursor = self.folders.len() + index;
        }
        self.track_idx = 0;
        self.focus_tracks();
        self.notify(format!("playlist: {}", playlist.name));
        Ok(())
    }

    pub fn queue_playlist(&mut self, name: &str) -> Result<(), String> {
        let playlist = self
            .catalog
            .as_ref()
            .and_then(|catalog| catalog.playlist(name))
            .cloned()
            .ok_or_else(|| format!("playlist not found: {name}"))?;
        self.queue.extend(playlist.tracks.iter().cloned());
        self.notify(format!(
            "queued playlist: {} ({})",
            playlist.name,
            playlist.tracks.len()
        ));
        // Kayıt hatası bilgi iletisini ezsin.
        self.save_queue();
        Ok(())
    }

    pub fn show_type(&mut self, name: &str) -> Result<(), String> {
        let Some((type_name, tracks, missing)) = self
            .catalog
            .as_ref()
            .and_then(|catalog| catalog.tracks_of_type(name))
        else {
            return Err(format!("type not found: {name}"));
        };
        self.meta_view_key = None;
        self.catalog_view = Some((type_name.clone(), tracks));
        self.track_idx = 0;
        self.focus_tracks();
        self.notify(if missing.is_empty() {
            format!("type: {type_name}")
        } else {
            format!("type: {type_name} · {} unmatched", missing.len())
        });
        Ok(())
    }

    pub fn clear_catalog_view(&mut self) {
        self.meta_view_key = None;
        self.catalog_view = None;
        self.clamp_selection();
    }

    pub fn inspect_selected(&mut self) {
        let Some(track) = self.selected_track() else {
            return;
        };
        let Some(info) = self
            .catalog
            .as_ref()
            .and_then(|catalog| catalog.entity_by_path(&track.path))
        else {
            self.notify("catalog: selected track has no entity");
            return;
        };
        self.notify(format!(
            "{} · {} · type {} · sets {}",
            info.title,
            info.artist,
            info.type_name,
            info.sets.join(", ")
        ));
    }

    pub fn mascot(&self) -> [&'static str; 3] {
        match self.state() {
            State::Playing => MASCOT_PLAYING[self.mascot_frame],
            State::Paused => MASCOT_PAUSED,
            State::Stopped => MASCOT_STOPPED,
        }
    }

    /// Tek satırlık maskot; dar yerleşimde üç satırlık çizimi kullanmadan
    /// aynı canlılığı korur.
    pub fn mascot_line(&self) -> &'static str {
        const PLAYING: [&str; 4] = ["(^.^)♪", "(^o^)♫", "(>.~)♪", "(^-^)♫"];
        match self.state() {
            State::Playing => PLAYING[self.mascot_frame % PLAYING.len()],
            State::Paused => "(-_-)♩",
            State::Stopped => "(z.z)…",
        }
    }

    pub fn pause(&mut self) {
        if let Some(player) = self.player.as_mut() {
            player.pause();
        }
    }

    pub fn resume(&mut self) {
        if let Some(player) = self.player.as_mut() {
            player.resume();
        }
    }

    /// Verilen parçayı kütüphanedeki konumuyla çalar (`:play`).
    pub fn play_track(&mut self, track: Track) {
        let (fi, ti) = self
            .locate_track(&track.path)
            .unwrap_or((self.folder_idx, self.track_idx));
        self.start_playback(track, fi, ti);
    }

    pub fn set_volume(&mut self, value: f32) {
        self.muted_volume = None;
        self.player_set_volume(value);
    }

    pub fn volume_percent(&self) -> u32 {
        (self.volume * 100.0).round() as u32
    }

    pub fn is_muted(&self) -> bool {
        self.muted_volume.is_some()
    }

    pub fn mute(&mut self) {
        if self.muted_volume.is_none() {
            self.muted_volume = Some(self.volume);
            self.player_set_volume(0.0);
        }
    }

    pub fn unmute(&mut self) {
        if let Some(previous) = self.muted_volume.take() {
            self.player_set_volume(previous);
        }
    }

    pub fn toggle_mute(&mut self) {
        if self.is_muted() {
            self.unmute();
        } else {
            self.mute();
        }
    }

    // ---- Komut satırı ----

    pub fn open_command(&mut self) {
        self.command_active = true;
        self.command_input.clear();
        self.command_history.reset("");
    }

    pub fn close_command(&mut self) {
        self.command_active = false;
        self.command_input.clear();
    }

    pub fn command_push(&mut self, ch: char) {
        self.command_input.push(ch);
    }

    pub fn command_pop(&mut self) {
        self.command_input.pop();
    }

    pub fn command_history_prev(&mut self) {
        if let Some(entry) = self.command_history.previous() {
            self.command_input = entry;
        }
    }

    pub fn command_history_next(&mut self) {
        if let Some(entry) = self.command_history.next_entry() {
            self.command_input = entry;
        }
    }

    /// Tab: tek öneriyse uygula, birden çoksa ortak öneke kadar doldur.
    pub fn command_complete(&mut self) {
        let suggestions = command::complete(&self.command_input);
        if suggestions.is_empty() {
            return;
        }
        if suggestions.len() == 1 {
            self.command_input = format!("{} ", suggestions[0]);
            return;
        }
        let prefix = longest_common_prefix(&suggestions);
        if prefix.len()
            > self
                .command_input
                .trim_start_matches(':')
                .trim_start()
                .len()
        {
            self.command_input = format!(":{prefix}");
        } else {
            self.notify(suggestions.join("  "));
        }
    }

    /// `:` satırını çalıştırır ve etkisini uygular.
    pub fn run_command(&mut self) {
        let line = self.command_input.clone();
        self.command_active = false;
        self.command_input.clear();
        self.command_history.add(&line);
        if let Err(err) = self.command_history.save() {
            self.notify(format!("history: {err}"));
        }

        let first = line.trim().trim_start_matches(':').trim();
        if first.is_empty() {
            return;
        }
        let name = first.split_whitespace().next().unwrap_or_default();
        let Some(command_def) = command::find(name.trim_end_matches('!')) else {
            self.notify(command::unknown_command_message(name.trim_end_matches('!')));
            return;
        };
        let parsed = match command::parser::parse(&line, command_def.value_flags) {
            Ok(parsed) => parsed,
            Err(err) => {
                self.notify(err.message);
                return;
            }
        };

        match (command_def.execute)(self, &parsed) {
            Ok(outcome) => self.apply_outcome(outcome),
            Err(err) => self.notify(err),
        }
    }

    fn apply_outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::None => {}
            Outcome::Message(message) | Outcome::Error(message) => self.notify(message),
            Outcome::OpenQueue => self.open_queue(),
            Outcome::OpenHelp(filter) => {
                self.command_help = Some(CommandHelp { filter, scroll: 0 });
            }
            Outcome::OpenSearch(query) => {
                self.open_search();
                if !query.is_empty() {
                    self.set_search_input(query);
                }
            }
            Outcome::OpenOnlineSearch {
                query,
                download,
                folder,
            } => {
                self.open_online_search_in_folder(query, download, folder.map(PathBuf::from));
                if !self.online_query.is_empty() {
                    self.submit_online_search();
                }
            }
            Outcome::ShowPlaylist(name) => {
                if let Err(err) = self.view_playlist(&name) {
                    self.notify(err);
                }
            }
            Outcome::QueuePlaylist(name) => {
                if let Err(err) = self.queue_playlist(&name) {
                    self.notify(err);
                }
            }
            Outcome::ShowType(name) => {
                if let Err(err) = self.show_type(&name) {
                    self.notify(err);
                }
            }
            Outcome::InspectSelected => self.inspect_selected(),
            Outcome::OpenCover => self.open_cover(),
            Outcome::OpenStats { period, artist } => self.open_stats(&period, artist),
            Outcome::ClearCatalogView => self.clear_catalog_view(),
            Outcome::RescanLibrary => {
                self.rescan();
                self.reload_catalog();
                self.notify(format!("Library reloaded: {} folders", self.folders.len()));
            }
            Outcome::ReloadLua => self.reload_lua(),
            Outcome::Quit => self.should_quit = true,
            Outcome::NotImplemented(message) => self.notify(message),
        }
    }

    /// `:help` içeriği: komut adları, kısayollar ya da tek komut ayrıntısı.
    pub fn help_entries(&self) -> Vec<String> {
        let Some(help) = self.command_help.as_ref() else {
            return Vec::new();
        };
        let Some(filter) = help.filter.as_deref() else {
            return command::registry()
                .iter()
                .map(|command| {
                    format!(
                        "{:<10} {:<12} {}",
                        command.name, command.category, command.summary
                    )
                })
                .collect();
        };
        match filter {
            "commands" => command::registry()
                .iter()
                .map(|command| command.help_line())
                .collect(),
            "keys" => self
                .keymap
                .help_rows()
                .iter()
                .map(|(key, label, _)| format!("{key:<14} {label}"))
                .collect(),
            name => match command::find(name) {
                Some(command) => vec![
                    format!(":{} — {}", command.name, command.summary),
                    format!("kategori: {}", command.category),
                    format!("kullanım: {}", command.usage),
                    if command.aliases.is_empty() {
                        "alias: yok".to_string()
                    } else {
                        format!("alias: {}", command.aliases.join(", "))
                    },
                ],
                None => vec![format!("bilinmeyen komut: {name}")],
            },
        }
    }

    pub fn history_summary(&self, count: usize) -> String {
        let entries = self.command_history.entries();
        if entries.is_empty() {
            return "history boş".to_string();
        }
        let start = entries.len().saturating_sub(count);
        entries[start..].join(" · ")
    }

    pub fn clear_command_history(&mut self) {
        self.command_history.clear();
        if let Err(err) = self.command_history.save() {
            self.notify(format!("history: {err}"));
        }
    }

    pub fn help_move(&mut self, delta: i32) {
        let max = self.help_entries().len().saturating_sub(1) as i32;
        if let Some(help) = self.command_help.as_mut() {
            help.scroll = (help.scroll as i32 + delta).clamp(0, max) as usize;
        }
    }

    pub fn close_command_help(&mut self) {
        self.command_help = None;
    }

    pub fn shutdown(&mut self) {
        self.inhibitor.uninhibit();
        // Düşerken engelleme kalkar ve MPRIS adı bırakılır.
        self.mpris = None;
        self.watcher = None;
        if let Some(stats) = self.listening.as_mut() {
            stats.finish(false, Local::now());
            let _ = stats.save();
        }
        if let Some(lua) = self.lua_engine.as_mut() {
            lua.close();
        }
        if let Some(mut player) = self.player.take() {
            player.close();
        }
        self.should_quit = true;
    }

    // ---- Görünümler ve tercihler ----

    /// Etkin sekme; kuyruk ve istatistik görünümleri mevcut durum
    /// alanlarından türetilir.
    pub fn current_view(&self) -> View {
        if self.stats_view.is_some() {
            View::Stats
        } else if self.show_queue {
            View::Queue
        } else {
            View::Library
        }
    }

    pub fn set_view(&mut self, view: View) {
        match view {
            View::Library => {
                self.show_queue = false;
                self.stats_view = None;
            }
            View::Queue => {
                self.stats_view = None;
                self.open_queue();
            }
            View::Stats => {
                self.show_queue = false;
                if self.stats_view.is_none() {
                    self.open_stats("today", None);
                }
            }
        }
    }

    /// Tema, renk ve glif tercihlerini uygular (`NO_COLOR` her şeyi ezer).
    pub fn apply_style_prefs(&mut self) {
        self.styles = Styles::resolve(&self.prefs.theme, &self.theme, UiPrefs::no_color());
        self.glyphs = if self.prefs.ascii || UiPrefs::ascii_forced() {
            Glyphs::ASCII
        } else {
            Glyphs::UNICODE
        };
    }

    fn save_prefs(&mut self) {
        if let Err(err) = self.prefs.save(self.prefs_path.as_ref()) {
            self.notify(format!("ui.json kaydedilemedi: {err}"));
        }
    }

    /// Tercih dosyası yolunu ayarlar (testler ve özel kurulumlar).
    pub fn set_prefs_path(&mut self, path: Option<PathBuf>) {
        self.prefs_path = path;
    }

    pub fn set_theme(&mut self, name: &str) -> Result<(), String> {
        if !crate::theme::PRESETS
            .iter()
            .any(|(known, _)| *known == name)
        {
            let names: Vec<&str> = crate::theme::PRESETS
                .iter()
                .map(|(known, _)| *known)
                .collect();
            return Err(format!(
                "bilinmeyen tema: {name} (seçenekler: {})",
                names.join(", ")
            ));
        }
        self.prefs.theme = if name == "lua" {
            String::new()
        } else {
            name.to_string()
        };
        self.apply_style_prefs();
        self.save_prefs();
        Ok(())
    }

    pub fn set_ascii(&mut self, enabled: bool) {
        self.prefs.ascii = enabled;
        self.apply_style_prefs();
        self.save_prefs();
    }

    pub fn set_album_panel(&mut self, enabled: bool) {
        self.prefs.album_panel = enabled;
        if !enabled {
            self.art_target = None;
        }
        self.save_prefs();
    }

    pub fn toggle_album_panel(&mut self) {
        self.set_album_panel(!self.prefs.album_panel);
        self.notify(if self.prefs.album_panel {
            "albüm paneli açık (geniş terminalde)"
        } else {
            "albüm paneli kapalı"
        });
    }

    pub fn open_help(&mut self) {
        self.help_filter.clear();
        self.help_scroll = 0;
        self.show_help = true;
    }

    pub fn close_help(&mut self) {
        self.help_filter.clear();
        self.show_help = false;
    }

    pub fn reload_lua(&mut self) {
        if self.lua_engine.is_none() {
            let mut lua = LuaEngine::new();
            lua.set_music_dir(self.root_dir.to_string_lossy().to_string());
            self.lua_engine = Some(lua);
        }
        if let Some(lua) = self.lua_engine.as_mut() {
            match lua.load() {
                Ok(()) => {
                    self.theme = lua.theme().into();
                    self.apply_style_prefs();
                    self.notify("lua reloaded");
                }
                Err(err) => self.notify(format!("lua error: {err}")),
            }
        }
    }

    pub fn stats_summary(&self, period: &str, artist: Option<&str>) -> String {
        let Some(stats) = self.listening.as_ref() else {
            return "listening stats unavailable".into();
        };
        let now = Local::now();
        let summary = if let Some(artist) = artist {
            stats.artist(artist)
        } else {
            match period {
                "today" => stats.today(now),
                "week" => stats.week(now),
                _ => stats.all_time(),
            }
        };
        format!(
            "plays {} · completed {} · skipped {} · listening {}s",
            summary.plays, summary.completions, summary.skips, summary.listening_seconds
        )
    }

    pub fn open_stats(&mut self, period: &str, artist: Option<String>) {
        let Some(store) = self.listening.as_ref() else {
            self.notify("listening stats unavailable");
            return;
        };
        let summary: ListenSummary = if let Some(artist) = artist.as_deref() {
            store.artist(artist)
        } else {
            match period {
                "today" => store.today(Local::now()),
                "week" => store.week(Local::now()),
                _ => store.all_time(),
            }
        };
        let artist_name = artist.clone();
        // Go `OpenStats` başlıkları ve satır düzeni.
        let title = match (artist.as_deref(), period) {
            (Some(name), _) => format!("Artist · {name}"),
            (None, "week") => "Listening · Last 7 Days".into(),
            (None, "all") => "Listening · All Time".into(),
            _ => "Today's Listening".into(),
        };
        let mut lines = vec![
            format!(
                "Listening time   {}",
                format_listening_seconds(summary.listening_seconds)
            ),
            format!("Tracks started   {}", summary.plays),
            format!("Completed        {}", summary.completions),
            format!("Skipped          {}", summary.skips),
            String::new(),
            "Top tracks".into(),
        ];
        if summary.top.is_empty() {
            lines.push("  No listening activity recorded yet.".into());
        }
        lines.extend(summary.top.iter().enumerate().map(|(index, track)| {
            let name = if track.track.artist.is_empty() {
                track.track.name.clone()
            } else {
                format!("{} — {}", track.track.artist, track.track.name)
            };
            let name: String = if name.chars().count() > 38 {
                name.chars().take(37).chain(std::iter::once('…')).collect()
            } else {
                name
            };
            format!(
                "  {:>2}. {:<38} {}",
                index + 1,
                name,
                format_listening_seconds(track.listening_seconds)
            )
        }));
        self.stats_scroll = 0;
        self.stats_view = Some(StatsView {
            title,
            lines,
            period: period.to_string(),
            artist: artist_name,
        });
    }

    /// İstatistik sekmesinde dönemler arasında gezinir: bugün → hafta → tümü.
    pub fn stats_cycle_period(&mut self, delta: i32) {
        const PERIODS: [&str; 3] = ["today", "week", "all"];
        let Some(view) = self.stats_view.as_ref() else {
            return;
        };
        let current = PERIODS
            .iter()
            .position(|period| *period == view.period)
            .unwrap_or(0) as i32;
        let next = (current + delta).rem_euclid(PERIODS.len() as i32) as usize;
        self.open_stats(PERIODS[next], None);
    }

    pub fn close_stats(&mut self) {
        self.stats_view = None;
    }

    pub fn stats_scroll(&mut self, delta: i32) {
        if let Some(stats) = &self.stats_view {
            let maximum = stats.lines.len().saturating_sub(1) as i32;
            self.stats_scroll = (self.stats_scroll as i32 + delta).clamp(0, maximum) as usize;
        }
    }

    /// `g`/`G`: başa ya da sona.
    pub fn stats_scroll_to(&mut self, end: bool) {
        if let Some(stats) = &self.stats_view {
            self.stats_scroll = if end {
                stats.lines.len().saturating_sub(1)
            } else {
                0
            };
        }
    }
}

/// Go `formatListeningSeconds`: bir saatten uzunsa `1h 05m`, değilse `3m 07s`.
pub fn format_listening_seconds(seconds: i64) -> String {
    let seconds = seconds.max(0);
    if seconds >= 3600 {
        format!("{}h {:02}m", seconds / 3600, seconds % 3600 / 60)
    } else {
        format!("{}m {:02}s", seconds / 60, seconds % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn listening_time_matches_go_format() {
        assert_eq!(format_listening_seconds(0), "0m 00s");
        assert_eq!(format_listening_seconds(65), "1m 05s");
        assert_eq!(format_listening_seconds(3_600), "1h 00m");
        assert_eq!(format_listening_seconds(3_725), "1h 02m");
    }

    /// Geçici kütüphane: iki klasör, beş parça.
    fn library_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for rel in [
            "Jazz/01 Blue in Green.mp3",
            "Jazz/02 So What.mp3",
            "Jazz/03 Freddie Freeloader.mp3",
            "Rock/01 Fade to Black.flac",
            "Rock/02 One.flac",
        ] {
            let path = dir.path().join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"").unwrap();
        }
        dir
    }

    fn app() -> (tempfile::TempDir, App) {
        let dir = library_dir();
        let app = App::new_offline(dir.path()).unwrap();
        (dir, app)
    }

    fn write_silent_wav(path: &std::path::Path) {
        let sample_rate = 8_000u32;
        let samples = 16u32;
        let data_len = samples * 2;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.resize(bytes.len() + data_len as usize, 0);
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn tick_probes_visible_tracks_in_background() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Jazz/sessiz.wav");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        write_silent_wav(&path);

        let mut app = App::new_offline(dir.path()).unwrap();
        for _ in 0..200 {
            app.tick();
            if app.track_info(&path).is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let info = app
            .track_info(&path)
            .expect("arka plan taraması süreyi bulmalı");
        assert!(info.duration.is_some());
    }

    #[test]
    fn scans_two_folders_and_five_tracks() {
        let (_dir, app) = app();
        assert_eq!(app.folders.len(), 2);
        assert_eq!(app.track_count(), 5);
        assert_eq!(app.folders[0].name, "Jazz");
    }

    #[test]
    fn navigation_clamps_at_edges() {
        let (_dir, mut app) = app();
        app.move_up();
        assert_eq!(app.folder_idx, 0);

        app.move_down();
        assert_eq!(app.folder_idx, 1);
        app.move_down();
        assert_eq!(app.folder_idx, 1, "son klasörde durmalı");

        app.focus_tracks();
        app.move_down();
        app.move_down();
        app.move_down();
        assert_eq!(app.track_idx, 1, "iki parçalı klasörde sınır 1");
    }

    #[test]
    fn enter_on_folder_moves_focus_then_plays() {
        let (_dir, mut app) = app();
        app.activate();
        assert_eq!(app.focused, Panel::Tracks);
        assert!(app.now_playing.is_none());

        app.activate();
        let now = app.now_playing.clone().unwrap();
        assert_eq!(now.name, "01 Blue in Green");
        assert_eq!((app.now_folder, app.now_track), (0, 0));
    }

    #[test]
    fn next_and_prev_walk_across_folders() {
        let (_dir, mut app) = app();
        app.focus_tracks();
        app.play_selected();
        app.play_next();
        assert_eq!(app.now_playing.as_ref().unwrap().name, "02 So What");
        app.play_next();
        assert_eq!(
            app.now_playing.as_ref().unwrap().name,
            "03 Freddie Freeloader"
        );
        app.play_next();
        assert_eq!(
            app.now_playing.as_ref().unwrap().name,
            "01 Fade to Black",
            "klasör sonunda sonraki klasöre geçmeli"
        );
        app.play_prev();
        assert_eq!(
            app.now_playing.as_ref().unwrap().name,
            "03 Freddie Freeloader"
        );
    }

    #[test]
    fn next_at_end_of_library_does_nothing() {
        let (_dir, mut app) = app();
        app.folder_idx = 1;
        app.focus_tracks();
        app.track_idx = 1;
        app.play_selected();
        let before = app.now_playing.clone();
        app.play_next();
        assert_eq!(app.now_playing, before);
    }

    #[test]
    fn finish_without_loop_advances_and_stops_at_end() {
        let (_dir, mut app) = app();
        app.folder_idx = 1;
        app.focus_tracks();
        app.track_idx = 1;
        app.play_selected();
        app.on_track_finished();
        assert!(app.now_playing.is_none(), "son parçada liste biter");
    }

    #[test]
    fn finish_with_loop_replays_same_track() {
        let (_dir, mut app) = app();
        app.focus_tracks();
        app.play_selected();
        app.toggle_loop();
        let before = app.now_playing.clone();
        app.on_track_finished();
        assert_eq!(app.now_playing, before);
        assert!(app.loop_enabled);
    }

    #[test]
    fn queue_takes_priority_over_sequential_next() {
        let (_dir, mut app) = app();
        app.focus_tracks();
        app.track_idx = 2;
        app.enqueue_selected();
        assert_eq!(app.queue.len(), 1);

        app.track_idx = 0;
        app.play_selected();
        app.on_track_finished();
        assert_eq!(
            app.now_playing.as_ref().unwrap().name,
            "03 Freddie Freeloader",
            "kuyruk sıralı geçişin önüne geçmeli"
        );
        assert!(app.queue.is_empty());
    }

    #[test]
    fn enqueue_folder_adds_all_tracks() {
        let (_dir, mut app) = app();
        app.folder_idx = 0;
        app.enqueue_selected();
        assert_eq!(app.queue.len(), 3);
    }

    #[test]
    fn queue_reorder_and_clear() {
        let (_dir, mut app) = app();
        app.focus_tracks();
        app.track_idx = 0;
        app.enqueue_selected();
        app.track_idx = 1;
        app.enqueue_selected();
        app.track_idx = 2;
        app.enqueue_selected();

        app.queue_cursor = 2;
        app.queue_reorder(-1);
        assert_eq!(app.queue[1].name, "03 Freddie Freeloader");
        assert_eq!(app.queue_cursor, 1);

        app.queue_clear();
        assert!(app.queue.is_empty());
        assert_eq!(app.queue_cursor, 0);
    }

    #[test]
    fn search_filters_by_name_and_folder() {
        let (_dir, mut app) = app();
        app.open_search();
        app.set_search_input("so what");
        assert_eq!(app.current_tracks().len(), 1);
        assert_eq!(app.current_tracks()[0].name, "02 So What");

        app.set_search_input("rock");
        assert_eq!(app.current_tracks().len(), 2, "klasör adı da aranmalı");

        app.close_search();
        assert_eq!(app.current_tracks().len(), 3, "arama kapanınca klasöre dön");
    }

    #[test]
    fn search_play_locates_library_position() {
        let (_dir, mut app) = app();
        app.open_search();
        app.set_search_input("fade");
        app.focus_tracks();
        app.play_selected();
        assert_eq!((app.now_folder, app.now_track), (1, 0));
        app.play_next();
        assert_eq!(app.now_playing.as_ref().unwrap().name, "02 One");
    }

    #[test]
    fn volume_is_clamped_and_steps_by_ten_percent() {
        let (_dir, mut app) = app();
        for _ in 0..12 {
            app.volume_up();
        }
        assert_eq!(app.volume, 1.0);
        for _ in 0..12 {
            app.volume_down();
        }
        assert_eq!(app.volume, 0.0);
        app.volume_up();
        assert!((app.volume - 0.1).abs() < f32::EPSILON);
    }

    #[test]
    fn notification_expires() {
        let (_dir, mut app) = app();
        app.notify("deneme");
        assert_eq!(app.notification(), Some("deneme"));
        app.notification = Some(Notification {
            text: "eski".into(),
            until: Instant::now() - Duration::from_secs(1),
        });
        assert_eq!(app.notification(), None);
        app.tick();
        assert_eq!(app.notification(), None);
    }

    #[test]
    fn rescan_picks_up_new_files() {
        let (dir, mut app) = app();
        fs::write(dir.path().join("Rock/03 Yeni.flac"), b"").unwrap();
        app.rescan();
        assert_eq!(app.track_count(), 6);
        assert_eq!(app.folders[1].tracks.len(), 3);
    }

    #[test]
    fn queue_survives_restart() {
        let (dir, mut app) = app();
        let queue_path = dir.path().join("queue.json");
        app.set_queue_path(Some(queue_path.clone()));

        app.focus_tracks();
        app.enqueue_selected();
        assert!(queue_path.exists(), "kuyruk diske yazılmalı");
        let raw = fs::read_to_string(&queue_path).unwrap();
        assert!(raw.contains("\"Name\""), "Go alan adları korunmalı: {raw}");

        // Yeni oturum: aynı dosyadan geri yükle.
        let mut fresh = App::new_offline(dir.path()).unwrap();
        fresh.set_queue_path(Some(queue_path));
        fresh.load_saved_queue();
        assert_eq!(fresh.queue.len(), 1);
        assert_eq!(fresh.queue[0].name, "01 Blue in Green");
    }

    #[test]
    fn idle_app_has_no_timed_wakeups() {
        let (_dir, mut app) = app();
        let now = Instant::now();
        assert_eq!(app.next_wake(now), None, "boşta zamanlı uyanma olmamalı");
        app.notify("merhaba");
        let wake = app
            .next_wake(now)
            .expect("bildirim süresi dolunca uyanmalı");
        assert!(wake > now && wake <= now + NOTIFY_TTL + Duration::from_secs(1));
    }

    #[test]
    fn fuzzy_search_ranks_best_match_first() {
        let (_dir, mut app) = app();
        app.open_search();
        app.set_search_input("bg");
        let names: Vec<String> = app
            .current_tracks()
            .iter()
            .map(|track| track.name.clone())
            .collect();
        assert_eq!(
            names.first().map(String::as_str),
            Some("01 Blue in Green"),
            "{names:?}"
        );
        app.set_search_input("zzzz");
        assert!(app.current_tracks().is_empty());
    }

    #[test]
    fn views_switch_and_derive_from_state() {
        let (_dir, mut app) = app();
        assert_eq!(app.current_view(), View::Library);
        app.set_view(View::Queue);
        assert_eq!(app.current_view(), View::Queue);
        app.set_view(View::Library);
        assert_eq!(app.current_view(), View::Library);
        assert!(!app.show_queue);
    }

    #[test]
    fn prefs_persist_theme_ascii_and_album() {
        let (dir, mut app) = app();
        let path = dir.path().join("ui.json");
        app.set_prefs_path(Some(path.clone()));
        app.set_theme("acik").unwrap();
        assert!(app.set_theme("yok").is_err());
        app.set_ascii(true);
        assert_eq!(app.glyphs.playing, Glyphs::ASCII.playing);
        app.toggle_album_panel();
        let saved = UiPrefs::load(Some(&path)).unwrap();
        assert_eq!(saved.theme, "acik");
        assert!(saved.ascii);
        assert!(!saved.album_panel);
        app.set_theme("lua").unwrap();
        assert_eq!(UiPrefs::load(Some(&path)).unwrap().theme, "");
    }

    #[test]
    fn library_changes_are_debounced() {
        let (dir, mut app) = app();
        fs::write(dir.path().join("Rock/03 Yeni.flac"), b"").unwrap();
        app.rescan_at = Some(Instant::now() + RESCAN_DEBOUNCE);
        app.tick();
        assert_eq!(app.track_count(), 5, "süre dolmadan taranmamalı");
        assert!(app.next_wake(Instant::now()).is_some());
        app.rescan_at = Some(Instant::now());
        app.tick();
        assert_eq!(app.track_count(), 6);
        assert_eq!(app.rescan_at, None);
    }

    #[test]
    fn visible_metadata_is_not_rescanned_on_every_tick() {
        let (_dir, mut app) = app();
        app.tick();
        let key = app.meta_view_key.expect("görünür liste kuyruğa alınmalı");
        app.tick();
        assert_eq!(app.meta_view_key, Some(key));
        app.rescan();
        assert_eq!(
            app.meta_view_key, None,
            "yeniden tarama listeyi geçersiz kılar"
        );
    }

    #[test]
    fn store_categories_and_cursor_are_navigable() {
        let (_dir, mut app) = app();
        app.open_store();
        assert!(app.show_store);
        assert_eq!(app.store_items().len(), 7);
        app.store_change_category(1);
        assert_eq!(app.store_items().len(), 3);
        app.store_move(20);
        assert_eq!(app.store_cursor, 2);
        app.store_change_category(1);
        assert_eq!(app.store_items()[0].0, "library");
        app.close_store();
        assert!(!app.show_store);
    }

    // ---- Go `ui` test paritesi (Faz 3) ----

    /// Fixture dosyaları boş: çözücü açamaz, cihaz hiç açılmaz.
    fn app_with_player() -> (tempfile::TempDir, App) {
        let (dir, mut app) = app();
        app.player = Some(Player::new().unwrap());
        (dir, app)
    }

    #[test]
    fn playback_failure_is_reported_and_keeps_selection() {
        let (_dir, mut app) = app_with_player();
        app.focus_tracks();
        app.move_down();
        let selected = (app.folder_idx, app.track_idx);
        app.play_selected();
        assert!(app.now_playing.is_none());
        assert_eq!((app.folder_idx, app.track_idx), selected, "seçim korunur");
        assert!(
            app.notification()
                .is_some_and(|text| text.starts_with("Could not play")),
            "{:?}",
            app.notification()
        );
    }

    #[test]
    fn playback_failure_does_not_loop_forever() {
        let (_dir, mut app) = app_with_player();
        let track = app.folders[0].tracks[0].clone();
        // Çalan parça varmış gibi; sıradakilerin hepsi bozuk.
        app.now_playing = Some(track);
        app.on_track_finished();
        assert!(app.now_playing.is_none(), "bozuk sıradaki parçada durur");
        app.on_track_finished();
        assert!(app.now_playing.is_none());
    }

    #[test]
    fn queue_mutations_persist_but_navigation_does_not() {
        let (_dir, mut app) = app();
        let state = tempfile::tempdir().unwrap();
        let path = state.path().join("queue.json");
        app.set_queue_path(Some(path.clone()));
        app.focus_tracks();
        app.enqueue_selected();
        app.move_down();
        app.enqueue_selected();
        assert!(path.exists(), "ekleme kaydedilir");

        fs::remove_file(&path).unwrap();
        app.open_queue();
        app.queue_move_cursor(1);
        app.queue_move_cursor(-1);
        app.close_queue();
        assert!(!path.exists(), "gezinme ve kapatma yazmaz");

        app.queue_reorder(1);
        assert!(path.exists(), "yeniden sıralama kaydedilir");
    }

    #[test]
    fn queue_save_failure_is_reported() {
        let (_dir, mut app) = app();
        let state = tempfile::tempdir().unwrap();
        // Hedef bir dizin: dosya olarak yazılamaz.
        app.set_queue_path(Some(state.path().to_path_buf()));
        app.focus_tracks();
        app.enqueue_selected();
        assert!(
            app.notification()
                .is_some_and(|text| text.contains("queue save")),
            "{:?}",
            app.notification()
        );
    }

    #[test]
    fn playback_lifecycle_records_completion_and_skip() {
        // Cihazsız App: oynatma mantığı çalışır, ses açılmaz.
        let (_dir, mut app) = app();
        app.listening = Some(ListenStore::load("").unwrap());
        app.focus_tracks();
        app.play_selected();
        assert!(app.now_playing.is_some());
        app.play_next(); // ilk parça atlandı
        app.on_track_finished(); // ikinci parça tamamlandı
        let summary = app.listening.as_ref().unwrap().all_time();
        assert_eq!(summary.plays, 3, "üç parça başladı");
        assert_eq!(summary.skips, 1);
        assert_eq!(summary.completions, 1);
    }

    #[test]
    fn media_keys_drive_playback() {
        use crate::mpris::Command;
        let (_dir, mut app) = app();
        app.focus_tracks();
        app.apply_media_command(Command::Pause);
        assert!(
            app.now_playing.is_none(),
            "durmuşken Pause bir şey başlatmaz"
        );
        app.apply_media_command(Command::PlayPause);
        let first = app.now_playing.clone().expect("seçili parça başlar");
        app.apply_media_command(Command::Next);
        let second = app.now_playing.clone().unwrap();
        assert_ne!(first.path, second.path);
        app.apply_media_command(Command::Previous);
        assert_eq!(app.now_playing.as_ref().unwrap().path, first.path);
        app.apply_media_command(Command::Volume(0.3));
        assert_eq!(app.volume_percent(), 30);
        app.apply_media_command(Command::Quit);
        assert!(app.should_quit);
    }

    #[test]
    fn peek_next_matches_what_finishing_would_play() {
        let (_dir, mut app) = app();
        assert_eq!(app.peek_next(), None, "çalan yokken sıradaki yok");
        app.focus_tracks();
        app.play_selected();
        let expected = app.peek_next().expect("sıradaki parça");
        app.on_track_finished();
        assert_eq!(
            app.now_playing.as_ref().map(|track| &track.path),
            Some(&expected)
        );

        // Kuyruk sıralı geçişten önce gelir.
        let queued = app.folders[1].tracks[0].clone();
        app.queue.push(queued.clone());
        assert_eq!(app.peek_next(), Some(queued.path.clone()));
        app.on_track_finished();
        assert_eq!(app.now_playing.as_ref().unwrap().path, queued.path);

        // Tekrar açıkken aynı parça.
        app.toggle_loop();
        assert_eq!(app.peek_next(), Some(queued.path));
    }

    #[test]
    fn gapless_advance_reuses_running_stream() {
        let (_dir, mut app) = app();
        app.focus_tracks();
        app.play_selected();
        let next = app.peek_next().unwrap();
        app.gapless_pending = Some(next.clone());
        app.on_track_finished();
        assert!(app.gapless_pending.is_none(), "geçiş tüketildi");
        assert_eq!(app.now_playing.as_ref().unwrap().path, next);
    }

    #[test]
    fn search_enter_keeps_results_and_plays_from_them() {
        let (_dir, mut app) = app();
        app.open_search();
        for ch in "black".chars() {
            app.search_push(ch);
        }
        app.commit_search();
        assert!(app.search_filter_active());
        assert_eq!(app.current_tracks().len(), 1, "süzülmüş liste kalır");
        app.activate();
        assert_eq!(app.now_playing.as_ref().unwrap().name, "01 Fade to Black");
        app.close_search();
        assert!(!app.search_filter_active());
        assert!(app.current_tracks().len() > 1);

        app.open_search();
        app.commit_search();
        assert!(!app.search_active, "boş arama kutuyu kapatır");
    }

    #[test]
    fn shutdown_is_idempotent() {
        let (_dir, mut app) = app();
        app.shutdown();
        app.shutdown();
    }

    #[test]
    fn unknown_commands_suggest_close_matches() {
        let (_dir, mut app) = app();
        app.open_command();
        app.command_input = "voleume 50".into();
        app.run_command();
        let text = app.notification().unwrap_or_default().to_string();
        assert!(text.contains("did you mean :volume"), "{text}");
        app.open_command();
        app.command_input = "VOLUME 30".into();
        app.run_command();
        assert_eq!(app.volume_percent(), 30, "komut adı harf duyarsız");
    }

    #[test]
    fn installed_store_items_toggle_without_network() {
        let (_dir, mut app) = app();
        let config = tempfile::tempdir().unwrap();
        app.store_dir = Some(config.path().to_path_buf());
        let theme = config.path().join("lua/themes/gruvbox.lua");
        fs::create_dir_all(theme.parent().unwrap()).unwrap();
        fs::write(&theme, "-- tema").unwrap();

        app.open_store();
        app.store_change_category(1);
        let index = app
            .store_items()
            .iter()
            .position(|(name, _)| *name == "gruvbox")
            .unwrap();
        app.store_cursor = index;
        assert!(app.store_is_installed("gruvbox"));
        assert!(!app.store_is_installed("catppuccin"));

        app.store_activate();
        assert!(app.store_busy().is_none(), "kurulu öğe indirilmez");
        assert!(app.store_is_enabled("gruvbox"));
        let saved = fs::read_to_string(config.path().join("enabled.json")).unwrap();
        assert!(saved.contains("gruvbox"));

        app.store_activate();
        assert!(!app.store_is_enabled("gruvbox"));
    }

    #[test]
    fn store_download_runs_in_background_and_can_be_cancelled() {
        let (_dir, mut app) = app();
        let config = tempfile::tempdir().unwrap();
        app.store_dir = Some(config.path().to_path_buf());
        // Ağsız: bağlantı hemen reddedilir.
        for file in &mut app.store_manifest.files {
            file.url = "http://127.0.0.1:9/yok".into();
        }
        app.open_store();
        app.store_change_category(1);
        app.store_activate();
        assert!(
            app.store_busy().is_some(),
            "kurulu olmayan öğe arka plana gider"
        );
        app.cancel_store_job();
        assert!(app.store_busy().is_none());
        app.tick();
        assert!(
            !config.path().join("lua/themes").exists() || {
                // İptal edilen indirme dosya yazmaz.
                fs::read_dir(config.path().join("lua/themes"))
                    .unwrap()
                    .count()
                    == 0
            }
        );
    }

    #[test]
    fn catalog_playlist_is_visible_and_selectable_from_left_panel() {
        let (dir, mut app) = app();
        let track = app.folders[0].tracks[0].clone();
        let json = format!(
            r#"{{"sets":[{{"name":"Gece"}}],"entities":[{{"name":"song","type":"Parca","value":{{"baslik":"So What","path":"{}"}}}}],"memberships":[{{"entity":"song","set":"Gece"}}]}}"#,
            track.path.display()
        );
        let doc = pmusic_catalog::parse_json(json.as_bytes()).unwrap();
        let flat: Vec<&pmusic_core::Folder> = app.folders.iter().collect();
        app.catalog = Some(pmusic_catalog::build(
            dir.path().join("library.gl"),
            doc,
            dir.path(),
            &flat,
        ));
        assert_eq!(app.left_len(), app.folders.len() + 1);
        app.focus_folders();
        for _ in 0..app.folders.len() {
            app.move_down();
        }
        assert_eq!(app.left_cursor, app.folders.len());
        assert_eq!(app.catalog_view.as_ref().unwrap().0, "Gece");
        assert_eq!(app.current_tracks(), &[track]);
    }

    #[cfg(unix)]
    #[test]
    fn online_search_runs_in_background_and_can_be_cancelled() {
        use std::os::unix::fs::PermissionsExt;

        let (dir, mut app) = app();
        let binary = dir.path().join("slow-yt-dlp");
        fs::write(&binary, "#!/bin/sh\nexec sleep 30\n").unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
        app.set_online_binary(binary);
        app.open_online_search("a song", false);
        let started = Instant::now();
        app.submit_online_search();
        assert!(started.elapsed() < Duration::from_millis(250));
        assert!(app.online_busy);
        assert_eq!(
            app.next_wake(Instant::now()),
            None,
            "arama bitince iş parçacığı döngüyü uyandırır; yoklama gerekmez"
        );
        app.cancel_online_job();
        assert!(!app.online_busy);
        assert_eq!(app.online_state, "cancelling…");
    }

    #[test]
    fn stats_command_view_shows_totals_and_top_tracks() {
        let (_dir, mut app) = app();
        let mut stats = ListenStore::load("").unwrap();
        let now = Local::now();
        stats.start(
            ListenTrack {
                path: "/music/track.mp3".into(),
                name: "Track One".into(),
                artist: "Artist".into(),
                album: "Album".into(),
            },
            now,
        );
        stats.listen(chrono::Duration::seconds(65), now);
        stats.finish(true, now);
        app.listening = Some(stats);
        app.open_stats("all", None);
        let view = app.stats_view.as_ref().unwrap();
        assert_eq!(view.title, "Listening · All Time");
        assert!(view.lines.iter().any(|line| line == "Tracks started   1"));
        assert!(
            view.lines
                .iter()
                // `listen` tek çağrıda en çok 2 sn sayar (Go ile aynı).
                .any(|line| line == "Listening time   0m 02s")
        );
        assert!(
            view.lines
                .iter()
                .any(|line| line.contains("Artist — Track One"))
        );
        app.stats_scroll(50);
        assert!(app.stats_scroll > 0);
        app.close_stats();
        assert!(app.stats_view.is_none());
    }
}
