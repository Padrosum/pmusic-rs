//! İsteğe bağlı eklenti/tema/örnek katalog mağazası eşitlemesi.

use pmusic_core::persistence::{self, PersistenceError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};

const RELEASE: &str = "5a5e04212a0462a7de60d62cd1eb3584939f0454";
const CATALOG_RELEASE: &str = "23bb79b9b2abb1a0a3d9f7edc3ee0c247503b386";
pub const MAX_FILE_SIZE: usize = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    pub release: String,
    pub files: Vec<ManifestFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestFile {
    pub name: String,
    pub kind: String,
    pub url: String,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub destination: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub installed: Vec<PathBuf>,
    pub skipped_existing_catalog: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("mağaza manifesti sürümü desteklenmiyor veya eksik")]
    InvalidManifest,
    #[error("{0}: geçersiz tür")]
    InvalidKind(String),
    #[error("{0}: güvenli olmayan hedef yolu")]
    UnsafeDestination(String),
    #[error("{name}: HTTP isteği başarısız: {reason}")]
    Http { name: String, reason: String },
    #[error("{name}: dosya boyutu {size} bayt sınırını aşıyor")]
    TooLarge { name: String, size: usize },
    #[error("{name}: SHA-256 eşleşmedi")]
    HashMismatch { name: String },
    #[error(transparent)]
    Persistence(#[from] PersistenceError),
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("bu derleme ağ desteği olmadan yapıldı (online özelliği kapalı)")]
    Disabled,
    #[error("mağazada böyle bir öğe yok: {0}")]
    UnknownItem(String),
    #[error("indirme iptal edildi")]
    Cancelled,
}

pub fn default_manifest() -> Manifest {
    let files = [
        ("keymaps", "plugin", "plugins/keymaps.lua", "ac244b711ed5fa2fd9bf86d8db4cd908fbc781cf9e367046b07c46aada7abf7d"),
        ("listen-time", "plugin", "plugins/listen-time.lua", "bd3a72300fbc2ed6b96be15ac4084b4d68d2884abcae940a7fb81caf8df76b0f"),
        ("logger", "plugin", "plugins/logger.lua", "6eb806c141abc704df466774b9e2dd3b3ccd77723d5d335dfedeab7792a60706"),
        ("notify-send", "plugin", "plugins/notify-send.lua", "be07ee1ae331e70e89e06635218f80047e8f2f82fae2d82efafa076f81f6eca5"),
        ("stats", "plugin", "plugins/stats.lua", "99e07743dd6f207634d400c938880991af5b21e7bb6506d24618f0ee72894719"),
        ("statusline", "plugin", "plugins/statusline.lua", "32363ff8dc5c056cd7298a571406f651fe9f6ebd2c1b127a7879c5bbb2bf7275"),
        ("theme-scheduler", "plugin", "plugins/theme-scheduler.lua", "1412eaa1bb5e02cf5e45a94f0bf9af2ff5f7713b1e036ef52045bf06a5d7a17a"),
        ("catppuccin", "theme", "themes/catppuccin.lua", "828b8d02f8dc2f633854f20bdebd94b82c19d7a6119b105f548acaed29604e71"),
        ("gruvbox", "theme", "themes/gruvbox.lua", "740135910a17846f702a412f831ade06f926b8ded3ede912b8b446a0c4a14698"),
        ("tokyo-night", "theme", "themes/tokyo-night.lua", "f24145660a1dec773fb0055e88dd9776052cba70cc136417695b7d2e3ea24a85"),
    ].into_iter().map(|(name, kind, file, hash)| ManifestFile {
        name: name.into(), kind: kind.into(),
        url: format!("https://raw.githubusercontent.com/Padrosum/pmusic/{RELEASE}/lua/{file}"),
        sha256: hash.into(), destination: String::new(),
    }).chain(std::iter::once(ManifestFile {
        name: "library".into(), kind: "catalog".into(),
        url: format!("https://raw.githubusercontent.com/Padrosum/pmusic/{CATALOG_RELEASE}/examples/library.gl"),
        sha256: "4c9e2ad1cfb993e5aba0bcdf0e081f938d87081f301eea88120c89a5912a2946".into(),
        destination: String::new(),
    })).collect();
    Manifest {
        version: 1,
        release: RELEASE.into(),
        files,
    }
}

pub fn destination_for(file: &ManifestFile) -> Result<PathBuf, StoreError> {
    let destination = if file.destination.is_empty() {
        match file.kind.as_str() {
            "plugin" => PathBuf::from("lua/plugins").join(format!("{}.lua", file.name)),
            "theme" => PathBuf::from("lua/themes").join(format!("{}.lua", file.name)),
            "catalog" => PathBuf::from("gl").join(format!("{}.gl", file.name)),
            _ => return Err(StoreError::InvalidKind(file.name.clone())),
        }
    } else {
        if !matches!(file.kind.as_str(), "plugin" | "theme" | "catalog") {
            return Err(StoreError::InvalidKind(file.name.clone()));
        }
        PathBuf::from(&file.destination)
    };
    if destination.is_absolute()
        || destination.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(StoreError::UnsafeDestination(file.name.clone()));
    }
    Ok(destination)
}

pub fn sync(config_dir: impl AsRef<Path>) -> Result<SyncReport, StoreError> {
    sync_manifest(config_dir, &default_manifest())
}

/// İndirir, boyut ve SHA-256 doğrular, atomik olarak yazar. Bu işlem yalnızca
/// açık `sync` komutuyla çağrılır; temel oynatma hiçbir ağa çıkmaz.
pub fn sync_manifest(
    config_dir: impl AsRef<Path>,
    manifest: &Manifest,
) -> Result<SyncReport, StoreError> {
    if manifest.version != 1 || manifest.release.trim().is_empty() {
        return Err(StoreError::InvalidManifest);
    }
    let config_dir = config_dir.as_ref();
    let mut report = SyncReport::default();
    let fetch = fetcher()?;
    for file in &manifest.files {
        let relative = destination_for(file)?;
        let seeded = install_file(config_dir, file, &relative, &fetch)?;
        report.installed.push(relative);
        if file.kind == "catalog" && file.name == "library" {
            report.skipped_existing_catalog |= !seeded;
        }
    }
    Ok(report)
}

type Fetch = Box<dyn Fn(&str) -> Result<Vec<u8>, String>>;

/// Tek dosyayı indirir, boyut ve SHA-256 doğrular, atomik olarak yazar.
/// Örnek katalogsa `library.gl` yoksa onu da seed eder; seed edildiyse `true`.
fn install_file(
    config_dir: &Path,
    file: &ManifestFile,
    relative: &Path,
    fetch: &Fetch,
) -> Result<bool, StoreError> {
    let bytes = fetch(&file.url).map_err(|reason| StoreError::Http {
        name: file.name.clone(),
        reason,
    })?;
    write_verified(config_dir, file, relative, &bytes)
}

fn write_verified(
    config_dir: &Path,
    file: &ManifestFile,
    relative: &Path,
    bytes: &[u8],
) -> Result<bool, StoreError> {
    if bytes.len() > MAX_FILE_SIZE {
        return Err(StoreError::TooLarge {
            name: file.name.clone(),
            size: bytes.len(),
        });
    }
    let actual = format!("{:x}", Sha256::digest(bytes));
    if actual != file.sha256.to_lowercase() {
        return Err(StoreError::HashMismatch {
            name: file.name.clone(),
        });
    }
    persistence::write_file_atomic(
        &config_dir.join(relative),
        bytes,
        persistence::PRIVATE_FILE_MODE,
    )?;
    if file.kind == "catalog" && file.name == "library" {
        return seed_library_gl(config_dir, bytes);
    }
    Ok(false)
}

/// Öğenin kurulu dosya yolu (`config_dir` altında).
pub fn item_path(config_dir: &Path, kind: &str, name: &str) -> Result<PathBuf, StoreError> {
    let file = default_manifest()
        .files
        .into_iter()
        .find(|file| file.kind == kind && file.name == name)
        .ok_or_else(|| StoreError::UnknownItem(name.to_string()))?;
    Ok(config_dir.join(destination_for(&file)?))
}

/// Manifestteki tek bir öğeyi indirip kurar; diğer dosyalara dokunmaz.
///
/// `cancelled` indirme bittiğinde `true` ise dosya yazılmaz ve
/// [`StoreError::Cancelled`] döner. (Süren bir HTTP isteği kesilemez; en çok
/// 15 sn zaman aşımıyla biter.)
pub fn install_item(
    config_dir: impl AsRef<Path>,
    manifest: &Manifest,
    kind: &str,
    name: &str,
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<PathBuf, StoreError> {
    use std::sync::atomic::Ordering;
    let config_dir = config_dir.as_ref();
    let file = manifest
        .files
        .iter()
        .find(|file| file.kind == kind && file.name == name)
        .ok_or_else(|| StoreError::UnknownItem(name.to_string()))?;
    let relative = destination_for(file)?;
    if cancelled.load(Ordering::Relaxed) {
        return Err(StoreError::Cancelled);
    }
    let fetch = fetcher()?;
    let bytes = fetch(&file.url).map_err(|reason| StoreError::Http {
        name: file.name.clone(),
        reason,
    })?;
    if cancelled.load(Ordering::Relaxed) {
        return Err(StoreError::Cancelled);
    }
    write_verified(config_dir, file, &relative, &bytes)?;
    Ok(config_dir.join(relative))
}

#[cfg(feature = "net")]
fn fetcher() -> Result<Fetch, StoreError> {
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .build()
        .new_agent();
    Ok(Box::new(move |url: &str| {
        agent
            .get(url)
            .call()
            .map_err(|err| err.to_string())?
            .into_body()
            .read_to_vec()
            .map_err(|err| err.to_string())
    }))
}

#[cfg(not(feature = "net"))]
fn fetcher() -> Result<Fetch, StoreError> {
    Err(StoreError::Disabled)
}

/// Örnek katalog yalnızca kök yapılandırmadaki `library.gl` yoksa seed edilir.
/// Var olan kullanıcı kataloğu hiçbir zaman ezilmez.
pub fn seed_library_gl(config_dir: &Path, bytes: &[u8]) -> Result<bool, StoreError> {
    let dest = config_dir.join("library.gl");
    if dest.exists() {
        return Ok(false);
    }
    persistence::write_file_atomic(&dest, bytes, persistence::PRIVATE_FILE_MODE)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn write_verified_checks_hash_and_seeds_catalog_once() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = b"Parca : tur {}";
        let mut file = ManifestFile {
            name: "library".into(),
            kind: "catalog".into(),
            url: String::new(),
            sha256: format!("{:x}", Sha256::digest(bytes)),
            destination: String::new(),
        };
        let relative = destination_for(&file).unwrap();
        assert!(write_verified(dir.path(), &file, &relative, bytes).unwrap());
        assert!(dir.path().join("gl/library.gl").exists());
        assert_eq!(fs::read(dir.path().join("library.gl")).unwrap(), bytes);
        assert!(
            !write_verified(dir.path(), &file, &relative, bytes).unwrap(),
            "var olan library.gl ezilmez"
        );

        file.sha256 = "00".into();
        assert!(matches!(
            write_verified(dir.path(), &file, &relative, bytes),
            Err(StoreError::HashMismatch { .. })
        ));
    }

    #[test]
    fn item_paths_and_unknown_items() {
        let dir = Path::new("/cfg");
        assert_eq!(
            item_path(dir, "theme", "gruvbox").unwrap(),
            PathBuf::from("/cfg/lua/themes/gruvbox.lua")
        );
        assert!(matches!(
            item_path(dir, "plugin", "yok"),
            Err(StoreError::UnknownItem(_))
        ));
    }

    #[test]
    fn cancelled_install_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let cancelled = std::sync::atomic::AtomicBool::new(true);
        let result = install_item(
            dir.path(),
            &default_manifest(),
            "theme",
            "gruvbox",
            &cancelled,
        );
        assert!(matches!(result, Err(StoreError::Cancelled)));
        assert!(!dir.path().join("lua").exists());
    }

    fn file(name: &str, kind: &str, destination: &str) -> ManifestFile {
        ManifestFile {
            name: name.into(),
            kind: kind.into(),
            url: String::new(),
            sha256: String::new(),
            destination: destination.into(),
        }
    }

    #[test]
    fn destinations_are_kind_based_and_safe() {
        assert_eq!(
            destination_for(&file("x", "plugin", "")).unwrap(),
            PathBuf::from("lua/plugins/x.lua")
        );
        assert_eq!(
            destination_for(&file("x", "theme", "")).unwrap(),
            PathBuf::from("lua/themes/x.lua")
        );
        assert_eq!(
            destination_for(&file("x", "catalog", "")).unwrap(),
            PathBuf::from("gl/x.gl")
        );
        assert!(matches!(
            destination_for(&file("x", "other", "")),
            Err(StoreError::InvalidKind(_))
        ));
        assert!(matches!(
            destination_for(&file("x", "plugin", "../../oops")),
            Err(StoreError::UnsafeDestination(_))
        ));
        assert!(matches!(
            destination_for(&file("x", "plugin", "/tmp/oops")),
            Err(StoreError::UnsafeDestination(_))
        ));
    }

    #[test]
    fn bundled_manifest_has_expected_files() {
        let manifest = default_manifest();
        assert_eq!(manifest.version, 1);
        assert_eq!(manifest.files.len(), 11);
        assert!(
            manifest
                .files
                .iter()
                .any(|file| file.name == "library" && file.kind == "catalog")
        );
    }

    #[test]
    fn sample_catalog_seeds_only_when_user_file_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert!(seed_library_gl(dir.path(), b"sample").unwrap());
        assert_eq!(
            std::fs::read(dir.path().join("library.gl")).unwrap(),
            b"sample"
        );
        assert!(!seed_library_gl(dir.path(), b"replacement").unwrap());
        assert_eq!(
            std::fs::read(dir.path().join("library.gl")).unwrap(),
            b"sample"
        );
    }
}
