//! Katalog bulma, dönüştürme ve dosya değişikliği denetimi.

use crate::convert::{ConvertError, Converter, default_converter};
use crate::document::{DocumentError, parse_json};
use crate::overlay::Overlay;
use crate::path::{Options, PathError, find_path};
use crate::resolve::build;
use pmusic_core::library::Folder;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error(transparent)]
    Path(#[from] PathError),
    #[error(transparent)]
    Convert(#[from] ConvertError),
    #[error("{path}: {source}")]
    Document {
        path: PathBuf,
        source: DocumentError,
    },
}

/// `library.gl` varsa dönüştürüp yerel dosyalara bağlar; yoksa `None`.
pub fn load(options: &Options, folders: &[&Folder]) -> Result<Option<Overlay>, LoadError> {
    let Some(path) = find_path(options)? else {
        return Ok(None);
    };
    let converter: std::sync::Arc<dyn Converter> = options
        .converter
        .clone()
        .unwrap_or_else(|| std::sync::Arc::new(default_converter()));
    let bytes = converter.convert_json(&path)?;
    let doc = parse_json(&bytes).map_err(|source| LoadError::Document {
        path: path.clone(),
        source,
    })?;
    let mut overlay = build(path.clone(), doc, &options.music_dir, folders);
    overlay.mtime = std::fs::metadata(&path)
        .ok()
        .and_then(|metadata| metadata.modified().ok());
    Ok(Some(overlay))
}

impl Overlay {
    /// Yeni tarama sonucuna göre tekrar eşleştirir; GenLang'i yeniden çalıştırmaz.
    pub fn resolve(&self, music_dir: impl AsRef<std::path::Path>, folders: &[&Folder]) -> Overlay {
        let mut next = build(self.path.clone(), self.doc.clone(), music_dir, folders);
        next.mtime = self.mtime;
        next
    }

    pub fn file_changed(&self) -> bool {
        let Some(expected) = self.mtime else {
            return true;
        };
        std::fs::metadata(&self.path)
            .ok()
            .and_then(|metadata| metadata.modified().ok())
            != Some(expected)
    }

    pub fn missing(&self) -> bool {
        !self.path.exists()
    }
}
