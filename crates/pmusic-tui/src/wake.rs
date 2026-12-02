//! Olay döngüsünü uyandırma.
//!
//! Döngü sabit aralıklarla uyanmak yerine tek bir kanalı bekler. Terminal
//! olayları ayrı bir okuyucu iş parçacığından, arka plan işlerinin
//! (künye taraması, kapak, çevrim içi arama, dosya izleyici) tamamlanma
//! haberleri [`Waker`] üzerinden bu kanala düşer. Böylece boştaki uygulama
//! hiçbir şey olmadıkça uyanmaz.

use std::sync::mpsc::Sender;
use std::sync::{Arc, OnceLock};

use crossterm::event::Event;

/// Olay döngüsünün beklediği tek kanalın mesajı.
pub enum LoopEvent {
    /// Terminalden gelen olay ya da okuma hatası.
    Input(std::io::Result<Event>),
    /// Bir arka plan işi sonuç bıraktı; `App::tick` toplayacak.
    Wake,
}

/// Arka plan işlerinin döngüyü uyandırmak için tuttuğu tutamaç.
///
/// Klonlar aynı yuvayı paylaşır; döngü kanalı sonradan [`Waker::install`]
/// ile takar. Kanal takılmamışsa (testler, başsız kullanım) `wake` sessizce
/// hiçbir şey yapmaz; sonuçlar yine bir sonraki `tick`'te toplanır.
#[derive(Clone, Default)]
pub struct Waker(Arc<OnceLock<Sender<LoopEvent>>>);

impl Waker {
    pub fn install(&self, sender: Sender<LoopEvent>) {
        let _ = self.0.set(sender);
    }

    pub fn wake(&self) {
        if let Some(sender) = self.0.get() {
            let _ = sender.send(LoopEvent::Wake);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn clones_share_the_installed_channel() {
        let waker = Waker::default();
        let early_clone = waker.clone();
        early_clone.wake(); // kanal yokken hata vermemeli

        let (sender, receiver) = mpsc::channel();
        waker.install(sender);
        early_clone.wake();
        assert!(matches!(receiver.try_recv(), Ok(LoopEvent::Wake)));
    }
}
