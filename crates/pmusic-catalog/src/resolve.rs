//! Katalog varlıklarını yerel parçalara bağlama.

use crate::document::Document;
use crate::overlay::{EntityInfo, Overlay, Playlist, UnresolvedPath};
use crate::value::{
    entity_artist, entity_path, entity_title, object_value, ref_name, string_field,
};
use pmusic_core::library::{Folder, Track};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Default)]
struct LibraryIndex {
    by_path: HashMap<PathBuf, Track>,
    by_base: HashMap<String, Vec<Track>>,
    by_title: HashMap<String, Vec<Track>>,
    music_dir: PathBuf,
}

impl LibraryIndex {
    fn new(music_dir: &Path, folders: &[&Folder]) -> Self {
        let mut index = Self {
            music_dir: music_dir.to_path_buf(),
            ..Self::default()
        };
        for folder in folders {
            for track in &folder.tracks {
                index.add(track.clone());
            }
        }
        index
    }

    fn add(&mut self, track: Track) {
        self.by_path.insert(track.path.clone(), track.clone());
        if let Ok(abs) = std::path::absolute(&track.path) {
            self.by_path.insert(abs, track.clone());
        }
        let base = track
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        self.by_base.entry(base).or_default().push(track.clone());
        self.by_title
            .entry(track.name.to_lowercase())
            .or_default()
            .push(track);
    }

    fn match_entity(&self, declared: &str, title: &str) -> Option<Track> {
        self.match_path(declared).or_else(|| {
            let title = title.trim().to_lowercase();
            let matches = self.by_title.get(&title)?;
            (matches.len() == 1).then(|| matches[0].clone())
        })
    }

    fn match_path(&self, declared: &str) -> Option<Track> {
        let declared = declared.trim();
        if declared.is_empty() {
            return None;
        }
        let path = PathBuf::from(declared);
        let mut candidates = vec![path.clone()];
        if !path.is_absolute() && !self.music_dir.as_os_str().is_empty() {
            candidates.push(self.music_dir.join(&path));
        }
        for candidate in candidates {
            let clean = candidate;
            if let Some(track) = self.by_path.get(&clean) {
                return Some(track.clone());
            }
            if let Ok(abs) = std::path::absolute(&clean)
                && let Some(track) = self.by_path.get(&abs)
            {
                return Some(track.clone());
            }
            let base = clean
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if let Some(matches) = self.by_base.get(&base)
                && matches.len() == 1
            {
                return Some(matches[0].clone());
            }
        }
        None
    }
}

/// Belgeyi yerel kütüphaneye eşleştirip overlay kurar.
pub fn build(
    path: impl Into<PathBuf>,
    doc: Document,
    music_dir: impl AsRef<Path>,
    folders: &[&Folder],
) -> Overlay {
    let path = path.into();
    let index = LibraryIndex::new(music_dir.as_ref(), folders);
    let entities_by_name: HashMap<String, String> = doc
        .entities
        .iter()
        .map(|entity| {
            (
                entity.name.clone(),
                entity_title(object_value(&entity.value), &entity.name),
            )
        })
        .collect();
    let mut overlay = Overlay {
        path,
        doc,
        playlists: Vec::new(),
        entities: Vec::new(),
        unresolved: Vec::new(),
        mtime: None,
        by_path: HashMap::new(),
        by_name: HashMap::new(),
    };

    for entity in &overlay.doc.entities {
        let object = object_value(&entity.value);
        let title = entity_title(object, &entity.name);
        let declared_path = entity_path(object).to_string();
        let track = index.match_entity(&declared_path, &title);
        let album_ref = ref_name(object.and_then(|o| o.get("album")));
        let album = if !album_ref.is_empty() {
            entities_by_name
                .get(&album_ref)
                .cloned()
                .unwrap_or_else(|| album_ref.clone())
        } else {
            string_field(object, &["album_adi", "album_name"]).to_string()
        };
        let info = EntityInfo {
            name: entity.name.clone(),
            title,
            artist: entity_artist(object),
            album,
            album_ref,
            type_name: entity.entity_type.clone().unwrap_or_default(),
            types: overlay.doc.types_of(&entity.name),
            sets: overlay.doc.sets_of(&entity.name),
            path: track
                .as_ref()
                .map(|t| t.path.to_string_lossy().to_string())
                .unwrap_or(declared_path.clone()),
            track,
        };
        if info.track.is_none() {
            overlay.unresolved.push(UnresolvedPath {
                entity: info.name.clone(),
                path: declared_path,
            });
        }
        overlay.entities.push(info);
    }

    for i in 0..overlay.entities.len() {
        let info = &overlay.entities[i];
        overlay.by_name.insert(info.name.clone(), i);
        if let Some(track) = &info.track {
            overlay.by_path.insert(track.path.clone(), i);
            if let Ok(abs) = std::path::absolute(&track.path) {
                overlay.by_path.insert(abs, i);
            }
        }
    }

    for set in &overlay.doc.sets {
        let mut playlist = Playlist {
            name: set.name.clone(),
            tracks: Vec::new(),
            missing: Vec::new(),
        };
        let mut seen = HashSet::new();
        for member in overlay.doc.members(&set.name) {
            let tracks = overlay.tracks_for_entity(&member);
            if tracks.is_empty() {
                playlist.missing.push(member);
                continue;
            }
            for track in tracks {
                if seen.insert(track.path.clone()) {
                    playlist.tracks.push(track);
                }
            }
        }
        overlay.playlists.push(playlist);
    }
    overlay
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::parse_json;
    use std::fs;

    const DOC: &str = r#"{
      "types":[{"kind":"cins","name":"Medya"},{"kind":"tur","name":"Album","parent":"Medya"},{"kind":"tur","name":"Parca","parent":"Medya"}],
      "sets":[{"name":"Favoriler"},{"name":"Eksik"}],
      "entities":[
        {"name":"album_1","type":"Album","value":{"baslik":"Gece Yürüyüşü","sanatci":"Padros"}},
        {"name":"track_1","type":"Parca","value":{"baslik":"İlk Işık","sanatci":"Padros","album":{"$ref":"album_1"},"path":"Jazz/ilk-isik.mp3"}},
        {"name":"track_2","type":"Parca","value":{"baslik":"Yağmur","album":{"$ref":"album_1"},"path":"yok.mp3"}},
        {"name":"track_3","type":"Parca","value":{"baslik":"So What","path":""}}
      ],
      "memberships":[{"entity":"album_1","set":"Favoriler"},{"entity":"track_1","set":"Favoriler"},{"entity":"track_2","set":"Eksik"}]
    }"#;

    fn fixture() -> (tempfile::TempDir, Folder, Vec<Track>) {
        let temp = tempfile::tempdir().unwrap();
        let music = temp.path().join("music");
        let jazz = music.join("Jazz");
        fs::create_dir_all(&jazz).unwrap();
        let path = jazz.join("ilk-isik.mp3");
        fs::write(&path, b"").unwrap();
        let track = Track {
            name: "ilk-isik".into(),
            path,
            ext: ".mp3".into(),
        };
        let folder = Folder {
            name: "Jazz".into(),
            path: jazz,
            tracks: vec![track.clone()],
            children: Vec::new(),
        };
        (temp, folder, vec![track])
    }

    #[test]
    fn resolves_paths_reports_unmatched_and_expands_album_sets() {
        let (temp, folder, tracks) = fixture();
        let doc = parse_json(DOC.as_bytes()).unwrap();
        let overlay = build(
            "/tmp/library.gl",
            doc,
            temp.path().join("music"),
            &[&folder],
        );
        assert_eq!(overlay.unresolved.len(), 3);

        let favorites = overlay.playlist("favoriler").unwrap();
        assert_eq!(favorites.tracks.len(), 1);
        assert_eq!(favorites.tracks[0], tracks[0]);
        assert!(favorites.missing.is_empty());

        let (name, resolved, missing) = overlay.tracks_of_type("Parca").unwrap();
        assert_eq!(name, "Parca");
        assert_eq!(resolved, tracks);
        assert_eq!(missing, ["track_2", "track_3"]);
    }

    #[test]
    fn overlay_search_text_includes_catalog_title_artist_type_and_sets() {
        let (temp, folder, tracks) = fixture();
        let overlay = build(
            "/tmp/library.gl",
            parse_json(DOC.as_bytes()).unwrap(),
            temp.path().join("music"),
            &[&folder],
        );
        let text = overlay.search_text(&tracks[0].path);
        for expected in ["padros", "parca", "favoriler"] {
            assert!(text.contains(expected), "{expected:?} yok: {text}");
        }
    }

    #[test]
    fn title_fallback_only_matches_unique_names() {
        let temp = tempfile::tempdir().unwrap();
        let music = temp.path().join("music");
        fs::create_dir_all(music.join("A")).unwrap();
        fs::create_dir_all(music.join("B")).unwrap();
        let a = Track {
            name: "Unique".into(),
            path: music.join("A/one.mp3"),
            ext: ".mp3".into(),
        };
        let b = Track {
            name: "Same".into(),
            path: music.join("B/two.mp3"),
            ext: ".mp3".into(),
        };
        let c = Track {
            name: "Same".into(),
            path: music.join("A/three.mp3"),
            ext: ".mp3".into(),
        };
        let folder = Folder {
            name: "root".into(),
            path: music.clone(),
            tracks: vec![a.clone(), b.clone(), c],
            children: Vec::new(),
        };
        let doc = parse_json(br#"{"entities":[{"name":"u","type":"Parca","value":{"baslik":"Unique"}},{"name":"s","type":"Parca","value":{"baslik":"Same"}}]}"#).unwrap();
        let overlay = build("/tmp/library.gl", doc, &music, &[&folder]);
        assert_eq!(overlay.entities[0].track.as_ref(), Some(&a));
        assert!(overlay.entities[1].track.is_none());
    }
}
