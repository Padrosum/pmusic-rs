# pmusic-rs

**Terminalden hızlı, klavye odaklı yerel müzik çalar.** `pmusic-rs`,
[Go ile yazılmış pmusic'in](https://github.com/Padrosum/pmusic) Rust portudur.
Yerel müzik kütüphanesi ve dinleme, internet veya hesap gerektirmez; YouTube,
GenLang mağazası ve kapak araması isteğe bağlıdır.

> **Parite durumu:** 100 maddelik uygulama planı tamamlandı. Ağırlıklı davranış
> paritesi tahmini **87,7/100**; bu, Go testlerinin tamamının birebir taşındığı
> anlamına gelmez. Tam puan dökümü [`PARITY-SCORE.md`](PARITY-SCORE.md), bilinen
> farklar [`PARITY.md`](PARITY.md), iş listesi [`PROGRESS.md`](PROGRESS.md).

## Özellikler

- İki panelli TUI: solda klasörler ve katalog listeleri, sağda parçalar
- MP3, FLAC ve WAV oynatma; duraklatma, sarma, ses, tekrar ve otomatik geçiş
- Kalıcı kuyruk ve dinleme istatistikleri
- Yerel arama; isteğe bağlı GenLang playlist/tür overlay'i
- `yt-dlp` ile isteğe bağlı YouTube arama ve indirme; indirmede güvenli alt klasör
- Lua 5.1 ile tema, tuş eşleme ve parça/durum hook'ları
- Gömülü/klasör/iTunes kapak görseli, ASCII blackjack, canlı kütüphane izleme
- Konfigürasyon, kuyruk ve listening verileri Go sürümüyle uyumlu

## Kurulum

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
| `?` | Kısayol yardımı |
| `Ctrl+r` | Lua yapılandırmasını yeniden yükle |
| `q` / `Ctrl+c` | Çık |

Fareyle satıra tıklayarak seçebilir, seçili satıra tekrar tıklayarak
çalabilirsin.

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
```

## İsteğe bağlı araçlar

- **`yt-dlp`**: YouTube arama/çözümleme/indirme. Yoksa yerel oynatma etkilenmez.
- **`genlang`**: `library.gl` playlist/tür dönüşümü. Yoksa katalogsuz devam eder.
- **`chafa`**: `:art` ASCII kapak görünümü.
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

## Geliştirme ve doğrulama

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release --locked -p pmusic-cli
cargo test -p pmusic-audio -- --ignored  # gerçek ses cihazı gerekir
```

Mimari ve bilinen davranış farkları [`PARITY.md`](PARITY.md)'de tutulur. Her
değişiklik `news.md` ile birlikte güncellenir.

## Lisans

GPL-3.0-or-later. Ayrıntı: [`LICENSE`](LICENSE).
