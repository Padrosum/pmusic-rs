//! `library.gl` arama konumları ve dönüştürücü seçenekleri.

use crate::convert::Converter;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const FILE_NAME: &str = "library.gl";

#[derive(Clone, Default)]
pub struct Options {
    pub music_dir: PathBuf,
    /// Boşsa kullanıcı yapılandırma dizini altındaki `pmusic` kullanılır.
    pub config_dir: PathBuf,
    /// Boşsa `genlang` alt sürecini çalıştıran varsayılan dönüştürücü kullanılır.
    pub converter: Option<Arc<dyn Converter>>,
}

#[derive(Debug, thiserror::Error)]
pub enum PathError {
    #[error("kullanıcı yapılandırma dizini bulunamadı")]
    ConfigDirUnavailable,
    #[error("katalog yolu denetlenemedi: {path}: {source}")]
    Metadata {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("katalog mutlak yola çevrilemedi: {path}: {source}")]
    Absolute {
        path: PathBuf,
        source: std::io::Error,
    },
}

pub(crate) fn config_catalog_dir() -> Result<PathBuf, PathError> {
    dirs::config_dir()
        .map(|base| base.join("pmusic"))
        .ok_or(PathError::ConfigDirUnavailable)
}

/// Yapılandırmadaki katalog, müzik dizinindekine göre önceliklidir.
/// Dosya yoksa `Ok(None)` döner; dizinler katalog sayılmaz.
pub fn find_path(options: &Options) -> Result<Option<PathBuf>, PathError> {
    let config_dir = if options.config_dir.as_os_str().is_empty() {
        config_catalog_dir()?
    } else {
        options.config_dir.clone()
    };
    let mut candidates = vec![config_dir.join(FILE_NAME)];
    if !options.music_dir.as_os_str().is_empty()
        && !options.music_dir.to_string_lossy().trim().is_empty()
    {
        candidates.push(options.music_dir.join(FILE_NAME));
    }

    for path in candidates {
        match fs::metadata(&path) {
            Ok(metadata) if metadata.is_dir() => continue,
            Ok(_) => {
                return absolute(&path)
                    .map(Some)
                    .map_err(|source| PathError::Absolute { path, source });
            }
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => continue,
            Err(source) => return Err(PathError::Metadata { path, source }),
        }
    }
    Ok(None)
}

pub(crate) fn absolute(path: &Path) -> Result<PathBuf, std::io::Error> {
    std::path::absolute(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_catalog_wins_over_music_catalog() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("config");
        let music = root.path().join("music");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(&music).unwrap();
        fs::write(music.join(FILE_NAME), "cins T\n").unwrap();
        let options = Options {
            music_dir: music.clone(),
            config_dir: config.clone(),
            converter: None,
        };
        assert_eq!(find_path(&options).unwrap(), Some(music.join(FILE_NAME)));

        fs::write(config.join(FILE_NAME), "cins T\n").unwrap();
        assert_eq!(find_path(&options).unwrap(), Some(config.join(FILE_NAME)));
    }

    #[test]
    fn missing_file_and_directory_are_not_catalogs() {
        let root = tempfile::tempdir().unwrap();
        let options = Options {
            config_dir: root.path().join("missing"),
            music_dir: root.path().join("music"),
            converter: None,
        };
        assert_eq!(find_path(&options).unwrap(), None);

        fs::create_dir_all(root.path().join("missing/library.gl")).unwrap();
        assert_eq!(find_path(&options).unwrap(), None);
    }
}
