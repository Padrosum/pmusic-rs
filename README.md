# pmusic-rs

[![CI](https://github.com/Padrosum/pmusic-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Padrosum/pmusic-rs/actions/workflows/ci.yml)
[![Lisans: GPL-3.0-or-later](https://img.shields.io/badge/lisans-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-2024-orange.svg)](https://www.rust-lang.org/)

**Terminalden hızlı, klavye odaklı yerel müzik çalar.** `pmusic-rs`,
[Go ile yazılmış pmusic'in](https://github.com/Padrosum/pmusic) Rust portudur.
Yerel müzik kütüphanesi ve dinleme, internet veya hesap gerektirmez; YouTube,
GenLang mağazası ve kapak araması isteğe bağlıdır.

![pmusic-rs terminal arayüzü](assets/pmusic-tui-preview.svg)

> **Parite durumu:** 100 maddelik uygulama planı tamamlandı. Ağırlıklı davranış
> paritesi tahmini **87,7/100**; bu, Go testlerinin tamamının birebir taşındığı
> anlamına gelmez. Tam puan dökümü [`PARITY-SCORE.md`](PARITY-SCORE.md), bilinen
> farklar [`PARITY.md`](PARITY.md), iş listesi [`PROGRESS.md`](PROGRESS.md).

## Özellikler

- Uyarlanabilir TUI: solda klasörler ve katalog listeleri, sağda parçalar;
  geniş terminalde albüm/kapak paneli, listede sanatçı ve süre kolonları
- MP3, FLAC, WAV, OGG/Vorbis ve AAC/M4A oynatma; duraklatma, sarma, ses,
  tekrar; parçalar arası boşluksuz (gapless) geçiş ve ReplayGain
- MPRIS: masaüstü medya tuşları, `playerctl` ve panel eklentileri
- Kalıcı kuyruk ve dinleme istatistikleri
- Yerel arama; isteğe bağlı GenLang playlist/tür overlay'i
- `yt-dlp` ile isteğe bağlı YouTube arama ve indirme; indirmede güvenli alt klasör
- Lua 5.1 ile tema, tuş eşleme ve parça/durum hook'ları
- Gömülü/klasör/iTunes kapak görseli, ASCII blackjack, canlı kütüphane izleme
- Konfigürasyon, kuyruk ve listening verileri Go sürümüyle uyumlu

## Kurulum

### Tek komutla

```bash
curl -fsSL https://raw.githubusercontent.com/Padrosum/pmusic-rs/main/install.sh | sh
```

Yayımlanmış bir sürüm varsa x86_64/aarch64 ikilisini indirir ve SHA-256 ile
doğrular; yoksa kaynaktan derler (Rust, git ve ALSA başlıkları gerekir).
`~/.local/bin/pmusic`'e kurar, root istemez; önceki ikiliyi
`~/.local/share/pmusic-backups/` altına yedekler. Ayarlar:
`PMUSIC_VERSION=v0.1.0`, `PMUSIC_PREFIX=/opt/pmusic`, `PMUSIC_FROM_SOURCE=1`,
`PMUSIC_CARGO_FLAGS="--no-default-features"` (hafif derleme). Çalıştırmadan
önce okumak istersen: `curl -fsSL …/install.sh -o install.sh && less install.sh`.

### Kaynaktan

Linux'ta ALSA geliştirme başlıkları ve `pkg-config` gerekir:

```bash
sudo pacman -S alsa-lib pkgconf   # Arch Linux
cargo install --path crates/pmusic-cli --locked
```

Ya da release binary'si üret:

```bash
cargo build --release --locked -p pmusic-cli
install -Dm755 target/release/pmusic ~/.local/bin/pmusic
```

`~/.local/bin` PATH içinde olmalı. Kurulum mevcut Go ikilisini silmez; bu
komutla Rust sürümü kullanıcının `pmusic` komutu olur.

#### Hafif derleme (özellik bayrakları)

Varsayılan paket her şeyi içerir. Sunucu, eski dizüstü ya da Raspberry Pi
için yalnız yerel oynatıcı derlenebilir:

```bash
cargo build --release --locked -p pmusic-cli --no-default-features
# ya da istediklerini seç:
cargo build --release --locked -p pmusic-cli --no-default-features --features lua,watch
```

| Özellik | İçerik |
|---|---|
| `lua` | Lua eklentileri, temaları ve tuş fonksiyonları |
| `online` | yt-dlp arama/indirme, mağaza eşitlemesi, iTunes kapak araması |
| `cover` | Albüm panelinde ve `c` görünümünde kapak çizimi (chafa) |
| `watch` | Müzik dizinini izleyip değişince yeniden tarama |
| `games` | Blackjack |
| `formats` | OGG/Vorbis ve AAC/M4A çözücüleri |
| `mpris` | MPRIS medya kontrolleri ve D-Bus ekran koruyucu engelleme |

Kapalı bir özelliğin tuşu ya da komutu "bu derlemede yok" bildirimi verir.
Boyut (x86_64, stripped, 2026-12-03): varsayılan 7,97 MB (`formats` +0,98 MB,
`mpris` +1,05 MB), özelliksiz 3,61 MB. Crate
bazında döküm için `tools/size_report.py [--no-default-features]`.

### Arch Linux PKGBUILD

Repository clone edildikten sonra:

```bash
cd packaging/arch
makepkg -si
```

PKGBUILD, `pmusic-rs-git` rolling paketi olarak `main` branch'ini derler.

## İlk çalıştırma

```bash
pmusic
```

İlk açılışta müzik dizinini sorar ve `~/.config/pmusic/config.json` içine
kaydeder. Sonraki çalıştırmada doğrudan TUI açılır. Alternatif olarak:

```bash
pmusic /yol/Müzik
pmusic probe "/yol/Müzik/parça.flac"
pmusic play "/yol/Müzik/parça.flac"
pmusic scan /yol/Müzik
pmusic catalog /yol/Müzik [--force]
```

## Tuşlar

| Tuş | İşlev |
|---|---|
| `j` / `k`, `↓` / `↑` | Gezin |
| `h` / `l`, `Tab` | Panel değiştir |
| `Enter` | Seçili parçayı çal / klasör seç |
| `Space` | Duraklat / devam et |
| `n` / `p` | Sonraki / önceki parça |
| `r` | Tekrar |
| `+` / `-` | Ses düzeyi |
| `[` `]` / `{` `}` | 5 / 30 saniye sar |
| `a` / `u` | Kuyruğa ekle / kuyruğu aç |
| `/` | Yerel kütüphane araması |
| `Y` | YouTube arama/indirme paneli |
| `g` | Eklenti/tema/katalog mağazası |
| `c` | Kapak görünümü |
| `b` | Blackjack |
| `:` | Komut satırı |
| `1` / `2` / `3` | Kütüphane / Kuyruk / İstatistik sekmesi |
| `i` | Albüm/kapak panelini aç/kapat |
| `?` | Aranabilir kısayol yardımı |
| `Ctrl+r` | Lua yapılandırmasını yeniden yükle |
| `q` / `Ctrl+c` | Çık |

Fareyle satıra tıklayarak seçebilir, seçili satıra tekrar tıklayarak
çalabilirsin.

## Arayüz

Ekran üç sekmeye ayrılır: **Kütüphane**, **Kuyruk** ve **İstatistik**
(`1`–`3` ya da `:view`). Üstte sekme satırı, altta kalıcı mini oynatıcı
(parça, ilerleme, ses, tekrar) ve odağa göre değişen kısayol satırı durur.
Bildirimler ve hatalar tek durum satırında toplanır; hatalar çözüm önerisiyle
gösterilir.

Yerleşim terminal boyutuna uyar: 80×24'te tam kullanılabilir; genişlik
arttıkça numara, sanatçı ve süre kolonları, 110 kolon ve üzerinde sağda albüm
paneli eklenir. Listeler yalnız görünür satırları üretir, 50k parçada da
kaydırma akıcı kalır. `/` bulanık arama açar (`swt` → "So What"), `?`
yardımında da yazarak süzebilirsin.

Etiketler ve süreler ilk kareyi bekletmeden, görünür liste için arka planda
okunur; hazır olana kadar satırlar yalnız dosya adıyla çizilir. Albüm paneli
kapağı `chafa` varsa gömülü/klasör görselinden hazırlanır, yoksa albüm baş
harfleriyle sade bir yer tutucu gösterilir. Panel `i` ile kapatılabilir;
kapalıyken kapak işi hiç yapılmaz. Kapak hiçbir zaman ağdan indirilmez;
iTunes araması yalnız `c` ile açılan kapak görünümünde yapılır.

### Tema, ASCII ve kısayol ayarları

- `:theme koyu|acik|kontrast|16renk|renksiz|lua`: hazır temalar. `lua`,
  `theme.lua` dosyanı kullanır (varsayılan).
- `:ascii on|off`: Unicode çizgi ve simgeler yerine yalnız ASCII.
- `NO_COLOR` ortam değişkeni tanımlıysa renk kullanılmaz.
- Tercihler `~/.config/pmusic/ui.json` dosyasına yazılır (Go sürümünün
  `config.json`'una dokunulmaz). Kısayollar aynı dosyada eylem adıyla yeniden
  atanabilir; birden çok tuş virgülle ayrılır:

```json
{ "theme": "kontrast", "keys": { "next": "n,ctrl+n", "queue": "U" } }
```

Ses ayarları da aynı dosyadadır:

| Anahtar | Varsayılan | Anlamı |
|---|---|---|
| `audio_buffer_ms` | `100` | Cihaz tamponu (20–1000 ms); takılma olursa büyüt |
| `match_sample_rate` | `true` | Cihazı parçanın örnekleme hızıyla aç |
| `replay_gain` | `"track"` | `track`, `album` ya da `off`; etiketsiz dosyada ses değişmez, tepe değeri kırpılmayı önler |
| `gapless` | `true` | Sıradaki parçayı bitişe 4 sn kala yükle, arada sessizlik bırakma |

Eylem adları `?` yardım ekranında görünür. Bozuk bir `ui.json` ezilmez;
varsayılanlarla açılır ve uyarı gösterilir.

## Komutlar

Komut adlarını `:help` ile gör; `:help play` tek komutun ayrıntısını açar.
Komut satırında `Tab` tamamlama, `↑` / `↓` kalıcı geçmiş içindir.

```text
:play [parça|sıra]        :pause       :toggle
:next                     :prev        :seek +30
:volume 60                :loop toggle :queue show|clear
:search Metallica         :playlist list|show|queue <ad>
:type <tür>               :inspect
:online <sorgu>           :download <sorgu|URL> [-f klasör]
:stats [today|week|all|artist <ad>]
:reload lua|library       :history     :art       :quit
:view library|queue|stats :theme <ad>  :ascii on|off
:album on|off
```

## Masaüstü entegrasyonu

pmusic oturum veri yolunda `org.mpris.MediaPlayer2.pmusic.instance<pid>`
adıyla görünür: klavyenin medya tuşları, `playerctl play-pause|next|previous`,
Waybar/GNOME/KDE medya eklentileri çalan parçayı gösterir ve yönetir. Çalarken
ekran koruyucu Go sürümündeki gibi `org.freedesktop.ScreenSaver` üzerinden
engellenir; bu hizmet yoksa `systemd-inhibit`'e düşülür. Oturum veri yolu
yoksa (TTY, SSH) MPRIS sessizce kapanır. Kapatmak için `PMUSIC_NO_MPRIS=1`.

Opus dosyaları desteklenmez (Symphonia 0.5'te Opus çözücü yok); taranmaz,
açılmaya çalışılırsa açık bir hata verilir.

## İsteğe bağlı araçlar

- **`yt-dlp`**: YouTube arama/çözümleme/indirme. Yoksa yerel oynatma etkilenmez.
- **`genlang`**: `library.gl` playlist/tür dönüşümü. Yoksa katalogsuz devam eder.
- **`chafa`**: `:art` ASCII kapak görünümü ve geniş yerleşimdeki albüm paneli.
- **İnternet**: sadece YouTube, iTunes kapak araması veya açıkça çağrılan
  `pmusic sync` mağaza eşitlemesi için kullanılır.

## Dosyalar ve Go uyumluluğu

- `~/.config/pmusic/config.json`: `music_dir`
- `~/.config/pmusic/queue.json`: Go ile aynı `Name` / `Path` / `Ext` alanları
- `~/.config/pmusic/library.gl`: isteğe bağlı GenLang katalog
- `~/.local/state/pmusic/listening-stats.json`: Go `version: 1` biçimi

Kalıcı dosyalar atomik yazılır; dosya izinleri `0600`, oluşturulan config
dizinleri `0700` olur. Rust ve Go sürümlerini yan yana kurup aynı arşiv ve
yapılandırmayla kullanabilirsin.

## Performans

Aynı makinede, aynı fixture'larla Go ve Rust sürümleri karşılaştırıldı
(sıcak dosya önbelleği):

![Go ve Rust pmusic ölçüm karşılaştırması](assets/performance.svg)

| Ölçüm | Go | Rust | Fark |
|---|---|---|---|
| İlk TUI karesi (medyan, 9 koşu) | 37,9 ms | **19,6 ms** | %48 daha kısa |
| İlk karede RSS | 22,8 MiB | **12,5 MiB** | %45 daha az |
| 4.000 parçalık tarama (medyan, 11 koşu) | 1,343 ms | **1,229 ms** | %8,5 daha kısa |
| Stripped release binary | 10,24 MB | **7,54 MB** | %26 daha küçük |

**Yöntem:** Tarama testi 8 klasörde 4.000 boş `.mp3` dosyasıyla; TUI testi aynı
iki parçalı kütüphaneyle 100×30 PTY'de, terminal imleç-pozisyon sorgusuna cevap
veren bir harness üzerinden yapıldı. Go tarafı güncel kaynaktan
`-trimpath -ldflags '-s -w'` ile derlendi. Ölçümler etiket/süre kolonları ve
albüm paneli eklenmeden önce alındı; bu bilgiler ilk kareden sonra arka planda
toplandığı için ilk kare süresini beklemez.

> **Sınırlar:** Bunlar tek makineli, sentetik ve sıcak önbellekli ölçümlerdir;
> genel bir "Rust her işte daha hızlı" iddiası değildir. Aktif ses çözme
> sırasındaki CPU/enerji tüketimi ve büyük gerçek arşivde soğuk disk taraması
> henüz ölçülmedi.

### Boşta ve çalarken kaynak kullanımı

Olay güdümlü döngüye geçişin (2026-12-02) önce/sonra ölçümü; aynı makine,
4.000 parçalık sentetik kütüphane, 120×34 PTY, 20–30 sn pencere,
`tools/measure.py` ile:

| Ölçüm | Önce | Sonra |
|---|---:|---:|
| Boşta CPU | %0,95 | **%0,00** |
| Boşta uyanma (tüm iş parçacıkları) | 141 /sn | **0 /sn** |
| Boşta RSS | 16,7 MiB | **9,1 MiB** |
| Çalarken CPU (sessiz WAV) | %2,6 | **%0,73** |
| Çalarken uyanma | 214 /sn | **119 /sn** |
| Duraklatıldıktan 15 sn sonra uyanma | ~117 /sn | **0 /sn** |

Çalarken kalan uyanmaların ~117'si ses sunucusu (PipeWire/ALSA) tamponundan
gelir; ana iş parçacığı saniyede yaklaşık bir kez uyanır. Ses cihazı ilk
çalmada açılır, 15 sn boşta kalınca kapanır; duraklatılmış parça kaldığı
yerden sürer.

Büyüklüğe göre ilk kare, tarama, künye okuma ve bellek için yerleşik ölçüm
komutu vardır; her boyut ayrı süreçte, geçici bir sentetik kütüphaneyle
ölçülür:

```bash
pmusic bench                                  # 1k, 10k, 50k parça
pmusic bench --tracks 4000,50000 --json r.json
tools/bench_check.py r.json                   # bench/budget.json ile karşılaştır
```

CI her push'ta bütçeyi kontrol eder ve aşımda uyarı verir; paylaşımlı CI
makineleri gürültülü olduğu için kesin kapı (`--strict`) yerelde kullanılır.

```bash
tools/measure.py --seconds 30            # boşta
tools/measure.py --seconds 30 --play     # sessiz WAV çalarken
```

Ölçüm aracı kullanıcının config, kuyruk ve istatistik dosyalarına dokunmaz;
geçici XDG dizinleri kullanır.

## Geliştirme ve doğrulama

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release --locked -p pmusic-cli
cargo clippy -p pmusic-cli --no-default-features --all-targets -- -D warnings
cargo test -p pmusic-audio -- --ignored  # gerçek ses cihazı gerekir
```

Mimari ve bilinen davranış farkları [`PARITY.md`](PARITY.md)'de tutulur. Her
değişiklik `news.md` ile birlikte güncellenir.

## Lisans

GPL-3.0-or-later. Ayrıntı: [`LICENSE`](LICENSE).
