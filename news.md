# Değişiklik günlüğü

## 2026-11-21 — Arayüz yenilemesi

- Paneller yuvarlak kenarlıklı; başlık ve sayaçlar üst kenarda hizalı, aktif
  panel accent çerçeveyle belirgin. Seçim vurgusu tüm satırı kaplıyor.
- Oynatma alanı tek blok oldu: durum, parça/sanatçı, albüm, ilerleme çubuğu,
  ses ve tekrar aynı kutuda.
- Parça listesine sanatçı ve süre kolonları eklendi. Etiketler ve süreler ilk
  kareyi bekletmeden arka planda okunur (`pmusic-core::meta::probe`).
- 110 kolon ve üzerinde albüm paneli açılıyor: `chafa` varsa kapak, yoksa
  albüm baş harfleriyle yer tutucu. Panel için kapak hiçbir zaman ağdan
  indirilmez; yalnız gömülü/klasör görseli kullanılır.
- Alt satır ipuçları odaklanan panele ve açık overlay'e göre değişiyor; dar
  terminalde kısalıyor. Küçük terminallerde oynatma kutusu tek satıra iniyor.
- Maskot parça listesinin üzerinden çıktı; geniş yerleşimde albüm panelinin
  altında, dar yerleşimde oynatma kutusunda tek satır olarak yaşıyor.
- Tüm overlay'ler aynı yuvarlak panel diline taşındı; boş listeler için
  yönlendirici metinler eklendi.
- Yeni bağımlılık: `unicode-width` (genişlik duyarlı kısaltma ve hizalama).

## 2026-11-15 — README performans bulguları ve görseller

- README'ye Go/Rust ölçüm tablosu, yöntem ve sınırlar notu eklendi; CI, lisans
  ve Rust rozetleriyle birlikte iki yeni görsel (`assets/pmusic-tui-preview.svg`,
  `assets/performance.svg`) kullanıldı.

## 2026-11-15 — Build metadata

- Cargo build script HEAD/index değişince yeniden çalışır; sürüm binary'sindeki
  commit bilgisi commit sonrasında `dirty` olarak kalmaz.

## 2026-11-15 — Yayın ve kurulum belgeleri

- README baştan düzenlendi: özellikler, Cargo/Arch kurulumu, ilk açılış,
  kısayollar, komutlar, isteğe bağlı araçlar ve Go veri uyumluluğu.
- `PARITY-SCORE.md` ve `PARITY.md` parite iddiasını ve sınırlarını ayırıyor.

## 2026-11-15 — Parite derinliği: async arama ve stats overlay

- YouTube arama, URL çözümleme ve indirme TUI ana döngüsünden ayrılan worker'a
  taşındı. Escape iptali alt süreç grubunu kapatıyor; eski isteğin geç gelen
  sonucu yeni arama durumunu ezemiyor. `yt-dlp` araması için 60 sn timeout.
- `:stats [today|week|all|artist <name>]` artık toplamlar ve top-track listesi
  olan kaydırılabilir overlay açıyor.
- `PARITY-SCORE.md` eklendi: `PROGRESS.md`'deki tamamlanma sayısından ayrı,
  Go davranış derinliği için ağırlıklı tahmin güncellendi (**87,7/100**).
- Test sayısı 128'e çıktı; arka plan iptal yolu fake `yt-dlp` ile test edildi.

## 2026-11-15 — 100-delklik Rust portu

- `pmusic-listen`: `version: 1` dinleme verisi; başlat/atla/tamamla, süre,
  bugün/hafta/tüm zamanlar/sanatçı sorgusu, atomik `0600` kalıcılık.
- `pmusic-catalog`: GenLang JSON, CLI dönüştürme (zaman aşımı ve çıktı sınırı),
  yerel yol eşleme, playlist/tür/album genişletmesi, üretilen `library.gl`,
  SHA-256 doğrulamalı store indirme ve kullanıcı kataloğu seed koruması.
- `pmusic-search`: URL doğrulama, `yt-dlp` arama/çözümleme/indirme; `-f` klasörü
  müzik dizini dışına çıkamaz (sembolik bağ kaçışı dahil test edildi).
- `pmusic-lua`: vendored Lua 5.1 `pmusic.*` API'si, tema/keymap/callback/notify,
  `require` yolları ve hot reload.
- `pmusic-cover`: gömülü ve klasör kapağı, iTunes cache, chafa sembol render.
- `pmusic-tui`: iki panel, klavye/fare, uyarlanabilir tik, kuyruk, yerel/online
  arama, katalog gezinme, tüm 22 komut, kapak/mağaza/blackjack overlay, Lua ve
  dinleme istatistikleri bağlantısı; `notify` ile kütüphane izleme ve
  `systemd-inhibit` idle engeli.
- CLI: ilk açılış dizin ayarı, `catalog`, `sync`, sürüm/commit damgası.
- CI, tag release workflow'u ve Arch PKGBUILD eklendi.
- Doğrulama: workspace testleri ve clippy temiz; iki cihaz testi; gerçek MP3,
  FLAC ve WAV playback/probe; release build.

## 2026-11-14 — Rust portunun ilk aşaması

- Yeni depo: `pmusic-rs`, GPL-3.0-or-later; Rust 2024 edition workspace.
- `pmusic-core`: `config`, `persistence`, `library`, `meta`. Go sürümünün
  `internal/{config,persistence,fs,meta}` paketleri taşındı; dosya biçimleri ve
  izinler (`0600`/`0700`, atomik yazım) birebir korundu.
- `pmusic-audio`: `internal/player` taşındı. `beep` + `oto` yerine `rodio` 0.23
  ve çözücü olarak Symphonia. Çal/duraklat/sar/ses düzeyi/ilerleme/bitti
  bildirimi aynı davranışla çalışıyor; MP3, FLAC ve WAV doğrulandı.
- `pmusic-cli`: `probe`, `play`, `scan`, `-v` komutları. TUI henüz yok.
- 22 birim testi; 2 cihaz testi (`--ignored`) gerçek ses çıkışıyla geçti.
  `cargo clippy --all-targets -- -D warnings` temiz.
- `PARITY.md`: Go paketleri ile Rust crate'leri arasındaki yürüyen kontrol listesi.
