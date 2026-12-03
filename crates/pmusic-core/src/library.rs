//! Müzik dizini taraması: klasör ağacı, parça listesi ve düz liste.
//!
//! Go sürümündeki `internal/fs` paketinin karşılığı. Davranış korunur:
//! - `.mp3`, `.flac`, `.wav` desteklenir (Go ile aynı); `formats` özelliğiyle
//!   `.ogg`, `.oga`, `.m4a`, `.aac` de eklenir. Karşılaştırma küçük harfle yapılır.
//! - Nokta ile başlayan girdiler atlanır.
//! - Sembolik bağ döngüleri gerçek yollar üzerinden kırılır.
//! - Girdiler ada göre sıralanır (`os.ReadDir` sözleşmesi).
//! - Parça içermeyen alt klasörler ağaca eklenmez.

use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Desteklenen uzantılar (küçük harf, nokta dahil).
#[cfg(not(feature = "formats"))]
pub const SUPPORTED_EXTS: &[&str] = &[".mp3", ".flac", ".wav"];

/// Desteklenen uzantılar (küçük harf, nokta dahil).
#[cfg(feature = "formats")]
pub const SUPPORTED_EXTS: &[&str] = &[".mp3", ".flac", ".wav", ".ogg", ".oga", ".m4a", ".aac"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Track {
    pub name: String,
    pub path: PathBuf,
    /// Küçük harf uzantı (nokta dahil). Taranan parçalarda `SUPPORTED_EXTS`
    /// içindeki sabit dizgiyi paylaşır; parça başına ayrı ayırma yapılmaz.
    pub ext: Cow<'static, str>,
}

impl Track {
    /// Uzantı gerçekten destekleniyor mu (çözücüye gitmeden hızlı kontrol).
    pub fn is_supported(&self) -> bool {
        SUPPORTED_EXTS.contains(&self.ext.to_lowercase().as_str())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Folder {
    pub name: String,
    pub path: PathBuf,
    pub tracks: Vec<Track>,
    pub children: Vec<Folder>,
}

impl Folder {
    fn contains_media(&self) -> bool {
        !self.tracks.is_empty() || self.children.iter().any(Folder::contains_media)
    }
}

/// `root` dizinini gerçek yoluna çözüp ağacı tarar.
pub fn scan(root: impl AsRef<Path>) -> std::io::Result<Folder> {
    let real = fs::canonicalize(root)?;
    let name = real
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| real.to_string_lossy().into_owned());

    let mut folder = Folder {
        name,
        path: real.clone(),
        tracks: Vec::new(),
        children: Vec::new(),
    };

    let mut visited = HashSet::new();
    visited.insert(real);
    scan_dir(&mut folder, &mut visited);
    Ok(folder)
}

fn scan_dir(folder: &mut Folder, visited: &mut HashSet<PathBuf>) {
    let entries = match fs::read_dir(&folder.path) {
        Ok(entries) => entries,
        Err(_) => return,
    };

    let mut names: Vec<_> = entries.filter_map(Result::ok).collect();
    names.sort_by_key(|entry| entry.file_name());

    for entry in names {
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }

        let full: PathBuf = folder.path.join(&file_name);
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };

        if file_type.is_dir() {
            // Bağ döngülerini önce gerçek yolu çözerek kır.
            let real = match fs::canonicalize(&full) {
                Ok(real) => real,
                Err(_) => continue,
            };
            if !visited.insert(real) {
                continue;
            }

            let mut child = Folder {
                name: name.into_owned(),
                path: full,
                tracks: Vec::new(),
                children: Vec::new(),
            };
            scan_dir(&mut child, visited);
            if child.contains_media() {
                folder.children.push(child);
            }
        } else {
            let ext = full
                .extension()
                .map(|ext| format!(".{}", ext.to_string_lossy().to_lowercase()))
                .unwrap_or_default();
            if let Some(&known) = SUPPORTED_EXTS.iter().find(|known| **known == ext) {
                folder.tracks.push(Track {
                    name: strip_extension(&name),
                    path: full,
                    ext: Cow::Borrowed(known),
                });
            }
        }
    }
}

fn strip_extension(file_name: &str) -> String {
    match file_name.rfind('.') {
        Some(index) if index > 0 => file_name[..index].to_string(),
        _ => file_name.to_string(),
    }
}

/// Parça içeren klasörleri derinlik önceliğiyle döndürür.
pub fn flat_folders(root: &Folder) -> Vec<&Folder> {
    let mut out = Vec::new();
    collect(root, &mut out);
    out
}

/// Ağacı kopyalamadan düz klasör listesine çevirir (derinlik öncelikli,
/// `flat_folders` ile aynı sıra). Dönen klasörlerin `children` alanı boştur.
pub fn into_flat(root: Folder) -> Vec<Folder> {
    let mut out = Vec::new();
    move_flat(root, &mut out);
    out
}

fn move_flat(mut folder: Folder, out: &mut Vec<Folder>) {
    let children = std::mem::take(&mut folder.children);
    if !folder.tracks.is_empty() {
        folder.tracks.shrink_to_fit();
        out.push(folder);
    }
    for child in children {
        move_flat(child, out);
    }
}

fn collect<'a>(folder: &'a Folder, out: &mut Vec<&'a Folder>) {
    if !folder.tracks.is_empty() {
        out.push(folder);
    }
    for child in &folder.children {
        collect(child, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"").unwrap();
    }

    #[test]
    fn scans_supported_files_and_skips_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Muzik");
        touch(&root.join("Jazz/Kind of Blue.mp3"));
        touch(&root.join("Jazz/notes.txt"));
        touch(&root.join("Rock/Fade to Black.FLAC"));
        touch(&root.join("Rock/cover.jpg"));
        touch(&root.join("empty/readme.txt"));

        let folder = scan(&root).unwrap();
        assert_eq!(folder.name, "Muzik");
        assert_eq!(folder.children.len(), 2, "boş klasör ağaca girmemeli");

        let jazz = &folder.children[0];
        assert_eq!(jazz.name, "Jazz");
        assert_eq!(jazz.tracks.len(), 1);
        assert_eq!(jazz.tracks[0].name, "Kind of Blue");
        assert_eq!(jazz.tracks[0].ext, ".mp3");

        let rock = &folder.children[1];
        assert_eq!(
            rock.tracks[0].ext, ".flac",
            "büyük harf uzantı küçültülmeli"
        );
        assert!(rock.tracks[0].is_supported());
    }

    #[test]
    fn skips_hidden_entries() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Muzik");
        touch(&root.join(".git/config"));
        touch(&root.join(".gizli.mp3"));
        touch(&root.join("gorunen.mp3"));

        let folder = scan(&root).unwrap();
        assert!(folder.children.is_empty());
        assert_eq!(folder.tracks.len(), 1);
        assert_eq!(folder.tracks[0].name, "gorunen");
    }

    #[test]
    fn entries_are_sorted_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Muzik");
        touch(&root.join("b.mp3"));
        touch(&root.join("a.mp3"));
        touch(&root.join("c.mp3"));

        let folder = scan(&root).unwrap();
        let names: Vec<_> = folder.tracks.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "c"]);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_cycle_does_not_recurse_forever() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Muzik");
        touch(&root.join("a.mp3"));
        std::os::unix::fs::symlink(&root, root.join("dongu")).unwrap();

        let folder = scan(&root).unwrap();
        assert_eq!(folder.tracks.len(), 1);
        assert!(folder.children.is_empty(), "döngü ağaca eklenmemeli");
    }

    #[test]
    fn into_flat_matches_flat_folders_without_children() {
        let dir = tempfile::tempdir().unwrap();
        for path in ["a/x.mp3", "a/b/y.mp3", "c/z.flac", "top.wav"] {
            let full = dir.path().join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, b"").unwrap();
        }
        let root = scan(dir.path()).unwrap();
        let expected: Vec<PathBuf> = flat_folders(&root).iter().map(|f| f.path.clone()).collect();
        let flat = into_flat(root);
        let got: Vec<PathBuf> = flat.iter().map(|f| f.path.clone()).collect();
        assert_eq!(got, expected);
        assert!(flat.iter().all(|folder| folder.children.is_empty()));
    }

    #[test]
    fn flat_folders_lists_media_folders_depth_first() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Muzik");
        touch(&root.join("a.mp3"));
        touch(&root.join("Jazz/b.mp3"));
        touch(&root.join("Jazz/Live/c.mp3"));

        let folder = scan(&root).unwrap();
        let names: Vec<_> = flat_folders(&folder)
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(names, ["Muzik", "Jazz", "Live"]);
    }

    #[test]
    fn track_json_matches_go_field_names() {
        let track = Track {
            name: "So What".to_string(),
            path: PathBuf::from("/m/Jazz/So What.mp3"),
            ext: ".mp3".into(),
        };
        let json = serde_json::to_string(&track).unwrap();
        assert_eq!(
            json,
            r#"{"Name":"So What","Path":"/m/Jazz/So What.mp3","Ext":".mp3"}"#
        );
        let back: Track = serde_json::from_str(&json).unwrap();
        assert_eq!(back, track);
    }
}
