//! Geniş yerleşimdeki albüm paneli için kapak görselini arka planda hazırlar.
//!
//! `chafa` çağrısı onlarca milisaniye sürebilir; bu yüzden kapak yalnız istek
//! üzerine, ayrı bir iş parçacığında çözülür ve boyutla birlikte önbelleğe
//! alınır. Ağa hiç çıkılmaz (`pmusic_cover::resolve_local`).
//!
//! Önbellek en son kullanılan önde olacak şekilde (LRU) tutulur ve hem kayıt
//! sayısıyla hem de toplam bayt ile sınırlıdır; düşük bellekli makinede uzun
//! bir dinleme oturumu kapak yüzünden büyümez.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use crate::wake::Waker;

const CACHE_LIMIT: usize = 8;
/// Önbellekteki kapak satırlarının toplam üst sınırı (ANSI kaçışları dahil).
const CACHE_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    path: PathBuf,
    width: u16,
    height: u16,
}

type ResultLines = Result<Vec<String>, String>;
type Job = (Key, ResultLines);

pub struct Artwork {
    /// En son kullanılan sonda.
    cache: Vec<(Key, ResultLines)>,
    pending: HashMap<Key, ()>,
    tx: Sender<Job>,
    rx: Receiver<Job>,
    waker: Waker,
}

impl Default for Artwork {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            cache: Vec::new(),
            pending: HashMap::new(),
            tx,
            rx,
            waker: Waker::default(),
        }
    }
}

impl Artwork {
    /// Görsel henüz hazır değilse arka planda hazırlar; hazırsa hiçbir şey yapmaz.
    /// İş bitince olay döngüsünü uyandıracak tutamaç.
    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = waker;
    }

    pub fn request(&mut self, path: &Path, width: u16, height: u16) {
        if width < 6 || height < 3 {
            return;
        }
        let key = Key {
            path: path.to_path_buf(),
            width,
            height,
        };
        if let Some(index) = self.cache.iter().position(|(stored, _)| *stored == key) {
            // Kullanılan kaydı sona taşı (LRU).
            let entry = self.cache.remove(index);
            self.cache.push(entry);
            return;
        }
        if self.pending.contains_key(&key) {
            return;
        }
        self.pending.insert(key.clone(), ());

        let tx = self.tx.clone();
        let waker = self.waker.clone();
        let spawned = std::thread::Builder::new()
            .name("pmusic-art".into())
            .spawn(move || {
                crate::probe::lower_thread_priority();
                let result = render_local(&key);
                let _ = tx.send((key, result));
                waker.wake();
            });
        if spawned.is_err() {
            self.pending.clear();
        }
    }

    pub fn poll(&mut self) {
        while let Ok((key, result)) = self.rx.try_recv() {
            self.pending.remove(&key);
            self.cache.retain(|(stored, _)| *stored != key);
            self.cache.push((key, result));
            self.evict();
        }
    }

    fn evict(&mut self) {
        let size = |result: &ResultLines| match result {
            Ok(lines) => lines.iter().map(String::len).sum::<usize>(),
            Err(err) => err.len(),
        };
        let mut total: usize = self.cache.iter().map(|(_, result)| size(result)).sum();
        while self.cache.len() > CACHE_LIMIT || (total > CACHE_BYTES && self.cache.len() > 1) {
            let (_, removed) = self.cache.remove(0);
            total -= size(&removed);
        }
    }

    fn find(&self, path: &Path, width: u16, height: u16) -> Option<&ResultLines> {
        self.cache
            .iter()
            .find(|(key, _)| key.path == path && key.width == width && key.height == height)
            .map(|(_, result)| result)
    }

    pub fn is_pending(&self, path: &Path, width: u16, height: u16) -> bool {
        self.pending.contains_key(&Key {
            path: path.to_path_buf(),
            width,
            height,
        })
    }

    pub fn lines(&self, path: &Path, width: u16, height: u16) -> Option<&[String]> {
        self.find(path, width, height)
            .and_then(|result| result.as_ref().ok())
            .map(Vec::as_slice)
    }

    /// Önbellekte "kapak yok" sonucu var mı?
    pub fn missing(&self, path: &Path, width: u16, height: u16) -> bool {
        self.find(path, width, height).is_some_and(Result::is_err)
    }

    pub fn clear(&mut self) {
        self.cache.clear();
    }
}

#[cfg(feature = "cover")]
fn render_local(key: &Key) -> ResultLines {
    pmusic_cover::resolve_local(&key.path)
        .and_then(|art| pmusic_cover::render(&art, key.width, key.height))
        .map_err(|err| err.to_string())
}

/// Kapak desteği derlenmemiş: panel baş harf yer tutucusunu gösterir.
#[cfg(not(feature = "cover"))]
fn render_local(_key: &Key) -> ResultLines {
    Err("cover özelliği kapalı".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn too_small_requests_are_ignored() {
        let mut art = Artwork::default();
        let path = PathBuf::from("/tmp/yok.mp3");
        art.request(&path, 4, 2);
        assert!(!art.is_pending(&path, 4, 2));
    }

    #[test]
    fn failed_lookup_is_cached_as_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sessiz.mp3");
        std::fs::write(&path, b"not audio").unwrap();

        let mut art = Artwork::default();
        art.request(&path, 20, 10);
        for _ in 0..100 {
            art.poll();
            if art.missing(&path, 20, 10) || art.lines(&path, 20, 10).is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(art.missing(&path, 20, 10), "kapak yok sonucu önbellekte");
        art.request(&path, 20, 10);
        assert!(!art.is_pending(&path, 20, 10));
    }

    fn key(name: &str) -> Key {
        Key {
            path: PathBuf::from(name),
            width: 20,
            height: 10,
        }
    }

    #[test]
    fn cache_is_lru_and_bounded_by_count_and_bytes() {
        let mut art = Artwork::default();
        for index in 0..CACHE_LIMIT + 3 {
            art.tx
                .send((key(&format!("/{index}")), Ok(vec!["x".into()])))
                .unwrap();
        }
        art.poll();
        assert_eq!(art.cache.len(), CACHE_LIMIT);
        assert!(
            art.lines(Path::new("/0"), 20, 10).is_none(),
            "en eski atılır"
        );

        // Kullanılan kayıt öne geçer, sonraki taşmada korunur.
        art.request(Path::new("/3"), 20, 10);
        art.tx.send((key("/yeni"), Ok(vec!["x".into()]))).unwrap();
        art.poll();
        assert!(art.lines(Path::new("/3"), 20, 10).is_some());
        assert!(art.lines(Path::new("/4"), 20, 10).is_none());

        let big = "y".repeat(CACHE_BYTES / 2 + 1);
        art.tx.send((key("/b1"), Ok(vec![big.clone()]))).unwrap();
        art.tx.send((key("/b2"), Ok(vec![big]))).unwrap();
        art.poll();
        assert!(art.lines(Path::new("/b2"), 20, 10).is_some());
        assert!(art.lines(Path::new("/b1"), 20, 10).is_none(), "bayt sınırı");
    }
}
