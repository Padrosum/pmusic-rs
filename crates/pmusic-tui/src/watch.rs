//! Müzik dizini izleyicisi (`watch` özelliği).
//!
//! Dosya sistemi olayları ayrı bir iş parçacığında süzülür; döngüye yalnız
//! "kütüphane değişti" ya da hata haberi düşer. Özellik kapalıyken izleyici hiç
//! kurulmaz; kütüphane `:reload library` ile elle yenilenir.

use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError};

use crate::wake::Waker;

/// Çalışan izleyici; düşünce izleme durur.
pub struct LibraryWatcher {
    #[cfg(feature = "watch")]
    _inner: notify::RecommendedWatcher,
    rx: Receiver<Result<(), String>>,
}

impl LibraryWatcher {
    /// `root` altını özyinelemeli izler. Özellik kapalıysa `Ok(None)`.
    #[cfg(feature = "watch")]
    pub fn start(root: &Path, waker: Waker) -> Result<Option<Self>, String> {
        use notify::{RecursiveMode, Watcher};
        let (sender, rx) = std::sync::mpsc::channel();
        let mut inner =
            notify::recommended_watcher(move |event: Result<notify::Event, notify::Error>| {
                let message = match event {
                    Ok(event) if !is_library_change(&event) => return,
                    Ok(_) => Ok(()),
                    Err(err) => Err(err.to_string()),
                };
                let _ = sender.send(message);
                waker.wake();
            })
            .map_err(|err| err.to_string())?;
        inner
            .watch(root, RecursiveMode::Recursive)
            .map_err(|err| err.to_string())?;
        Ok(Some(Self { _inner: inner, rx }))
    }

    #[cfg(not(feature = "watch"))]
    pub fn start(_root: &Path, _waker: Waker) -> Result<Option<Self>, String> {
        Ok(None)
    }

    /// Bekleyen haberleri toplar: (kütüphane değişti mi, hatalar).
    pub fn drain(&self) -> (bool, Vec<String>) {
        let mut changed = false;
        let mut errors = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(Ok(())) => changed = true,
                Ok(Err(err)) => errors.push(err),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        (changed, errors)
    }
}

/// Kütüphaneyi gerçekten değiştiren dosya sistemi olayı mı?
///
/// Dosya açma/okuma (`Access`) olayları sayılmaz: künye okumak ve çalmak da
/// dosya açar; bunları değişiklik saymak sonsuz yeniden tarama döngüsü kurar.
#[cfg(feature = "watch")]
fn is_library_change(event: &notify::Event) -> bool {
    !matches!(event.kind, notify::EventKind::Access(_))
}

#[cfg(all(test, feature = "watch"))]
mod tests {
    use super::*;

    #[test]
    fn file_reads_are_not_library_changes() {
        use notify::Event;
        use notify::event::{AccessKind, AccessMode, CreateKind, EventKind};
        let read = Event::new(EventKind::Access(AccessKind::Close(AccessMode::Read)));
        let open = Event::new(EventKind::Access(AccessKind::Open(AccessMode::Any)));
        let created = Event::new(EventKind::Create(CreateKind::File));
        assert!(!is_library_change(&read));
        assert!(!is_library_change(&open));
        assert!(is_library_change(&created));
    }

    #[test]
    fn reports_new_files() {
        let dir = tempfile::tempdir().unwrap();
        let watcher = LibraryWatcher::start(dir.path(), Waker::default())
            .unwrap()
            .expect("izleyici");
        std::fs::write(dir.path().join("yeni.mp3"), b"").unwrap();
        for _ in 0..100 {
            if watcher.drain().0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("yeni dosya haberi gelmedi");
    }
}
