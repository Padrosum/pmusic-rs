//! Geniş yerleşimdeki albüm paneli için kapak görselini arka planda hazırlar.
//!
//! `chafa` çağrısı onlarca milisaniye sürebilir; bu yüzden kapak yalnız istek
//! üzerine, ayrı bir iş parçacığında çözülür ve boyutla birlikte önbelleğe
//! alınır. Ağa hiç çıkılmaz (`pmusic_cover::resolve_local`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use crate::wake::Waker;

const CACHE_LIMIT: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    path: PathBuf,
    width: u16,
    height: u16,
}

type ResultLines = Result<Vec<String>, String>;
type Job = (Key, ResultLines);

pub struct Artwork {
    cache: HashMap<Key, ResultLines>,
    pending: HashMap<Key, ()>,
    tx: Sender<Job>,
    rx: Receiver<Job>,
    waker: Waker,
}

impl Default for Artwork {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            cache: HashMap::new(),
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
        if self.cache.contains_key(&key) || self.pending.contains_key(&key) {
            return;
        }
        if self.cache.len() >= CACHE_LIMIT {
            self.cache.retain(|stored, _| stored.path == key.path);
            if self.cache.len() >= CACHE_LIMIT {
                self.cache.clear();
            }
        }
        self.pending.insert(key.clone(), ());

        let tx = self.tx.clone();
        let waker = self.waker.clone();
        let spawned = std::thread::Builder::new()
            .name("pmusic-art".into())
            .spawn(move || {
                let result = pmusic_cover::resolve_local(&key.path)
                    .and_then(|art| pmusic_cover::render(&art, key.width, key.height))
                    .map_err(|err| err.to_string());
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
            self.cache.insert(key, result);
        }
    }

    pub fn is_pending(&self, path: &Path, width: u16, height: u16) -> bool {
        self.pending.contains_key(&Key {
            path: path.to_path_buf(),
            width,
            height,
        })
    }

    pub fn lines(&self, path: &Path, width: u16, height: u16) -> Option<&[String]> {
        self.cache
            .get(&Key {
                path: path.to_path_buf(),
                width,
                height,
            })
            .and_then(|result| result.as_ref().ok())
            .map(Vec::as_slice)
    }

    /// Önbellekte "kapak yok" sonucu var mı?
    pub fn missing(&self, path: &Path, width: u16, height: u16) -> bool {
        self.cache
            .get(&Key {
                path: path.to_path_buf(),
                width,
                height,
            })
            .is_some_and(Result::is_err)
    }

    pub fn clear(&mut self) {
        self.cache.clear();
    }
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
}
