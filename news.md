# Değişiklik günlüğü

## 2026-12-03 — Belgeler ve iki düzeltme

- **README baştan yazıldı:** kurulum, tüm tuşlar ve komutlar, `ui.json`
  ayarları, Lua API'si, dosya konumları, sorun giderme ve güncel ölçümler.
  Ekran görüntüsü artık gerçek arayüzden üretiliyor.
- **Arama:** `Enter` artık sonuçları silmiyor; süzülmüş liste kalır ve odak
  parçalara geçer (Go'daki gibi). `Esc` filtreyi temizler.
- **Komutlar:** `:v` hem `:volume` hem `:view` için tanımlıydı; artık yalnız
  `:volume`. Aynı kısaltmanın iki komuta verilmesi testle engelleniyor.

## 2026-12-03 — Tek komutla kurulum

- `curl -fsSL https://raw.githubusercontent.com/Padrosum/pmusic-rs/main/install.sh | sh`
  pmusic'i `~/.local/bin`'e kurar: sürüm varsa doğrulanmış hazır ikili, yoksa
  kaynaktan derleme. Önceki ikili yedeklenir.
- Arch paketi (`packaging/arch`) makepkg'in LTO ayarıyla derlenemiyordu;
  düzeltildi ve Go `pmusic-git` paketiyle çakışma tanımlandı.

## 2026-12-03 — Medya tuşları, boşluksuz geçiş, yeni biçimler (Faz 5)

- **Medya tuşları (MPRIS):** Klavyenin oynat/duraklat/ileri/geri tuşları,
  `playerctl` ve Waybar/GNOME/KDE medya eklentileri pmusic'i görür ve
  yönetir; çalan parçanın adı, sanatçısı ve süresi panelde görünür.
- **Boşluksuz geçiş:** Albümler parçalar arasında sessizlik olmadan çalar.
  Sıradaki parça bitişe 4 sn kala hazırlanır; kuyruk ya da tekrar sonradan
  değişirse yine doğru parçaya geçilir. Kapatmak için `ui.json` →
  `"gapless": false`.
- **ReplayGain:** Etiketli dosyalarda ses düzeyi eşitlenir (varsayılan parça
  kazancı; `"replay_gain": "album"` ya da `"off"`). Etiketsiz dosyanın sesi
  değişmez; kırpılma tepe değeriyle önlenir.
- **OGG/Vorbis ve AAC/M4A:** Artık taranır, künyesi okunur ve çalınır. Opus
  desteklenmez (çözücü yok).
- **Ekran koruyucu:** Çalarken ekran Go sürümündeki gibi doğrudan D-Bus
  üzerinden açık tutulur; ayrı `systemd-inhibit` süreci açılmaz.
- Boşta uyanma yine 0; çalarken MPRIS ek uyanma getirmiyor.

## 2026-12-03 — Go paritesi (Faz 3)

- **Mağaza arka planda:** Kurulu eklenti/tema Go'daki gibi ağa çıkmadan açılıp
  kapanır. Kurulu olmayan öğe yalnız kendi dosyası indirilerek arka planda
  kurulur; arayüz beklemez, `Esc` iptal eder. Listede `↓` indirilecek
  öğeleri gösterir.
- **`:stats`:** Varsayılan kapsam bugün (Go gibi), kapsam harf duyarsız,
  süreler `1h 05m` / `3m 07s` biçiminde, en çok dinlenenler Go düzeninde.
  İstatistik ekranında `PgUp`/`PgDn`/`g`/`G` çalışır.
- **Komutlar:** Komut adları harf duyarsız (`:VOLUME 30`). Bilinmeyen komutta
  en yakın komutlar önerilir (`:voleume` → `:volume`).
- **Düzeltme:** Kuyruk dosyası yazılamadığında hata, hemen ardından gelen
  "queued" iletisiyle eziliyordu; artık hata görünür.
- **Lua:** Go deposundaki 7 eklenti, 3 tema ve örnek `init.lua` Rust motorunda
  testle çalıştırılıyor; hepsi değişiklik gerektirmeden çalıştı.
- Go `ui` testlerindeki davranış sözleşmeleri taşındı; parite tahmini
  87,7 → 93,35 (`PARITY-SCORE.md`).

## 2026-12-03 — Özellik bayrakları ve daha küçük binary (Faz 1.4)

- **Özellik bayrakları:** `lua`, `online` (yt-dlp arama/indirme, mağaza,
  iTunes kapak), `cover`, `watch`, `games`. Varsayılan paket hepsini içerir.
  `cargo build --release -p pmusic-cli --no-default-features` yalnız yerel
  oynatıcıyı derler; kapalı özelliklerin tuşları "bu derlemede yok" der.
- **Release profili:** fat LTO, tek codegen birimi ve `panic = "abort"`;
  soğuk yoldaki büyük bağımlılıklar boyut için derlenir. Varsayılan binary
  8,05 → 5,72 MB, özelliksiz binary 3,38 MB.
- **Düzeltme — panikte terminal:** Bir panik terminali ham kipte ve
  alternatif ekranda bırakıyordu. Artık panik kancası terminali önce eski
  haline getirir, sonra iletiyi yazar.
- `tools/size_report.py`: crate bazında boyut raporu.
- CI: her özellik tek başına ve hiçbiri olmadan derlenip test edilir.

## 2026-12-03 — Ses yolu (Faz 1.3)

- **Örnekleme hızı eşleme:** Ses cihazı çalınan parçanın örnekleme hızıyla
  açılır (cihaz destekliyorsa); 44,1 kHz parçalar süreç içinde 48 kHz'e
  çevrilmez. Hız değişen parçaya geçince cihaz yeniden açılır.
- **Ayarlanabilir tampon:** Varsayılan 100 ms (önce 50 ms). Ses geri
  çağrısının uyanması saniyede 20'den 10'a indi. Düşük donanımda takılma
  olursa büyütülebilir.
- `ui.json` yeni anahtarları: `audio_buffer_ms` (20–1000) ve
  `match_sample_rate` (`true`/`false`).
- **Ölçüm:** `pmusic bench --decode DOSYA...` çözme ve yeniden örnekleme
  maliyetini ayrı ayrı yazar. `tools/measure.py` artık thread bazında uyanma
  dökümü verir; `--rate` ve `--buffer-ms` seçenekleri eklendi. Çalarken kalan
  uyanmaların çoğu PipeWire'ın süreç içindeki `data-loop` thread'inden gelir
  ve sunucunun quantum ayarına bağlıdır.

## 2026-12-03 — Bellek ve künye önbelleği (Faz 1.2)

- **Bellek:** Taranan klasör ağacı her klasörde alt ağacıyla birlikte
  kopyalanıyordu; iç içe arşivlerde parçalar defalarca saklanıyordu. Ağaç
  artık kopyalanmadan düz listeye taşınır, parça uzantısı ayrı ayrılmaz.
  50k parçada ilk karede RSS 28,6 → 16,6 MiB, ilk kare 32,6 → 28 ms.
- **Künye disk önbelleği:** Etiket ve süre bilgisi klasör başına
  `~/.cache/pmusic/meta/` altında saklanır; dosyanın değiştirilme zamanı ya da
  boyutu değişince yeniden okunur. Sentetik 4k parçada künye 24 → 7 ms;
  gerçek etiketli MP3/FLAC arşivlerde kazanç daha büyüktür. Silinen
  klasörlerin önbelleği açılışta temizlenir. `PMUSIC_NO_META_CACHE=1`
  önbelleği kapatır.
- **Arka plan işi:** Künye okuma her istekte yeni iş parçacığı açmak yerine
  çekirdek sayısının yarısı kadar (1–4) kalıcı işçide yapılır. İşçiler ve
  kapak hazırlığı `nice 10` ile çalışır.
- **Kapak önbelleği:** LRU; en çok 8 kayıt ve 1 MiB.
- `pmusic bench` önbellekten künye süresini de yazar (`meta_cached_ms`).

## 2026-12-03 — Yeni arayüz (Faz 2)

- **Sekmeler:** Kütüphane, Kuyruk ve İstatistik ayrı görünümler; `1`–`3` ya da
  `:view` ile geçilir. Çalma listeleri `:playlist`, arama `/` katmanı olarak
  kaldı; ayrı sekme açılmadı, panel kalabalığı azaldı.
- **Mini oynatıcı ve durum satırı:** Alt kısımda kalıcı oynatma çubuğu (parça,
  ilerleme, ses, tekrar); bildirimler ve hatalar tek satırda, hatalar çözüm
  önerisiyle.
- **Bulanık arama:** `/` alt dizi eşleştirmesiyle süzer; birebir ve kelime
  başı eşleşmeler öne çıkar, Türkçe harfler doğru karşılaştırılır.
- **Komut paleti:** `:` yazarken eşleşen komutlar özetleriyle listelenir;
  `Tab` tamamlama, `↑`/`↓` kalıcı geçmiş.
- **Yardım:** `?` ekranı yazarak süzülür ve yeniden atanmış tuşları gösterir.
- **Temalar:** `:theme koyu|acik|kontrast|16renk|renksiz|lua`; `NO_COLOR`
  desteği; `:ascii on` ile yalnız ASCII çerçeve ve simgeler.
- **Kısayol ataması:** `~/.config/pmusic/ui.json` içinde eylem adıyla
  (`"next": "n,ctrl+n"`). Bozuk dosya ezilmez, uyarıyla varsayılana düşülür.
- **Albüm paneli** `i` ya da `:album` ile kapatılabilir; kapalıyken kapak işi
  yapılmaz.
- **Sanallaştırılmış listeler:** Yalnız görünür satırlar üretilir (Faz 1.1'in
  son maddesi). İlk kare 4k parçada 3,8 → 2,7 ms, 50k parçada 43 → 32,6 ms.
  Boşta uyanma 0, çalarken CPU %0,7.
- **Görsel testler:** 80×24 (Unicode ve ASCII), 100×30, 120×34, 160×40,
  kuyruk ve çalma ekranları için `src/snapshots/` altında metin snapshot'ları.
- **Geçiş notu:** Mevcut kısayolların hiçbiri değişmedi. Yeni tuşlar: `1`,
  `2`, `3` (sekmeler) ve `i` (albüm paneli). Bunları kullanan Lua
  eklentileri `ui.json` ile başka tuşa taşınabilir.

## 2026-12-02 — Ölçüm altyapısı ve sürüm hazırlığı

- Yeni komut: `pmusic bench [--tracks 1000,10000,50000] [--size 120x34]
  [--json dosya]`. Her boyutu ayrı süreçte, geçici sentetik WAV
  kütüphanesiyle ölçer: tarama, ilk kare, künye okuma, RSS ve en yüksek RSS.
- `bench/budget.json` ve `tools/bench_check.py`: ROADMAP bütçesiyle
  karşılaştırma. CI her push'ta çalıştırır, aşımda uyarı verir.
- İlk ölçüm: 4k parçada ilk kare 3,8 ms / RSS 7,8 MiB; 50k parçada ilk kare
  43 ms / RSS 28,6 MiB (bütçe 25 MiB — Faz 1.2'nin hedefi).
- CI'a `aarch64` (ubuntu-24.04-arm) test ve derleme işi eklendi.
- Release workflow'u: yayından önce fmt, test ve clippy zorunlu; x86_64 ve
  aarch64 paketleri, sürüm damgası doğrulaması ve SHA-256 özetleri. Paketler
  LICENSE, README ve news.md içerir.

## 2026-12-02 — Kararsız test düzeltmesi

- `pmusic-catalog` sahte `genlang` testleri aralıklı olarak "Text file busy"
  (ETXTBSY) ile düşüyordu: betik yazılırken başka bir test iş parçacığının
  `fork`'u yazma tanıtıcısını devralıyordu. Sahte binary kullanan testler
  artık bir kilitle sırayla çalışır; iki binary kullanan test ikiye bölündü.
  20 ardışık koşuda hata yok.

## 2026-12-02 — Olay güdümlü döngü ve tembel ses cihazı

- **Olay güdümlü döngü:** Sabit tik (boşta 1 sn, çalarken 250 ms) kaldırıldı.
  Terminal olayları ayrı bir okuyucu iş parçacığından, arka plan işlerinin
  (künye, kapak, çevrim içi arama, dosya izleyici) sonuçları `Waker` ile tek
  kanala düşer. Döngü yalnız olay, ekrandaki saniye değişimi, parça sonu,
  bildirim süresi ya da bekleyen tarama için uyanır. Ekran yalnız bir şey
  olduktan sonra çizilir; arka plandan gelen çizimler en çok 10 kare/sn.
- **Tembel ses cihazı:** Cihaz açılışta değil ilk çalmada açılır; durduktan ya
  da duraklatıldıktan 15 sn sonra kapanır. Duraklatılmış parça yeniden açılışta
  kaldığı yerden sürer. Açık cihaz akışı hiçbir şey çalmasa da ses sunucusunu
  saniyede ~117 kez uyandırıyordu.
- **Düzeltme — izleyici döngüsü:** Dosya izleyici dosya açma/okuma olaylarını
  da değişiklik sayıyordu; künye okumak yeniden taramayı, tarama da yeniden
  künye okumayı tetikliyordu. Erişim olayları artık yok sayılır, yeniden
  tarama 300 ms debounce ile birleştirilir.
- **Künye indeksi:** Görünür liste değişmedikçe her olayda tüm yollar
  kopyalanıp taranmaz.
- **Davranış değişikliği:** Maskot animasyonu 4 kare/sn yerine oynatma
  saniyesiyle (1 kare/sn) ilerler. Ses cihazı yoksa hata açılışta değil ilk
  çalma denemesinde bildirilir.
- Ölçüm: boşta CPU %0,95 → %0, uyanma 141 → 0 /sn, RSS 16,7 → 9,1 MiB;
  çalarken CPU %2,6 → %0,73. Yöntem ve tablo README'de. Yeni araç:
  `tools/measure.py`.
- Testler: tembel cihaz, boşta kapatma ve konum koruma (cihaz testi),
  zamanlı uyanma, erişim olayı filtresi, tarama debounce'u, künye indeksinin
  yeniden taranmaması.

## 2026-12-02 — Yol haritası

- `ROADMAP.md` eklendi. İki hedef: düşük donanımda rahat çalışan, olay
  güdümlü bir çekirdek (ölçülebilir performans bütçesi, `pmusic bench`,
  feature bayraklarıyla küçük binary) ve arayüzün baştan tasarımı. Parite
  açıkları, Go sürümünün emekliye ayrılması ve seçmeli iyileştirmeler
  (OGG/Opus/AAC, MPRIS, gapless) fazlara bölündü. Kod değişikliği yok.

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
