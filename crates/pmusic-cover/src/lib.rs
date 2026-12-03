//! Kapak görseli bulma ve chafa sembol satırlarına dönüştürme.
//!
//! Arama sırası Go `internal/cover` ile aynı: gömülü resim → klasör kapağı →
//! iTunes araması ve yerel önbellek. İnternet yalnızca açıkça `resolve` edilince.

use lofty::prelude::TaggedFileExt;
use sha1::{Digest, Sha1};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Embedded,
    Folder,
    Cache,
    Online,
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Embedded => "embedded",
            Self::Folder => "folder file",
            Self::Cache => "cache",
            Self::Online => "iTunes",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Art {
    pub path: PathBuf,
    pub data: Vec<u8>,
    pub source: Source,
}

#[derive(Debug, thiserror::Error)]
pub enum CoverError {
    #[error("no cover art found")]
    NotFound,
    #[error("no embedded or folder art, and no metadata to search online")]
    NoMetadata,
    #[error("chafa is not installed")]
    NoChafa,
    #[error("cover area is too small ({0}x{1})")]
    TooSmall(u16, u16),
    #[error("iTunes search failed: {0}")]
    Http(String),
    #[error("chafa failed: {0}")]
    Render(String),
}

pub fn default_cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(dirs::cache_dir)
        .or_else(|| dirs::home_dir().map(|home| home.join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("pmusic/covers")
}

pub fn resolve(
    track_path: &Path,
    artist: &str,
    album: &str,
    cache_dir: Option<&Path>,
) -> Result<Art, CoverError> {
    if let Ok(art) = resolve_local(track_path) {
        return Ok(art);
    }
    let cache = cache_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(default_cache_dir);
    online(artist, album, &cache)
}

/// Yalnız gömülü ve klasör kapağına bakar; ağa çıkmaz.
///
/// Arka planda kapak hazırlayan çağıranlar bunu kullanır: kullanıcı istemeden
/// iTunes'a istek gitmez.
pub fn resolve_local(track_path: &Path) -> Result<Art, CoverError> {
    embedded(track_path).or_else(|_| folder_file(track_path))
}

fn embedded(track_path: &Path) -> Result<Art, CoverError> {
    let tagged = lofty::read_from_path(track_path).map_err(|_| CoverError::NotFound)?;
    let tag = tagged
        .primary_tag()
        .or_else(|| tagged.first_tag())
        .ok_or(CoverError::NotFound)?;
    let picture = tag.pictures().first().ok_or(CoverError::NotFound)?;
    Ok(Art {
        path: PathBuf::from("embedded"),
        data: picture.data().to_vec(),
        source: Source::Embedded,
    })
}

fn folder_file(track_path: &Path) -> Result<Art, CoverError> {
    for name in ["cover", "folder", "front", "albumart", "album"] {
        for extension in ["jpg", "jpeg", "png", "webp"] {
            let path = track_path
                .parent()
                .unwrap_or(Path::new("."))
                .join(format!("{name}.{extension}"));
            if path.is_file()
                && let Ok(data) = std::fs::read(&path)
            {
                return Ok(Art {
                    path,
                    data,
                    source: Source::Folder,
                });
            }
        }
    }
    Err(CoverError::NotFound)
}

#[derive(serde::Deserialize)]
struct SearchResponse {
    #[serde(default)]
    results: Vec<SearchItem>,
}
#[derive(serde::Deserialize)]
struct SearchItem {
    #[serde(rename = "artworkUrl100", default)]
    artwork_url: String,
}

fn online(artist: &str, album: &str, cache_dir: &Path) -> Result<Art, CoverError> {
    if artist.trim().is_empty() && album.trim().is_empty() {
        return Err(CoverError::NoMetadata);
    }
    let key = format!(
        "{}|{}",
        artist.trim().to_lowercase(),
        album.trim().to_lowercase()
    );
    let hash = format!("{:x}", Sha1::digest(key.as_bytes()));
    let cache_path = cache_dir.join(format!("{hash}.jpg"));
    if let Ok(data) = std::fs::read(&cache_path) {
        return Ok(Art {
            path: cache_path,
            data,
            source: Source::Cache,
        });
    }
    let term = format!("{} {}", artist.trim(), album.trim())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("+");
    let body = http_get(&format!(
        "https://itunes.apple.com/search?term={term}&media=music&entity=album&limit=1"
    ))?;
    if body.len() > 1 << 20 {
        return Err(CoverError::Http("search response too large".into()));
    }
    let found: SearchResponse =
        serde_json::from_slice(&body).map_err(|err| CoverError::Http(err.to_string()))?;
    let url = found
        .results
        .first()
        .map(|item| item.artwork_url.replacen("100x100", "600x600", 1))
        .filter(|url| !url.is_empty())
        .ok_or(CoverError::NotFound)?;
    let data = http_get(&url)?;
    if data.len() > 5 << 20 {
        return Err(CoverError::Http("cover exceeds 5 MiB".into()));
    }
    if std::fs::create_dir_all(cache_dir).is_ok() {
        let _ = std::fs::write(&cache_path, &data);
    }
    Ok(Art {
        path: cache_path,
        data,
        source: Source::Online,
    })
}

#[cfg(feature = "net")]
fn http_get(url: &str) -> Result<Vec<u8>, CoverError> {
    ureq::get(url)
        .call()
        .map_err(|err| CoverError::Http(err.to_string()))?
        .into_body()
        .read_to_vec()
        .map_err(|err| CoverError::Http(err.to_string()))
}

#[cfg(not(feature = "net"))]
fn http_get(_url: &str) -> Result<Vec<u8>, CoverError> {
    Err(CoverError::Http(
        "online features were not compiled into this build".into(),
    ))
}

/// chafa `symbols` çıktısını escape kodlarını ayıklayıp ratatui metnine verir.
pub fn render(art: &Art, width: u16, height: u16) -> Result<Vec<String>, CoverError> {
    if width < 4 || height < 2 {
        return Err(CoverError::TooSmall(width, height));
    }
    let chafa = std::env::var_os("CHAFA")
        .map(PathBuf::from)
        .or_else(|| find_in_path("chafa"))
        .ok_or(CoverError::NoChafa)?;
    let mut child = Command::new(chafa)
        .args([
            "--format",
            "symbols",
            "--colors",
            "full",
            "--size",
            &format!("{width}x{height}"),
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| CoverError::Render(err.to_string()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(&art.data)
            .map_err(|err| CoverError::Render(err.to_string()))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|err| CoverError::Render(err.to_string()))?;
    if !output.status.success() {
        return Err(CoverError::Render(output.status.to_string()));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(strip_ansi(&text).lines().map(str::to_string).collect())
}

fn find_in_path(binary: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(binary))
        .find(|candidate| candidate.is_file())
}

fn strip_ansi(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == 0x1b && bytes.get(index + 1) == Some(&b'[') {
            index += 2;
            while index < bytes.len() && !(0x40..=0x7e).contains(&bytes[index]) {
                index += 1;
            }
            index = (index + 1).min(bytes.len());
        } else {
            let rest = &input[index..];
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            index += ch.len_utf8();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_cover_file_next_to_track_before_network() {
        let dir = tempfile::tempdir().unwrap();
        let track = dir.path().join("song.mp3");
        let cover = dir.path().join("cover.jpg");
        std::fs::write(&track, b"not audio").unwrap();
        std::fs::write(&cover, b"image bytes").unwrap();
        let art = resolve(&track, "", "", None).unwrap();
        assert_eq!(art.path, cover);
        assert_eq!(art.source, Source::Folder);
    }

    #[test]
    fn local_resolution_uses_folder_art_only() {
        let dir = tempfile::tempdir().unwrap();
        let track = dir.path().join("song.mp3");
        std::fs::write(&track, b"not audio").unwrap();
        assert!(matches!(resolve_local(&track), Err(CoverError::NotFound)));
        std::fs::write(dir.path().join("cover.png"), b"image bytes").unwrap();
        let art = resolve_local(&track).unwrap();
        assert_eq!(art.source, Source::Folder);
    }

    #[test]
    fn missing_art_without_metadata_is_offline_error() {
        let dir = tempfile::tempdir().unwrap();
        let track = dir.path().join("song.mp3");
        std::fs::write(&track, b"not audio").unwrap();
        assert!(matches!(
            resolve(&track, "", "", None),
            Err(CoverError::NoMetadata)
        ));
    }

    #[test]
    fn strips_ansi_but_keeps_art_symbols() {
        assert_eq!(strip_ansi("\x1b[38;2;1;2;3m█x\x1b[0m"), "█x");
    }
}
