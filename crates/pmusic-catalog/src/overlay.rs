//! Katalogun yerel dosya ağacına bindirilmiş görünümü.

use crate::document::Document;
use pmusic_core::library::Track;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug, Default)]
pub struct Playlist {
    pub name: String,
    pub tracks: Vec<Track>,
    pub missing: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct EntityInfo {
    pub name: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_ref: String,
    pub type_name: String,
    pub types: Vec<String>,
    pub sets: Vec<String>,
    pub path: String,
    pub track: Option<Track>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnresolvedPath {
    pub entity: String,
    pub path: String,
}

#[derive(Clone, Debug, Default)]
pub struct Overlay {
    pub path: PathBuf,
    pub doc: Document,
    pub playlists: Vec<Playlist>,
    pub entities: Vec<EntityInfo>,
    pub unresolved: Vec<UnresolvedPath>,
    pub mtime: Option<SystemTime>,
    pub(crate) by_path: HashMap<PathBuf, usize>,
    pub(crate) by_name: HashMap<String, usize>,
}

impl Overlay {
    pub fn type_names(&self) -> Vec<String> {
        self.doc
            .types
            .iter()
            .map(|item| item.name.clone())
            .collect()
    }

    pub fn set_names(&self) -> Vec<String> {
        self.doc.sets.iter().map(|item| item.name.clone()).collect()
    }

    pub fn playlist(&self, name: &str) -> Option<&Playlist> {
        self.playlists
            .iter()
            .find(|item| item.name.eq_ignore_ascii_case(name))
    }

    pub fn entity_by_path(&self, path: impl AsRef<Path>) -> Option<&EntityInfo> {
        let path = path.as_ref();
        self.by_path
            .get(path)
            .and_then(|index| self.entities.get(*index))
            .or_else(|| {
                std::path::absolute(path)
                    .ok()
                    .and_then(|abs| self.by_path.get(&abs))
                    .and_then(|index| self.entities.get(*index))
            })
    }

    pub fn search_text(&self, path: impl AsRef<Path>) -> String {
        let Some(info) = self.entity_by_path(path) else {
            return String::new();
        };
        [
            vec![
                info.name.clone(),
                info.title.clone(),
                info.artist.clone(),
                info.album.clone(),
                info.type_name.clone(),
            ],
            info.types.clone(),
            info.sets.clone(),
        ]
        .concat()
        .join(" ")
        .to_lowercase()
    }

    pub fn tracks_of_type(&self, name: &str) -> Option<(String, Vec<Track>, Vec<String>)> {
        let kind = self.doc.find_type(name)?;
        let mut wanted = self.doc.descendants(&kind.name);
        wanted.push(kind.name.clone());
        let mut tracks = Vec::new();
        let mut missing = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for info in &self.entities {
            if !wanted.iter().any(|name| name == &info.type_name) {
                continue;
            }
            let resolved = self.tracks_for_entity(&info.name);
            if resolved.is_empty() {
                missing.push(info.name.clone());
                continue;
            }
            for track in resolved {
                if seen.insert(track.path.clone()) {
                    tracks.push(track);
                }
            }
        }
        Some((kind.name.clone(), tracks, missing))
    }

    pub(crate) fn tracks_for_entity(&self, name: &str) -> Vec<Track> {
        let Some(index) = self.by_name.get(name).copied() else {
            return Vec::new();
        };
        let info = &self.entities[index];
        if let Some(track) = &info.track {
            return vec![track.clone()];
        }
        self.entities
            .iter()
            .filter(|other| other.track.is_some() && other.album_ref == name)
            .filter_map(|other| other.track.clone())
            .collect()
    }
}
