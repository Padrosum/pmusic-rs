//! Arka planda dosya künyesi ve süresi toplama.
//!
//! Kütüphane taraması yalnız dosya adlarını okur; etiket ve süre bilgisi
//! listeyi doldururken arka plan işçilerinde toplanır. Böylece ilk kare ve
//! yeniden tarama hızlı kalır, satırlar bilgi geldikçe zenginleşir.
//!
//! Düşük donanım için:
//! - İşçi sayısı çekirdek sayısıyla sınırlıdır (yarısı, en az 1, en çok 4) ve
//!   işçiler ilk istekte açılır; her istek için yeni iş parçacığı açılmaz.
//! - İşçiler `nice 10` ile çalışır; arayüz ve ses önce gelir.
//! - Sonuçlar klasör başına disk önbelleğine yazılır
//!   (`pmusic_core::meta_cache`); ikinci açılışta etiketler yeniden okunmaz.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use crate::wake::Waker;

/// Bekleyen en fazla dosya; büyük listelerde kalanlar sonraki turda eklenir.
const BATCH: usize = 600;

/// Arka plan işi bu kadar sonuçta bir döngüyü uyandırır; her dosyada uyandırmak
/// büyük listelerde gereksiz yeniden çizime yol açar.
const WAKE_EVERY: usize = 64;

/// İşçi iş parçacıklarının önceliği (Linux `nice`).
const WORKER_NICE: i32 = 10;

type Info = Option<pmusic_core::TrackInfo>;
/// (kuşak, yol, sonuç)
type Done = (u64, PathBuf, Info);
/// (kuşak, aynı klasördeki yollar)
type Job = (u64, Vec<PathBuf>);

/// Makinedeki çekirdeklerin yarısı, 1–4 arası.
pub fn worker_count() -> usize {
    std::thread::available_parallelism()
        .map(|cores| cores.get() / 2)
        .unwrap_or(1)
        .clamp(1, 4)
}

/// Çağıran iş parçacığının önceliğini düşürür (yalnız Linux; başarısızlık
/// önemsizdir).
pub fn lower_thread_priority() {
    #[cfg(target_os = "linux")]
    // SAFETY: setpriority yalnız çağıran iş parçacığının nice değerini değiştirir.
    unsafe {
        let tid = libc::gettid() as libc::id_t;
        libc::setpriority(libc::PRIO_PROCESS, tid, WORKER_NICE);
    }
}

pub struct ProbeIndex {
    entries: HashMap<PathBuf, Info>,
    pending: HashSet<PathBuf>,
    /// `clear` her çağrıldığında artar; eski kuşağın geç gelen sonuçları atılır.
    generation: u64,
    jobs: Option<Sender<Job>>,
    tx: Sender<Done>,
    rx: Receiver<Done>,
    waker: Waker,
    cache_dir: Option<PathBuf>,
    workers: usize,
}

impl Default for ProbeIndex {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            entries: HashMap::new(),
            pending: HashSet::new(),
            generation: 0,
            jobs: None,
            tx,
            rx,
            waker: Waker::default(),
            cache_dir: None,
            workers: worker_count(),
        }
    }
}

impl ProbeIndex {
    /// İşler bitince olay döngüsünü uyandıracak tutamaç. İşçiler açılmadan
    /// önce çağrılmalı.
    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = waker;
    }

    /// Künye disk önbelleğinin klasörü; `None` önbelleği kapatır (testler).
    pub fn set_cache_dir(&mut self, dir: Option<PathBuf>) {
        self.cache_dir = dir;
    }

    fn spawn_workers(&mut self) -> Option<&Sender<Job>> {
        if self.jobs.is_none() {
            let (job_tx, job_rx) = mpsc::channel::<Job>();
            let job_rx = Arc::new(Mutex::new(job_rx));
            let mut spawned = 0;
            for index in 0..self.workers {
                let job_rx = Arc::clone(&job_rx);
                let tx = self.tx.clone();
                let waker = self.waker.clone();
                let cache_dir = self.cache_dir.clone();
                let prune = index == 0;
                let ok = std::thread::Builder::new()
                    .name(format!("pmusic-probe-{index}"))
                    .spawn(move || worker(job_rx, tx, waker, cache_dir, prune))
                    .is_ok();
                spawned += usize::from(ok);
            }
            if spawned == 0 {
                return None;
            }
            self.jobs = Some(job_tx);
        }
        self.jobs.as_ref()
    }

    /// Verilen yolların eksik olanlarını arka plan işçilerine verir.
    ///
    /// Verilen yolların hepsi artık biliniyor ya da beklemedeyse `true` döner;
    /// parti sınırı yüzünden bazıları kuyruğa alınamadıysa `false` (çağıran,
    /// iş bitince yeniden denemeli).
    pub fn ensure<'a>(&mut self, paths: impl IntoIterator<Item = &'a PathBuf>) -> bool {
        if self.pending.len() >= BATCH {
            return false;
        }
        let mut queue = Vec::new();
        let mut covered = true;
        for path in paths {
            if self.entries.contains_key(path) || self.pending.contains(path) {
                continue;
            }
            if self.pending.len() + queue.len() >= BATCH {
                covered = false;
                break;
            }
            queue.push(path.clone());
        }
        if queue.is_empty() {
            return covered;
        }

        // Aynı klasörün yolları tek işe gider: önbellek dosyasını tek işçi
        // okuyup yazar.
        let mut order: Vec<PathBuf> = Vec::new();
        let mut groups: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
        for path in &queue {
            let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
            groups
                .entry(parent.clone())
                .or_insert_with(|| {
                    order.push(parent);
                    Vec::new()
                })
                .push(path.clone());
        }

        let generation = self.generation;
        let Some(jobs) = self.spawn_workers().cloned() else {
            return false;
        };
        for parent in order {
            let group = groups.remove(&parent).unwrap_or_default();
            let sent: Vec<PathBuf> = group.clone();
            if jobs.send((generation, group)).is_err() {
                self.jobs = None;
                return false;
            }
            self.pending.extend(sent);
        }
        covered
    }

    /// Bekleyen arka plan işi var mı?
    pub fn is_busy(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Tamamlanan işleri önbelleğe alır.
    pub fn poll(&mut self) {
        while let Ok((generation, path, info)) = self.rx.try_recv() {
            if generation != self.generation {
                continue;
            }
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

    /// Dosyalar değişmiş olabileceği için önbelleği boşaltır. Disk önbelleği
    /// damga (mtime + boyut) ile korunduğu için silinmez.
    pub fn clear(&mut self) {
        self.generation += 1;
        self.entries.clear();
        self.pending.clear();
    }

    #[cfg(test)]
    pub fn insert_for_test(&mut self, path: &Path, info: pmusic_core::TrackInfo) {
        self.entries.insert(path.to_path_buf(), Some(info));
    }
}

fn worker(
    jobs: Arc<Mutex<Receiver<Job>>>,
    tx: Sender<Done>,
    waker: Waker,
    cache_dir: Option<PathBuf>,
    prune: bool,
) {
    lower_thread_priority();
    if prune && let Some(dir) = cache_dir.as_deref() {
        pmusic_core::meta_cache::prune_missing(dir);
    }
    loop {
        let job = {
            let Ok(guard) = jobs.lock() else {
                return;
            };
            guard.recv()
        };
        let Ok((generation, paths)) = job else {
            return;
        };
        let last = paths.len();
        let mut done = 0;
        let mut alive = true;
        pmusic_core::meta_cache::probe_many(paths, cache_dir.as_deref(), |path, info| {
            done += 1;
            if tx.send((generation, path, info)).is_err() {
                alive = false;
                return false;
            }
            if done % WAKE_EVERY == 0 && done != last {
                waker.wake();
            }
            true
        });
        waker.wake();
        if !alive {
            return;
        }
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

    fn wait_for(index: &mut ProbeIndex, path: &Path) {
        for _ in 0..200 {
            index.poll();
            if !index.is_pending(path) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("künye zamanında gelmedi: {path:?}");
    }

    #[test]
    fn writes_disk_cache_and_reads_it_back() {
        let music = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let song = music.path().join("a.wav");
        write_silent_wav(&song);

        let mut first = ProbeIndex::default();
        first.set_cache_dir(Some(cache.path().to_path_buf()));
        first.ensure([&song]);
        wait_for(&mut first, &song);
        let fresh = first.get(&song).cloned().expect("künye");
        let files = std::fs::read_dir(cache.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "bin"))
            .count();
        assert_eq!(files, 1, "klasör başına tek önbellek dosyası");

        let mut second = ProbeIndex::default();
        second.set_cache_dir(Some(cache.path().to_path_buf()));
        second.ensure([&song]);
        wait_for(&mut second, &song);
        assert_eq!(second.get(&song), Some(&fresh));
    }

    #[test]
    fn results_from_before_clear_are_dropped() {
        let mut index = ProbeIndex::default();
        let path = PathBuf::from("/yok/a.mp3");
        index
            .tx
            .send((index.generation, path.clone(), None))
            .unwrap();
        index.clear();
        index.poll();
        assert!(index.entries.is_empty(), "eski kuşak sonucu atılmalı");
    }

    #[test]
    fn worker_count_is_bounded() {
        let count = worker_count();
        assert!((1..=4).contains(&count));
    }
}
