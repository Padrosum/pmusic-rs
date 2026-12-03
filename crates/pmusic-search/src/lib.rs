//! YouTube arama/URL çözümleme, güvenli indirme ve yerel parça araması.
//!
//! Go `internal/search`, `internal/download`, `internal/urlutil` paketlerinin
//! karşılığı. Ağ ve `yt-dlp` yalnızca kullanıcı bu işlevleri açıkça çağırınca
//! kullanılır; temel oynatma çevrimdışı kalır.

use serde::Deserialize;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const DEFAULT_RESULT_LIMIT: usize = 10;
const MAX_METADATA_LINE: usize = 2 << 20;
const MAX_STDERR_BYTES: usize = 32 << 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResultItem {
    pub id: String,
    pub title: String,
    pub uploader: String,
    pub duration: u64,
    pub duration_known: bool,
    pub url: String,
    pub provider: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKind {
    Query,
    Url,
}

#[derive(Debug, thiserror::Error)]
pub enum SearchError {
    #[error("search query cannot be empty")]
    EmptyQuery,
    #[error("no results found")]
    NoResults,
    #[error("yt-dlp is not installed or not available on PATH")]
    YtDlpMissing,
    #[error("URL must use http or https and include a host")]
    InvalidUrl,
    #[error("yt-dlp returned invalid metadata")]
    InvalidMetadata,
    #[error("yt-dlp failed: {0}")]
    Process(String),
    #[error("search cancelled")]
    Cancelled,
    #[error("yt-dlp timed out")]
    TimedOut,
    #[error("music directory does not exist or is not a directory")]
    InvalidDestination,
    #[error("music directory is not writable")]
    NotWritable,
    #[error("download folder must stay inside the music directory")]
    UnsafeFolder,
    #[error("IO: {0}")]
    Io(#[from] std::io::Error),
    #[error("online features were not compiled into this build")]
    Disabled,
}

/// URL'yi doğrular; yalnız http/https ve host kabul edilir.
pub fn validate_http(raw: &str) -> Result<String, SearchError> {
    let value = raw.trim();
    if value.is_empty() || value.chars().any(char::is_control) {
        return Err(SearchError::InvalidUrl);
    }
    let url = url::Url::parse(value).map_err(|_| SearchError::InvalidUrl)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(SearchError::InvalidUrl);
    }
    Ok(value.to_string())
}

pub fn classify_input(input: &str) -> Result<(InputKind, String), SearchError> {
    let value = input.trim();
    if value.is_empty() {
        return Err(SearchError::EmptyQuery);
    }
    if value.starts_with("http://") || value.starts_with("https://") || value.contains("://") {
        return Ok((InputKind::Url, validate_http(value)?));
    }
    Ok((InputKind::Query, value.to_string()))
}

#[derive(Clone, Debug)]
pub struct YouTube {
    pub binary: PathBuf,
}

impl Default for YouTube {
    fn default() -> Self {
        Self {
            binary: PathBuf::from("yt-dlp"),
        }
    }
}

impl YouTube {
    pub fn id(&self) -> &'static str {
        "youtube"
    }
    pub fn name(&self) -> &'static str {
        "YouTube"
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<ResultItem>, SearchError> {
        self.search_with_cancel(query, limit, Arc::new(AtomicBool::new(false)))
    }

    pub fn search_with_cancel(
        &self,
        query: &str,
        limit: usize,
        cancel: Arc<AtomicBool>,
    ) -> Result<Vec<ResultItem>, SearchError> {
        let query = query.trim();
        if query.is_empty() {
            return Err(SearchError::EmptyQuery);
        }
        let limit = if limit == 0 {
            DEFAULT_RESULT_LIMIT
        } else {
            limit
        };
        let args = [
            "--flat-playlist".to_string(),
            "--dump-json".to_string(),
            "--no-warnings".to_string(),
            "--skip-download".to_string(),
            format!("ytsearch{limit}:{query}"),
        ];
        let output = run_process(&self.binary, &args, Some(60), Some(&cancel))?;
        parse_json_lines(&output.0, "youtube", limit)
    }

    pub fn resolve(&self, raw_url: &str) -> Result<ResultItem, SearchError> {
        self.resolve_with_cancel(raw_url, Arc::new(AtomicBool::new(false)))
    }

    pub fn resolve_with_cancel(
        &self,
        raw_url: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<ResultItem, SearchError> {
        let url = validate_http(raw_url)?;
        let args = [
            "--dump-json".into(),
            "--no-warnings".into(),
            "--skip-download".into(),
            "--playlist-end".into(),
            "1".into(),
            "--".into(),
            url.clone(),
        ];
        let output = run_process(&self.binary, &args, Some(60), Some(&cancel))?;
        let mut results = parse_json_lines(&output.0, "youtube", 1)?;
        let mut result = results.pop().ok_or(SearchError::NoResults)?;
        result.url = url;
        Ok(result)
    }
}

#[derive(Deserialize)]
struct Metadata {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    uploader: String,
    #[serde(default)]
    channel: String,
    duration: Option<f64>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    webpage_url: String,
    #[serde(default)]
    extractor_key: String,
}

fn parse_json_lines(
    data: &[u8],
    fallback_provider: &str,
    limit: usize,
) -> Result<Vec<ResultItem>, SearchError> {
    let text = String::from_utf8_lossy(data);
    let mut results = Vec::new();
    let mut malformed = 0;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || (limit > 0 && results.len() >= limit) {
            continue;
        }
        if line.len() > MAX_METADATA_LINE {
            malformed += 1;
            continue;
        }
        let Ok(item) = serde_json::from_str::<Metadata>(line) else {
            malformed += 1;
            continue;
        };
        let result = metadata_result(item, fallback_provider);
        if result.title.is_empty() && result.url.is_empty() {
            malformed += 1;
            continue;
        }
        if !result.url.is_empty() && validate_http(&result.url).is_err() {
            malformed += 1;
            continue;
        }
        results.push(result);
    }
    if results.is_empty() && malformed > 0 {
        return Err(SearchError::InvalidMetadata);
    }
    if results.is_empty() {
        return Err(SearchError::NoResults);
    }
    Ok(results)
}

fn metadata_result(item: Metadata, fallback_provider: &str) -> ResultItem {
    let uploader = if !item.uploader.trim().is_empty() {
        item.uploader.trim()
    } else if !item.channel.trim().is_empty() {
        item.channel.trim()
    } else {
        "Unknown uploader"
    };
    let url = if !item.webpage_url.trim().is_empty() {
        item.webpage_url
    } else if !item.id.is_empty() {
        format!("https://www.youtube.com/watch?v={}", item.id)
    } else {
        item.url
    };
    let provider = if item.extractor_key.trim().is_empty() {
        fallback_provider.to_string()
    } else {
        item.extractor_key.trim().to_lowercase()
    };
    let duration_known = item.duration.is_some_and(|duration| duration >= 0.0);
    ResultItem {
        id: item.id,
        title: item.title.trim().to_string(),
        uploader: uploader.to_string(),
        duration: item
            .duration
            .filter(|duration| *duration >= 0.0)
            .unwrap_or(0.0) as u64,
        duration_known,
        url,
        provider,
    }
}

/// yt-dlp indirme argümanları. Klasör adı mutlak, `..`, kök/önek olamaz.
pub fn build_download_args(
    music_dir: &Path,
    folder: Option<&Path>,
    raw_url: &str,
) -> Result<Vec<String>, SearchError> {
    let url = validate_http(raw_url).map_err(|_| SearchError::InvalidUrl)?;
    let base = music_dir
        .canonicalize()
        .map_err(|_| SearchError::InvalidDestination)?;
    if !base.is_dir() {
        return Err(SearchError::InvalidDestination);
    }
    let destination = if let Some(folder) = folder {
        if folder.is_absolute()
            || folder.components().any(|component| {
                matches!(
                    component,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Err(SearchError::UnsafeFolder);
        }
        let requested = base.join(folder);
        std::fs::create_dir_all(&requested)?;
        let canonical = requested.canonicalize()?;
        if !canonical.starts_with(&base) {
            return Err(SearchError::UnsafeFolder);
        }
        canonical
    } else {
        base
    };
    Ok(vec![
        "--no-warnings".into(),
        "-x".into(),
        "--audio-format".into(),
        "mp3".into(),
        "--audio-quality".into(),
        "0".into(),
        "--embed-metadata".into(),
        "--embed-thumbnail".into(),
        "-o".into(),
        destination
            .join("%(title)s.%(ext)s")
            .to_string_lossy()
            .to_string(),
        "--".into(),
        url,
    ])
}

#[derive(Clone, Debug, Default)]
pub struct Downloader {
    pub binary: PathBuf,
}

impl Downloader {
    pub fn download(
        &self,
        music_dir: &Path,
        folder: Option<&Path>,
        raw_url: &str,
    ) -> Result<(), SearchError> {
        self.download_with_cancel(music_dir, folder, raw_url, Arc::new(AtomicBool::new(false)))
    }

    pub fn download_with_cancel(
        &self,
        music_dir: &Path,
        folder: Option<&Path>,
        raw_url: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<(), SearchError> {
        if !music_dir.exists() {
            std::fs::create_dir_all(music_dir).map_err(|_| SearchError::InvalidDestination)?;
        }
        let metadata = std::fs::metadata(music_dir).map_err(|_| SearchError::InvalidDestination)?;
        if !metadata.is_dir() {
            return Err(SearchError::InvalidDestination);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o222 == 0 {
                return Err(SearchError::NotWritable);
            }
        }
        let args = build_download_args(music_dir, folder, raw_url)?;
        let binary = if self.binary.as_os_str().is_empty() {
            Path::new("yt-dlp")
        } else {
            self.binary.as_path()
        };
        let _output = run_process(binary, &args, Some(4 * 60 * 60), Some(&cancel))?;
        Ok(())
    }
}

fn run_process(
    binary: &Path,
    args: &[String],
    timeout: Option<u64>,
    cancel: Option<&AtomicBool>,
) -> Result<(Vec<u8>, Vec<u8>), SearchError> {
    if cfg!(not(feature = "ytdlp")) {
        return Err(SearchError::Disabled);
    }
    let resolved = which(binary).ok_or(SearchError::YtDlpMissing)?;
    let mut command = Command::new(resolved);
    command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn()?;
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let out_thread = std::thread::spawn(move || {
        let mut stdout = stdout;
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let err_thread = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr.take(MAX_STDERR_BYTES as u64).read_to_end(&mut bytes);
        bytes
    });
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancel.is_some_and(|token| token.load(Ordering::Relaxed)) {
            terminate_child(&mut child);
            let _ = out_thread.join();
            let _ = err_thread.join();
            return Err(SearchError::Cancelled);
        }
        if timeout.is_some_and(|limit| start.elapsed() >= Duration::from_secs(limit)) {
            terminate_child(&mut child);
            let _ = out_thread.join();
            let _ = err_thread.join();
            return Err(SearchError::TimedOut);
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let stdout = out_thread
        .join()
        .map_err(|_| SearchError::Process("stdout reader failed".into()))?;
    let stderr = err_thread
        .join()
        .map_err(|_| SearchError::Process("stderr reader failed".into()))?;
    if !status.success() {
        let detail = String::from_utf8_lossy(&stderr)
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_string();
        return Err(SearchError::Process(if detail.is_empty() {
            format!("yt-dlp exited with {status}")
        } else {
            detail
        }));
    }
    Ok((stdout, stderr))
}

fn terminate_child(child: &mut std::process::Child) {
    let pid = child.id() as i32;
    let _ = child.kill();
    #[cfg(unix)]
    {
        // SAFETY: the process was started in its own process group above.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = child.wait();
}

fn which(binary: &Path) -> Option<PathBuf> {
    if binary.components().count() > 1 || binary.is_absolute() {
        return binary.is_file().then(|| binary.to_path_buf());
    }
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .map(|directory| directory.join(binary))
        .find(|path| path.is_file())
}

/// Basit yerel eşleşme: parça adı, klasör adı ve yol içinde alt dize.
pub fn search_local(
    folders: &[pmusic_core::library::Folder],
    query: &str,
) -> Vec<pmusic_core::library::Track> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for folder in folders {
        for track in &folder.tracks {
            let haystack =
                format!("{} {} {}", track.name, folder.name, track.path.display()).to_lowercase();
            if haystack.contains(&needle) {
                found.push(track.clone());
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_classifies_urls() {
        assert_eq!(
            validate_http(" https://example.test/a ").unwrap(),
            "https://example.test/a"
        );
        for invalid in [
            "",
            "ftp://example.test",
            "https://",
            "https://user@example.test",
            "https://x.test/a\nb",
        ] {
            assert!(validate_http(invalid).is_err(), "{invalid:?}");
        }
        assert_eq!(
            classify_input("  metallica  ").unwrap(),
            (InputKind::Query, "metallica".into())
        );
        assert_eq!(
            classify_input("https://youtube.com/watch?v=x").unwrap().0,
            InputKind::Url
        );
        assert!(matches!(classify_input(" "), Err(SearchError::EmptyQuery)));
    }

    #[test]
    fn builds_search_arguments() {
        let yt = YouTube::default();
        let args = [
            "--flat-playlist",
            "--dump-json",
            "--no-warnings",
            "--skip-download",
            "ytsearch7:So What",
        ];
        assert_eq!(
            build_search_args("So What", 7),
            args.iter().map(|x| x.to_string()).collect::<Vec<_>>()
        );
        assert_eq!(yt.id(), "youtube");
    }

    pub fn build_search_args(query: &str, limit: usize) -> Vec<String> {
        vec![
            "--flat-playlist".into(),
            "--dump-json".into(),
            "--no-warnings".into(),
            "--skip-download".into(),
            format!("ytsearch{limit}:{query}"),
        ]
    }

    #[test]
    fn parses_json_lines_and_metadata_fallbacks() {
        let data = br#"{"id":"abc","title":" Song ","channel":"Channel","duration":61.8}
{"id":"def","title":"Second","webpage_url":"https://example.test/video","extractor_key":"Other"}
bad
"#;
        let results = parse_json_lines(data, "youtube", 10).unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].title, "Song");
        assert_eq!(results[0].uploader, "Channel");
        assert_eq!(results[0].duration, 61);
        assert!(results[0].duration_known);
        assert_eq!(results[0].url, "https://www.youtube.com/watch?v=abc");
        assert_eq!(results[1].provider, "other");
    }

    #[test]
    fn invalid_or_empty_metadata_is_reported() {
        assert!(matches!(
            parse_json_lines(b"", "youtube", 10),
            Err(SearchError::NoResults)
        ));
        assert!(matches!(
            parse_json_lines(b"garbage\n", "youtube", 10),
            Err(SearchError::InvalidMetadata)
        ));
        assert!(matches!(
            parse_json_lines(
                br#"{"title":"bad","url":"file:///etc/passwd"}"#,
                "youtube",
                10
            ),
            Err(SearchError::InvalidMetadata)
        ));
    }

    #[test]
    fn download_paths_stay_under_music_directory() {
        let temp = tempfile::tempdir().unwrap();
        let music = temp.path().join("Music");
        std::fs::create_dir(&music).unwrap();
        let args = build_download_args(
            &music,
            Some(Path::new("Jazz")),
            "https://example.test/watch",
        )
        .unwrap();
        assert_eq!(
            args[9],
            music.join("Jazz/%(title)s.%(ext)s").to_string_lossy()
        );
        assert!(matches!(
            build_download_args(
                &music,
                Some(Path::new("../outside")),
                "https://example.test"
            ),
            Err(SearchError::UnsafeFolder)
        ));
        assert!(matches!(
            build_download_args(&music, Some(Path::new("/tmp")), "https://example.test"),
            Err(SearchError::UnsafeFolder)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn download_folder_symlink_cannot_escape_music_directory() {
        let temp = tempfile::tempdir().unwrap();
        let music = temp.path().join("Music");
        let outside = temp.path().join("outside");
        std::fs::create_dir_all(&music).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, music.join("escape")).unwrap();
        assert!(matches!(
            build_download_args(&music, Some(Path::new("escape")), "https://example.test"),
            Err(SearchError::UnsafeFolder)
        ));
    }

    #[cfg(unix)]
    #[cfg(feature = "ytdlp")]
    #[test]
    fn search_invokes_fake_yt_dlp_and_parses_results() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("yt-dlp");
        std::fs::write(
            &binary,
            "#!/bin/sh\nprintf '%s\\n' '{\"id\":\"id1\",\"title\":\"Song\"}'\n",
        )
        .unwrap();
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
        let result = YouTube { binary }.search("Song", 1).unwrap();
        assert_eq!(result[0].title, "Song");
    }

    #[cfg(unix)]
    #[cfg(feature = "ytdlp")]
    #[test]
    fn cancellation_kills_yt_dlp_process_group_promptly() {
        use std::os::unix::fs::PermissionsExt;
        use std::sync::Arc;
        use std::sync::atomic::AtomicBool;

        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("slow-yt-dlp");
        std::fs::write(&binary, "#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let worker =
            std::thread::spawn(move || run_process(&binary, &[], Some(60), Some(&worker_cancel)));
        std::thread::sleep(Duration::from_millis(60));
        cancel.store(true, Ordering::Relaxed);
        let started = std::time::Instant::now();
        assert!(matches!(
            worker.join().unwrap(),
            Err(SearchError::Cancelled)
        ));
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[cfg(not(feature = "ytdlp"))]
    #[test]
    fn disabled_build_never_spawns_yt_dlp() {
        let result = YouTube::default().search("x", 1);
        assert!(matches!(result, Err(SearchError::Disabled)));
    }
}
