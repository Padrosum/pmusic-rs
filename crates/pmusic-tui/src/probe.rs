//! Arka planda dosya künyesi ve süresi toplama.
//!
//! Kütüphane taraması yalnız dosya adlarını okur; etiket ve süre bilgisi
//! listeyi doldururken ayrı bir iş parçacığında toplanır. Böylece ilk kare ve
//! yeniden tarama hızlı kalır, satırlar bilgi geldikçe zenginleşir.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

/// Tek seferde kuyruğa alınacak en fazla dosya; çok büyük listelerde iş
/// parçacığının arkasında kalanları bir sonraki tikte ekleriz.
const BATCH: usize = 600;

type Job = (PathBuf, Option<pmusic_core::TrackInfo>);

pub struct ProbeIndex {
    entries: HashMap<PathBuf, Option<pmusic_core::TrackInfo>>,
    pending: HashSet<PathBuf>,
    tx: Sender<Job>,
    rx: Receiver<Job>,
}

impl Default for ProbeIndex {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            entries: HashMap::new(),
            pending: HashSet::new(),
            tx,
            rx,
        }
    }
}

impl ProbeIndex {
    /// Verilen yolların eksik olanlarını tek bir arka plan işine koyar.
    pub fn ensure<'a>(&mut self, paths: impl IntoIterator<Item = &'a PathBuf>) {
        if self.pending.len() >= BATCH {
            return;
        }
        let mut queue = Vec::new();
        for path in paths {
            if queue.len() >= BATCH {
                break;
            }
            if self.entries.contains_key(path) || self.pending.contains(path) {
                continue;
            }
            self.pending.insert(path.clone());
            queue.push(path.clone());
        }
        if queue.is_empty() {
            return;
        }

        let tx = self.tx.clone();
        let queued = queue.clone();
        let spawned = std::thread::Builder::new()
            .name("pmusic-probe".into())
            .spawn(move || {
                for path in queue {
                    let info = pmusic_core::meta::probe(&path);
                    if tx.send((path, info)).is_err() {
                        break;
                    }
                }
            });
        if spawned.is_err() {
            // İş parçacığı açılamazsa yolları beklemede bırakma; sonraki tikte
            // yeniden denenebilsin.
            for path in &queued {
                self.pending.remove(path);
            }
        }
    }

    /// Tamamlanan işleri önbelleğe alır.
    pub fn poll(&mut self) {
        while let Ok((path, info)) = self.rx.try_recv() {
            self.pending.remove(&path);
            self.entries.insert(path, info);
        }
    }

    pub fn get(&self, path: &Path) -> Option<&pmusic_core::TrackInfo> {
        self.entries.get(path).and_then(Option::as_ref)
    }

    pub fn is_pending(&self, path: &Path) -> bool {
        self.pending.contains(path)
    }

    /// Dosyalar değişmiş olabileceği için önbelleği boşaltır.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.pending.clear();
    }

    #[cfg(test)]
    pub fn insert_for_test(&mut self, path: &Path, info: pmusic_core::TrackInfo) {
        self.entries.insert(path.to_path_buf(), Some(info));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_silent_wav(path: &Path) {
        let sample_rate = 8_000u32;
        let samples = 16u32;
        let data_len = samples * 2;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.resize(bytes.len() + data_len as usize, 0);
        let mut file = std::fs::File::create(path).unwrap();
        file.write_all(&bytes).unwrap();
    }

    #[test]
    fn probes_in_background_and_caches_failures() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("a.wav");
        let missing = dir.path().join("b.wav");
        write_silent_wav(&good);

        let mut index = ProbeIndex::default();
        index.ensure([&good, &missing]);
        assert!(index.is_pending(&good));

        for _ in 0..100 {
            index.poll();
            if index.get(&good).is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let info = index.get(&good).expect("süre okunmalı");
        assert!(info.duration.is_some());
        assert!(index.get(&missing).is_none());
        assert!(
            !index.is_pending(&missing),
            "başarısız yol da önbelleğe girer"
        );

        // İkinci istek yeni iş açmamalı.
        index.ensure([&good, &missing]);
        assert!(!index.is_pending(&good));
    }
}
