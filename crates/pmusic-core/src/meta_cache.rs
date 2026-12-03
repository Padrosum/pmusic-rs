//! Künye ve süre bilgisinin disk önbelleği.
//!
//! Her müzik klasörü için `$XDG_CACHE_HOME/pmusic/meta/<özet>.bin` altında
//! küçük bir dosya tutulur. Kayıt anahtarı dosya adıdır; değiştirilme zamanı ve
//! boyut eşleşmezse kayıt bayat sayılır ve dosya yeniden okunur. Böylece ikinci
//! açılışta etiketler dosyalardan tekrar okunmaz, büyük arşivde de belleğe yalnız
//! o an bakılan klasörün kayıtları girer.
//!
//! Önbellek kullanıcı verisi değildir: bozuk ya da başka sürümden kalma dosya
//! sessizce yok sayılır ve yeniden yazılır.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use crate::meta::{Meta, TrackInfo};

const MAGIC: &[u8; 8] = b"PMMETA1\0";
/// Bozuk bir dosyanın dev bir ayırma yaptırmasını önler.
const MAX_FIELD: usize = 1 << 16;

/// Dosyanın değiştiğini anlamak için değiştirilme zamanı (ns) ve boyutu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub mtime_ns: i64,
    pub len: u64,
}

impl Stamp {
    pub fn of(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        let mtime = meta.modified().ok()?;
        let mtime_ns = match mtime.duration_since(UNIX_EPOCH) {
            Ok(after) => after.as_nanos() as i64,
            Err(before) => -(before.duration().as_nanos() as i64),
        };
        Some(Self {
            mtime_ns,
            len: meta.len(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    stamp: Stamp,
    info: Option<TrackInfo>,
}

/// `$XDG_CACHE_HOME/pmusic/meta` (yoksa `~/.cache/pmusic/meta`).
pub fn default_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(dirs::cache_dir)
        .map(|dir| dir.join("pmusic").join("meta"))
}

/// FNV-1a 64: Rust sürümleri arasında kararlı, dosya adı için yeterli.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn name_key(path: &Path) -> Option<Vec<u8>> {
    path.file_name()
        .map(|name| name.as_encoded_bytes().to_vec())
}

/// Tek bir müzik klasörünün önbelleği.
pub struct FolderCache {
    folder: PathBuf,
    file: PathBuf,
    entries: HashMap<Vec<u8>, Entry>,
    dirty: bool,
}

impl FolderCache {
    /// Klasörün önbellek dosyasını okur; yoksa ya da bozuksa boş başlar.
    pub fn open(cache_dir: &Path, folder: &Path) -> Self {
        let folder_bytes = folder.as_os_str().as_encoded_bytes();
        let file = cache_dir.join(format!("{:016x}.bin", fnv1a(folder_bytes)));
        let entries = fs::File::open(&file)
            .ok()
            .and_then(|handle| read_entries(io::BufReader::new(handle), folder_bytes).ok())
            .unwrap_or_default();
        Self {
            folder: folder.to_path_buf(),
            file,
            entries,
            dirty: false,
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Damga tutuyorsa kayıtlı sonuç (`Some(None)`: dosya okunamamıştı).
    pub fn lookup(&self, path: &Path, stamp: Stamp) -> Option<Option<TrackInfo>> {
        let entry = self.entries.get(&name_key(path)?)?;
        (entry.stamp == stamp).then(|| entry.info.clone())
    }

    pub fn store(&mut self, path: &Path, stamp: Stamp, info: Option<TrackInfo>) {
        let Some(key) = name_key(path) else {
            return;
        };
        let entry = Entry { stamp, info };
        if self.entries.get(&key) != Some(&entry) {
            self.entries.insert(key, entry);
            self.dirty = true;
        }
    }

    /// Değişiklik varsa dosyayı atomik olarak yazar; klasörde artık olmayan
    /// dosyaların kayıtlarını atar.
    pub fn save(&mut self) -> io::Result<()> {
        if !self.dirty {
            return Ok(());
        }
        if let Ok(listing) = fs::read_dir(&self.folder) {
            let present: HashSet<Vec<u8>> = listing
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().as_encoded_bytes().to_vec())
                .collect();
            self.entries.retain(|name, _| present.contains(name));
        }
        let Some(dir) = self.file.parent() else {
            return Ok(());
        };
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        {
            let mut out = io::BufWriter::new(tmp.as_file_mut());
            write_entries(
                &mut out,
                self.folder.as_os_str().as_encoded_bytes(),
                &self.entries,
            )?;
            out.flush()?;
        }
        tmp.persist(&self.file).map_err(|err| err.error)?;
        self.dirty = false;
        Ok(())
    }
}

/// Yolların künyesini önbellek üzerinden okur ve her sonucu `emit`'e verir.
///
/// Yollar klasörlere göre gruplanır; her klasörün önbellek dosyası bir kez
/// okunup gerekirse bir kez yazılır. `cache_dir` yoksa doğrudan okunur.
/// `emit` `false` dönerse iş yarıda bırakılır (önbelleğe o ana kadar okunanlar
/// yine yazılır).
pub fn probe_many(
    paths: Vec<PathBuf>,
    cache_dir: Option<&Path>,
    mut emit: impl FnMut(PathBuf, Option<TrackInfo>) -> bool,
) {
    let Some(cache_dir) = cache_dir else {
        for path in paths {
            let info = crate::meta::probe(&path);
            if !emit(path, info) {
                return;
            }
        }
        return;
    };

    let mut order: Vec<PathBuf> = Vec::new();
    let mut groups: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
    for path in paths {
        let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
        groups
            .entry(parent.clone())
            .or_insert_with(|| {
                order.push(parent);
                Vec::new()
            })
            .push(path);
    }

    for parent in order {
        let Some(group) = groups.remove(&parent) else {
            continue;
        };
        let mut cache = FolderCache::open(cache_dir, &parent);
        let mut stopped = false;
        for path in group {
            let stamp = Stamp::of(&path);
            let info = match stamp.and_then(|stamp| cache.lookup(&path, stamp)) {
                Some(hit) => hit,
                None => {
                    let info = crate::meta::probe(&path);
                    if let Some(stamp) = stamp {
                        cache.store(&path, stamp, info.clone());
                    }
                    info
                }
            };
            if !emit(path, info) {
                stopped = true;
                break;
            }
        }
        let _ = cache.save();
        if stopped {
            return;
        }
    }
}

/// Klasörü artık olmayan önbellek dosyalarını ve yarım kalmış geçici
/// dosyaları siler. Silinen dosya sayısını döner.
pub fn prune_missing(cache_dir: &Path) -> usize {
    let Ok(listing) = fs::read_dir(cache_dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in listing.filter_map(Result::ok) {
        let path = entry.path();
        let stale_tmp = entry.file_name().as_encoded_bytes().starts_with(b".tmp")
            && entry
                .metadata()
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|time| time.elapsed().ok())
                .is_some_and(|age| age > Duration::from_secs(24 * 60 * 60));
        let gone = path.extension().is_some_and(|ext| ext == "bin")
            && folder_of(&path).is_some_and(|folder| !folder.is_dir());
        if (stale_tmp || gone) && fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Önbellek dosyasının başlığındaki klasör yolu.
fn folder_of(file: &Path) -> Option<PathBuf> {
    let mut input = io::BufReader::new(fs::File::open(file).ok()?);
    if &take::<8>(&mut input).ok()? != MAGIC {
        return None;
    }
    let bytes = get_bytes(&mut input).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Some(PathBuf::from(std::ffi::OsStr::from_bytes(&bytes)))
    }
    #[cfg(not(unix))]
    {
        String::from_utf8(bytes).ok().map(PathBuf::from)
    }
}

// ---- İkili biçim ----
//
// MAGIC, klasör yolu (bytes), kayıt sayısı (u32), ardından her kayıt:
// ad (bytes), mtime_ns (i64), boyut (u64), bayrak (u8: 0 okunamadı, 1 tamam),
// tamamsa başlık/sanatçı/albüm (bytes), süre ms (u64, MAX = yok),
// örnekleme hızı (u32), bit hızı (u32), bit derinliği (u8), kanal (u8);
// sayılarda 0 = yok. Hepsi küçük endian; bytes = u32 uzunluk + içerik.

fn put_bytes(out: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    out.write_all(&(bytes.len() as u32).to_le_bytes())?;
    out.write_all(bytes)
}

fn write_entries(
    out: &mut impl Write,
    folder: &[u8],
    entries: &HashMap<Vec<u8>, Entry>,
) -> io::Result<()> {
    out.write_all(MAGIC)?;
    put_bytes(out, folder)?;
    out.write_all(&(entries.len() as u32).to_le_bytes())?;
    for (name, entry) in entries {
        put_bytes(out, name)?;
        out.write_all(&entry.stamp.mtime_ns.to_le_bytes())?;
        out.write_all(&entry.stamp.len.to_le_bytes())?;
        match &entry.info {
            None => out.write_all(&[0])?,
            Some(info) => {
                out.write_all(&[1])?;
                put_bytes(out, info.meta.title.as_bytes())?;
                put_bytes(out, info.meta.artist.as_bytes())?;
                put_bytes(out, info.meta.album.as_bytes())?;
                let ms = info
                    .duration
                    .map(|value| value.as_millis().min(u64::MAX as u128 - 1) as u64)
                    .unwrap_or(u64::MAX);
                out.write_all(&ms.to_le_bytes())?;
                out.write_all(&info.sample_rate.unwrap_or(0).to_le_bytes())?;
                out.write_all(&info.bitrate.unwrap_or(0).to_le_bytes())?;
                out.write_all(&[info.bit_depth.unwrap_or(0), info.channels.unwrap_or(0)])?;
            }
        }
    }
    Ok(())
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

fn take<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut buf = [0u8; N];
    input.read_exact(&mut buf)?;
    Ok(buf)
}

fn get_bytes(input: &mut impl Read) -> io::Result<Vec<u8>> {
    let len = u32::from_le_bytes(take(input)?) as usize;
    if len > MAX_FIELD {
        return Err(bad("alan çok uzun"));
    }
    let mut buf = vec![0u8; len];
    input.read_exact(&mut buf)?;
    Ok(buf)
}

fn get_string(input: &mut impl Read) -> io::Result<String> {
    String::from_utf8(get_bytes(input)?).map_err(|_| bad("geçersiz UTF-8"))
}

fn read_entries(mut input: impl Read, folder: &[u8]) -> io::Result<HashMap<Vec<u8>, Entry>> {
    if &take::<8>(&mut input)? != MAGIC {
        return Err(bad("sürüm"));
    }
    if get_bytes(&mut input)? != folder {
        return Err(bad("başka klasör (özet çakışması)"));
    }
    let count = u32::from_le_bytes(take(&mut input)?) as usize;
    let mut entries = HashMap::with_capacity(count.min(4096));
    for _ in 0..count {
        let name = get_bytes(&mut input)?;
        let stamp = Stamp {
            mtime_ns: i64::from_le_bytes(take(&mut input)?),
            len: u64::from_le_bytes(take(&mut input)?),
        };
        let info = match take::<1>(&mut input)?[0] {
            0 => None,
            1 => {
                let meta = Meta {
                    title: get_string(&mut input)?,
                    artist: get_string(&mut input)?,
                    album: get_string(&mut input)?,
                };
                let ms = u64::from_le_bytes(take(&mut input)?);
                let sample_rate = u32::from_le_bytes(take(&mut input)?);
                let bitrate = u32::from_le_bytes(take(&mut input)?);
                let [bit_depth, channels] = take::<2>(&mut input)?;
                let nonzero32 = |value: u32| (value != 0).then_some(value);
                let nonzero8 = |value: u8| (value != 0).then_some(value);
                Some(TrackInfo {
                    meta,
                    duration: (ms != u64::MAX).then(|| Duration::from_millis(ms)),
                    sample_rate: nonzero32(sample_rate),
                    bitrate: nonzero32(bitrate),
                    bit_depth: nonzero8(bit_depth),
                    channels: nonzero8(channels),
                })
            }
            _ => return Err(bad("bayrak")),
        };
        entries.insert(name, Entry { stamp, info });
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(title: &str) -> TrackInfo {
        TrackInfo {
            meta: Meta {
                title: title.into(),
                artist: "Miles Davis".into(),
                album: "Kind of Blue".into(),
            },
            duration: Some(Duration::from_millis(545_000)),
            sample_rate: Some(44_100),
            bitrate: Some(320),
            bit_depth: None,
            channels: Some(2),
        }
    }

    #[test]
    fn roundtrips_entries_and_drops_missing_files() {
        let music = tempfile::tempdir().unwrap();
        let cache_dir = tempfile::tempdir().unwrap();
        let song = music.path().join("So What.mp3");
        let broken = music.path().join("bozuk.mp3");
        let gone = music.path().join("silindi.mp3");
        for path in [&song, &broken, &gone] {
            fs::write(path, b"x").unwrap();
        }
        let stamp = Stamp::of(&song).unwrap();

        let mut cache = FolderCache::open(cache_dir.path(), music.path());
        cache.store(&song, stamp, Some(info("So What")));
        cache.store(&broken, Stamp::of(&broken).unwrap(), None);
        cache.store(&gone, Stamp::of(&gone).unwrap(), Some(info("x")));
        fs::remove_file(&gone).unwrap();
        cache.save().unwrap();

        let loaded = FolderCache::open(cache_dir.path(), music.path());
        assert_eq!(loaded.len(), 2, "silinen dosyanın kaydı atılır");
        assert_eq!(loaded.lookup(&song, stamp), Some(Some(info("So What"))));
        assert_eq!(
            loaded.lookup(&broken, Stamp::of(&broken).unwrap()),
            Some(None)
        );
    }

    #[test]
    fn changed_stamp_misses() {
        let music = tempfile::tempdir().unwrap();
        let cache_dir = tempfile::tempdir().unwrap();
        let song = music.path().join("a.mp3");
        fs::write(&song, b"x").unwrap();
        let stamp = Stamp::of(&song).unwrap();
        let mut cache = FolderCache::open(cache_dir.path(), music.path());
        cache.store(&song, stamp, Some(info("a")));
        let newer = Stamp {
            len: stamp.len + 1,
            ..stamp
        };
        assert_eq!(cache.lookup(&song, newer), None);
    }

    #[test]
    fn corrupt_or_foreign_files_are_ignored() {
        let music = tempfile::tempdir().unwrap();
        let cache_dir = tempfile::tempdir().unwrap();
        let file = cache_dir.path().join(format!(
            "{:016x}.bin",
            fnv1a(music.path().as_os_str().as_encoded_bytes())
        ));
        fs::write(&file, b"PMMETA1\0\xff\xff\xff\xff").unwrap();
        assert!(FolderCache::open(cache_dir.path(), music.path()).is_empty());

        let mut other = Vec::new();
        write_entries(&mut other, b"/baska", &HashMap::new()).unwrap();
        fs::write(&file, other).unwrap();
        assert!(FolderCache::open(cache_dir.path(), music.path()).is_empty());
    }

    #[test]
    fn prune_removes_files_of_deleted_folders() {
        let cache_dir = tempfile::tempdir().unwrap();
        let kept = tempfile::tempdir().unwrap();
        let removed = tempfile::tempdir().unwrap();
        for folder in [kept.path(), removed.path()] {
            let song = folder.join("a.mp3");
            fs::write(&song, b"x").unwrap();
            let mut cache = FolderCache::open(cache_dir.path(), folder);
            cache.store(&song, Stamp::of(&song).unwrap(), None);
            cache.save().unwrap();
        }
        let removed_path = removed.path().to_path_buf();
        drop(removed);
        assert!(!removed_path.exists());

        assert_eq!(prune_missing(cache_dir.path()), 1);
        assert_eq!(FolderCache::open(cache_dir.path(), kept.path()).len(), 1);
    }

    #[test]
    fn probe_many_uses_cache_on_second_run() {
        let music = tempfile::tempdir().unwrap();
        let cache_dir = tempfile::tempdir().unwrap();
        let song = music.path().join("a.mp3");
        fs::write(&song, b"cozulemez").unwrap();

        let mut first = Vec::new();
        probe_many(vec![song.clone()], Some(cache_dir.path()), |path, info| {
            first.push((path, info));
            true
        });
        assert_eq!(first, vec![(song.clone(), None)]);
        assert_eq!(fs::read_dir(cache_dir.path()).unwrap().count(), 1);

        // Önbellekte "okunamadı" olarak duran kayıt, gerçek okuma yapılmadan
        // gelir: kayda sahte bir künye koyup ikinci koşunun onu verdiğini gör.
        let stamp = Stamp::of(&song).unwrap();
        let mut cache = FolderCache::open(cache_dir.path(), music.path());
        cache.store(&song, stamp, Some(info("önbellekten")));
        cache.save().unwrap();

        let mut second = Vec::new();
        probe_many(vec![song.clone()], Some(cache_dir.path()), |path, info| {
            second.push((path, info));
            true
        });
        assert_eq!(second, vec![(song, Some(info("önbellekten")))]);
    }
}
