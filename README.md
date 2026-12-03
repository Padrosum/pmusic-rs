# pmusic

[![CI](https://github.com/Padrosum/pmusic-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Padrosum/pmusic-rs/actions/workflows/ci.yml)
[![Lisans: GPL-3.0-or-later](https://img.shields.io/badge/lisans-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-2024-orange.svg)](https://www.rust-lang.org/)

**Terminalde çalışan, klavyeyle yönetilen, hafif bir yerel müzik çalar.**

pmusic, bilgisayarındaki müzik klasörünü tarar ve terminalden çalmanı sağlar.
Hesap, bulut ya da internet istemez; boştayken işlemciyi hiç uyandırmaz ve
50.000 parçalık bir arşivi 17 MiB bellekle açar. Bu depo,
[Go ile yazılmış pmusic'in](https://github.com/Padrosum/pmusic) Rust ile
yeniden yazılmış hâlidir. Ayar, kuyruk ve dinleme geçmişi dosyaları Go
sürümüyle ortaktır; ikisi yan yana kullanılabilir.

![pmusic terminal arayüzü: solda klasörler, ortada parçalar, sağda albüm paneli, altta çalan parça](assets/pmusic-tui-preview.svg)

## İçindekiler

- [Öne çıkanlar](#öne-çıkanlar)
- [Hızlı başlangıç](#hızlı-başlangıç)
- [Kurulum](#kurulum)
- [Komut satırı](#komut-satırı)
- [Kullanım](#kullanım)
- [Tuşlar](#tuşlar)
- [Komut modu](#komut-modu)
- [Ayarlar](#ayarlar)
- [Lua ile özelleştirme](#lua-ile-özelleştirme)
- [Ses](#ses)
- [Masaüstü entegrasyonu](#masaüstü-entegrasyonu)
- [Dosyalar](#dosyalar)
- [Go sürümünden geçiş](#go-sürümünden-geçiş)
- [Performans](#performans)
- [Sorun giderme](#sorun-giderme)
- [Geliştirme](#geliştirme)
- [Lisans](#lisans)

## Öne çıkanlar

- **Yerel ve çevrimdışı:** MP3, FLAC, WAV, OGG/Vorbis ve AAC/M4A çalar.
  İnternet yalnız açıkça istediğin işlerde kullanılır (YouTube, kapak araması,
  mağaza).
- **Hafif:** Boştayken %0 işlemci ve 0 uyanma; çalarken yaklaşık %0,5.
  Kullanılmayan ses cihazı 15 saniye sonra kapatılır.
- **Klavye odaklı arayüz:** Kütüphane, Kuyruk ve İstatistik sekmeleri; bulanık
  arama; terminal genişledikçe sanatçı/süre kolonları ve albüm paneli.
  80×24'te de tam kullanılabilir. Fare de çalışır.
- **Kesintisiz dinleme:** Parçalar arasında boşluksuz (gapless) geçiş,
  ReplayGain ile ses düzeyi eşitleme, kalıcı kuyruk.
- **Masaüstüyle uyumlu:** Medya tuşları, `playerctl` ve panel eklentileri
  (MPRIS); çalarken ekran koruyucu engellenir.
- **Dinleme istatistikleri:** Bugün, son 7 gün, tüm zamanlar ve sanatçı bazında
  dinleme süresi, tamamlanan/atlanan parçalar, en çok dinlenenler.
- **Özelleştirilebilir:** Hazır temalar, yeniden atanabilir kısayollar, Lua 5.1
  ile tema, tuş ve olay betikleri.
- **İsteğe bağlı eklentiler:** `yt-dlp` ile YouTube'dan arama ve indirme,
  GenLang çalma listeleri, `chafa` ile terminalde kapak görseli, eklenti/tema
  mağazası, kütüphane klasörünü izleyip değişince yenileme, blackjack.
- **İhtiyacın kadar derle:** Her eklenti bir derleme özelliği; yalnız yerel
  oynatıcı 3,6 MB'lık tek bir dosya.

## Hızlı başlangıç

```bash
curl -fsSL https://raw.githubusercontent.com/Padrosum/pmusic-rs/main/install.sh | sh
pmusic
```

İlk açılışta müzik klasörünün yolunu sorar (ör. `/home/sen/Müzik`) ve
kaydeder. Sonra:

1. `j`/`k` ile klasör seç, `l` ya da `Tab` ile parça listesine geç.
2. `Enter` ile çal, `Space` ile duraklat, `n`/`p` ile sonraki/önceki parça.
3. `/` ile ara, `a` ile kuyruğa ekle, `?` ile tüm kısayolları gör.
4. `q` ile çık.

## Kurulum

### Tek komutla (önerilen)

```bash
curl -fsSL https://raw.githubusercontent.com/Padrosum/pmusic-rs/main/install.sh | sh
```

Betik root istemez ve `~/.local/bin/pmusic` dosyasına kurar:

- Yayımlanmış bir sürüm varsa x86_64 ya da aarch64 için hazır dosyayı indirir
  ve SHA-256 ile doğrular. Sağlama tutmazsa hiçbir şey kurmaz.
- Sürüm yoksa (ya da istenirse) kaynaktan derler. Bunun için Rust, git ve ALSA
  geliştirme dosyaları gerekir ([Kaynaktan](#kaynaktan)).
- Önceki `pmusic` dosyasını silmez; `~/.local/share/pmusic-backups/` altına
  yedekler.
- `~/.local/bin` PATH'te değilse ya da PATH'te başka bir `pmusic` önce
  geliyorsa uyarır.

Betiği çalıştırmadan önce okumak istersen:

```bash
curl -fsSL https://raw.githubusercontent.com/Padrosum/pmusic-rs/main/install.sh -o install.sh
less install.sh
sh install.sh
```

Ayarlar ortam değişkenleriyle verilir:

| Değişken | Örnek | Anlamı |
|---|---|---|
| `PMUSIC_VERSION` | `v0.1.0` | Belirli bir sürümü kur (varsayılan: en sonuncusu) |
| `PMUSIC_PREFIX` | `/opt/pmusic` | Kurulum öneki; dosya `$PMUSIC_PREFIX/bin/pmusic` olur |
| `PMUSIC_FROM_SOURCE` | `1` | Hazır dosyayı atla, kaynaktan derle |
| `PMUSIC_CARGO_FLAGS` | `--no-default-features` | Kaynak derlemesine ek bayraklar ([hafif derleme](#hafif-derleme)) |

```bash
curl -fsSL https://raw.githubusercontent.com/Padrosum/pmusic-rs/main/install.sh | PMUSIC_FROM_SOURCE=1 sh
```

### Arch Linux

Depodaki PKGBUILD, `main` dalını `pmusic-rs-git` paketi olarak derler ve
`/usr/bin/pmusic`'e kurar. Go sürümünün `pmusic-git` paketiyle çakışır; pacman
kaldırmayı sorar.

```bash
git clone https://github.com/Padrosum/pmusic-rs.git
cd pmusic-rs/packaging/arch
makepkg -si
```

### Kaynaktan

Gerekenler: Rust (2024 sürümü, ör. [rustup](https://rustup.rs) ile), `git`,
`pkg-config` ve ALSA geliştirme dosyaları.

| Dağıtım | Komut |
|---|---|
| Arch Linux | `sudo pacman -S --needed rust git pkgconf alsa-lib` |
| Debian / Ubuntu | `sudo apt install git pkg-config libasound2-dev` (Rust: rustup) |
| Fedora | `sudo dnf install git pkgconf-pkg-config alsa-lib-devel` (Rust: rustup) |

```bash
git clone https://github.com/Padrosum/pmusic-rs.git
cd pmusic-rs
cargo build --release --locked -p pmusic-cli
install -Dm755 target/release/pmusic ~/.local/bin/pmusic
```

Ya da tek adımda: `cargo install --locked --path crates/pmusic-cli`.

### Hafif derleme

Varsayılan derleme her şeyi içerir. Eski bir dizüstü, Raspberry Pi ya da
sunucu için yalnız ihtiyacın olanı derleyebilirsin:

```bash
# Yalnız yerel oynatıcı (MP3/FLAC/WAV, kuyruk, istatistik, arama):
cargo build --release --locked -p pmusic-cli --no-default-features
# İstediklerini ekle:
cargo build --release --locked -p pmusic-cli --no-default-features --features formats,mpris,lua
```

| Özellik | İçerik |
|---|---|
| `formats` | OGG/Vorbis ve AAC/M4A çözücüleri |
| `mpris` | Medya tuşları (MPRIS) ve D-Bus üzerinden ekran koruyucu engelleme |
| `lua` | Lua eklentileri, temaları ve tuş fonksiyonları |
| `online` | YouTube arama/indirme, mağaza indirmeleri, iTunes kapak araması |
| `cover` | Albüm panelinde ve kapak görünümünde görsel (`chafa` ile) |
| `watch` | Müzik klasörünü izleyip değişince kütüphaneyi yenileme |
| `games` | Blackjack |

Kapalı bir özelliğin tuşu ya da komutu "bu derlemede yok" der; geri kalan her
şey çalışır. Dosya boyutu (x86_64, 2026-12-03): varsayılan **7,97 MB**,
özelliksiz **3,61 MB**. Hangi parçanın ne kadar yer kapladığını görmek için:
`tools/size_report.py [--no-default-features]`.

### Güncelleme ve kaldırma

- **Güncelleme:** Kurulum komutunu yeniden çalıştır; eski dosya yedeklenir.
  Arch'ta `makepkg -si` komutunu tekrarla.
- **Kaldırma:** `rm ~/.local/bin/pmusic` (Arch: `sudo pacman -R pmusic-rs-git`).
  Ayarlar ve geçmiş için [Dosyalar](#dosyalar) bölümündeki klasörleri sil.

## Komut satırı

| Komut | İşlev |
|---|---|
| `pmusic` | Kayıtlı müzik klasörüyle arayüzü açar; ilk seferde klasörü sorar |
| `pmusic <klasör>` | Verilen klasörle arayüzü açar (kayıtlı klasörü değiştirmez) |
| `pmusic play <dosya>` | Tek dosyayı arayüzsüz çalar, ilerlemeyi yazar |
| `pmusic probe <dosya>` | Süre, örnekleme hızı, kanal ve biçim bilgisini gösterir |
| `pmusic scan [klasör]` | Klasörü tarar, bulunan parçaları listeler |
| `pmusic catalog [klasör] [--force]` | Kütüphaneden GenLang `library.gl` kataloğu üretir |
| `pmusic sync` | Mağazadaki tüm eklenti, tema ve katalogları indirir (`-s`) |
| `pmusic bench [...]` | Performans ölçümü ([Performans](#performans)) |
| `pmusic --version` | Sürüm ve commit |

## Kullanım

### Arayüz

Ekran üç sekmeden oluşur: **1 Kütüphane**, **2 Kuyruk**, **3 İstatistik**.
Üstte sekme satırı, altta her zaman görünen mini oynatıcı (çalan parça,
ilerleme, ses düzeyi, tekrar durumu) ve o an geçerli kısayolları gösteren satır
durur. Bildirimler ve hatalar tek bir durum satırında görünür.

Yerleşim terminal boyutuna uyar: genişlik arttıkça numara, sanatçı ve süre
kolonları eklenir; 110 kolon ve üzerinde sağda albüm paneli açılır (`i` ile
kapatılır). Parça adları, sanatçılar ve süreler ilk görüntüyü bekletmeden arka
planda okunur ve önbelleğe alınır; ikinci açılışta anında gelir. Listeler
yalnız görünen satırları çizer, büyük arşivlerde de kaydırma akıcıdır.

### Arama

`/` yerel kütüphanede bulanık arama açar: harfleri sırasıyla içeren parçalar
bulunur (`mvst` → "Mavi Saat"). Yazdıkça liste süzülür; `↑`/`↓` sonuçlarda
gezer. `Enter` yazmayı bitirir: süzülmüş liste kalır ve odak parçalara geçer,
oradan `Enter` ile çalarsın. `Esc` aramayı iptal eder; liste süzülüyken `Esc`
filtreyi temizler. `?` yardım ekranında da yazarak kısayolları süzebilirsin.

### Kuyruk

`a` seçili parçayı (klasör seçiliyse klasörün tamamını) kuyruğa ekler. Kuyruk,
sıradaki parçalardan önce çalınır ve kapatıp açınca da korunur. Kuyruk
görünümünde (`u` ya da `2`):

| Tuş | İşlev |
|---|---|
| `j` / `k` | Gezin |
| `J` / `K` | Seçili parçayı aşağı / yukarı taşı |
| `Enter` | Seçili parçayı çal |
| `x` / `Delete` | Kuyruktan çıkar |
| `c` | Kuyruğu temizle |
| `Esc` / `q` / `u` | Kapat |

### İstatistik

`3` ya da `:stats` dinleme geçmişini açar: dinleme süresi, başlatılan,
tamamlanan ve atlanan parça sayıları ve en çok dinlenenler. `h`/`l` ile
**bugün → son 7 gün → tüm zamanlar** arasında geçilir; `PgUp`/`PgDn` ve
`g`/`G` uzun listelerde gezinir. Bir sanatçının özeti: `:stats artist <ad>`.

### YouTube'dan arama ve indirme

`yt-dlp` kuruluysa `Y` ya da `:online <sorgu>` YouTube'da arar. Sonuçlarda
`Enter` seçer, `d` ya da ikinci `Enter` indirir. İndirilen dosya müzik
klasörüne düşer; `:download <sorgu|URL> -f <klasör>` ile müzik klasörünün
içindeki bir alt klasöre yazılır (klasör dışına yazmaya izin verilmez).
`yt-dlp` yoksa yerel çalma etkilenmez.

### Kapak görseli

`c` ya da `:art` çalan parçanın kapağını tam ekran gösterir. Sırası: dosyaya
gömülü kapak → klasördeki `cover`, `folder`, `front`, `albumart` ya da
`album` adlı görsel → önbellek → iTunes araması (yalnız bu görünümde ve
`online` özelliğiyle). Görsel terminale `chafa` ile çizilir; `chafa` yoksa
yer tutucu gösterilir. Albüm paneli internete hiç çıkmaz.

### Mağaza

`g` eklenti, tema ve katalog mağazasını açar. `h`/`l` kategori, `j`/`k` öğe
seçer:

- **✓** kurulu ve açık, **↓** henüz indirilmemiş öğe.
- Kurulu bir öğede `Enter` ağa çıkmadan açar/kapatır.
- İndirilmemiş öğede `Enter` yalnız o dosyayı arka planda indirip kurar;
  arayüz beklemez, `Esc` iptal eder.

Hepsini tek seferde indirmek için: `pmusic sync`.

### GenLang çalma listeleri

[GenLang](https://github.com/Padrosum/GenLANG) kuruluysa `library.gl`
kataloğundaki çalma listeleri ve türler kenar çubuğunda görünür.
`pmusic catalog` kütüphanenden bir katalog üretir. `:playlist list|show|queue
<ad>` listeleri, `:type <tür>` türleri açar; `:inspect` çalan parçanın
türlerini ve listelerini gösterir.

## Tuşlar

Ana görünümdeki varsayılan kısayollar. Hepsi
[yeniden atanabilir](#kısayolları-değiştirmek); `?` ekranında aranabilir.

| Tuş | Eylem adı | İşlev |
|---|---|---|
| `j` / `↓`, `k` / `↑` | `down`, `up` | Gezin |
| `h` / `←`, `l` / `→` | `left`, `right` | Kenar çubuğu / parça listesi |
| `Tab` | `toggle_focus` | Odağı değiştir |
| `Enter` | `activate` | Çal / aç |
| `Space` | `toggle_pause` | Duraklat / devam et |
| `n` / `p` | `next`, `prev` | Sonraki / önceki parça |
| `r` | `loop` | Parçayı tekrarla |
| `+` `=` / `-` | `vol_up`, `vol_down` | Sesi aç / kıs |
| `[` / `]` | `seek_back5`, `seek_fwd5` | 5 sn geri / ileri |
| `{` / `}` | `seek_back30`, `seek_fwd30` | 30 sn geri / ileri |
| `a` | `enqueue` | Kuyruğa ekle |
| `u` | `queue` | Kuyruğu aç |
| `/` | `search` | Ara |
| `:` | `command` | Komut modu |
| `1` / `2` / `3` | `view_library`, `view_queue`, `view_stats` | Sekme değiştir |
| `i` | `album` | Albüm panelini aç/kapat |
| `Y` | `download` | YouTube arama/indirme |
| `c` | `cover` | Kapak görünümü |
| `g` | `store` | Mağaza |
| `b` | `blackjack` | Blackjack |
| `Ctrl+r` | `reload_lua` | Lua ayarlarını yeniden yükle |
| `?` | `help` | Yardım |
| `q` / `Ctrl+c` | `quit` | Çık |

Fareyle bir satıra tıklamak onu seçer, seçili satıra tekrar tıklamak çalar;
tekerlek listeyi kaydırır.

## Komut modu

`:` komut satırını açar. `Tab` tamamlar, `↑`/`↓` önceki komutları getirir
(geçmiş kalıcıdır). Komut adları büyük/küçük harf ayırmaz; yanlış yazılan bir
komut için en yakınları önerilir (`:voleume` → `:volume`). `:help <komut>`
ayrıntı verir.

| Komut | Kısaltma | İşlev |
|---|---|---|
| `:play [parça\|sıra]` | `:pl` | Seçili ya da verilen parçayı çal |
| `:pause` | `:pa` | Duraklat |
| `:toggle` | `:t` | Duraklat / devam et |
| `:next`, `:prev` | `:n`, `:p` | Sonraki / önceki |
| `:seek <+sn\|-sn\|dd:ss\|%\|start\|end>` | `:sk` | Parça içinde git (`:seek 1:30`, `:seek 50%`) |
| `:volume [0-100\|+N\|-N\|mute\|unmute\|toggle]` | `:vol`, `:v` | Ses düzeyi |
| `:loop [on\|off\|toggle]` | `:repeat` | Tekrar |
| `:queue [show\|clear]` | | Kuyruk |
| `:search [sorgu]` | `:find` | Yerel arama |
| `:playlist [list\|show\|queue] [ad]` | `:tag`, `:lists` | GenLang çalma listeleri |
| `:type [tür]` | `:tur` | Türe göre parçalar |
| `:inspect` | `:dyaz` | Parçanın katalog türleri ve listeleri |
| `:online [sorgu]` | `:yt` | YouTube'da ara |
| `:download <sorgu\|URL> [-f klasör]` | `:dl` | İndir |
| `:art` | `:cover` | Kapak görünümü |
| `:stats [today\|week\|all\|artist <ad>]` | `:statistics` | Dinleme istatistikleri |
| `:view library\|queue\|stats` | | Sekme değiştir |
| `:theme <ad>` | `:tema` | Tema değiştir |
| `:ascii on\|off` | | Yalnız ASCII çizim |
| `:album on\|off` | | Albüm paneli |
| `:reload [lua\|library]` | `:source` | Lua'yı ya da kütüphaneyi yeniden yükle |
| `:history [N\|clear]` | `:hist` | Komut geçmişi |
| `:help [commands\|keys\|komut]` | `:h` | Yardım |
| `:who` | `:profile` | Geliştiricinin profili |
| `:quit` | `:q` | Çık |

## Ayarlar

### Temalar ve görünüm

`:theme` ile seçilir ve hatırlanır:

| Tema | Görünüm |
|---|---|
| `lua` (varsayılan) | Lua ile tanımladığın renkler; yoksa koyu tema |
| `koyu` | Koyu arka plan |
| `acik` | Açık arka plan |
| `kontrast` | Yüksek kontrast |
| `16renk` | Yalnız 16 temel terminal rengi |
| `renksiz` | Renk yok |

`:ascii on` Unicode çizgi ve simgeler yerine yalnız ASCII kullanır. Linux
konsolunda (`TERM=linux`) ya da `PMUSIC_ASCII=1` ile kendiliğinden açılır;
`NO_COLOR` tanımlıysa renk kullanılmaz.

### `ui.json`

Arayüz ve ses tercihleri `~/.config/pmusic/ui.json` dosyasında durur. Komutlar
bu dosyayı kendisi günceller; elle de düzenleyebilirsin. Bozuk bir dosya
ezilmez: pmusic varsayılanlarla açılır ve uyarır.

| Anahtar | Varsayılan | Anlamı |
|---|---|---|
| `theme` | `""` (Lua teması) | Tema adı |
| `ascii` | `false` | Yalnız ASCII çizim |
| `album_panel` | `true` | Geniş ekranda albüm paneli |
| `keys` | `{}` | Kısayol değişiklikleri |
| `audio_buffer_ms` | `100` | Ses cihazı tamponu (20–1000 ms) |
| `match_sample_rate` | `true` | Cihazı parçanın örnekleme hızıyla aç |
| `replay_gain` | `"track"` | `track`, `album` ya da `off` |
| `gapless` | `true` | Parçalar arasında boşluksuz geçiş |

### Kısayolları değiştirmek

`keys` içinde eylem adına (bkz. [Tuşlar](#tuşlar)) bir ya da virgülle ayrılmış
birkaç tuş verilir. Verilen tuşlar o eylemin varsayılanlarının yerini alır.

```json
{
  "theme": "kontrast",
  "keys": { "next": "n,ctrl+n", "prev": "p,ctrl+p", "queue": "U" }
}
```

Tuş yazımı: tek karakter (`x`, `X`, `+`), `ctrl+x`, `enter`, `tab`, `esc`,
`space`, `up`/`down`/`left`/`right`, `pgup`/`pgdn`, `home`/`end`, `f1`…`f12`.
Tanınmayan eylem ya da tuş açılışta bildirilir.

### Ortam değişkenleri

| Değişken | Etkisi |
|---|---|
| `NO_COLOR` | Renkleri kapatır |
| `PMUSIC_ASCII=1` | Yalnız ASCII çizim |
| `PMUSIC_NO_MPRIS=1` | MPRIS ve D-Bus ekran koruyucu engellemesini kapatır |
| `PMUSIC_NO_META_CACHE=1` | Parça bilgisi önbelleğini kullanmaz |
| `CHAFA` | `chafa` programının yolu |
| `XDG_CONFIG_HOME`, `XDG_STATE_HOME`, `XDG_CACHE_HOME` | Dosya konumları |

## Lua ile özelleştirme

`~/.config/pmusic/lua/init.lua` varsa açılışta yüklenir; `Ctrl+r` ya da
`:reload lua` yeniden yükler. Betik hata verirse pmusic çalışmaya devam eder ve
hatayı gösterir. Go sürümünün Lua betikleri değiştirmeden çalışır.

```lua
-- ~/.config/pmusic/lua/init.lua
pmusic.set_theme({
  accent = "#88C0D0", dim = "#4C566A", selected_bg = "#434C5E",
  now_playing = "#A3BE8C", border = "#4C566A", border_active = "#88C0D0",
  title = "#88C0D0", status_bg = "#3B4252", panel_bg = "#2E3440", key = "#EBCB8B",
})

pmusic.register_keymap("f", "next")              -- tuşu bir eyleme bağla
pmusic.register_keymap("ctrl+l", function()       -- ya da bir fonksiyona
  pmusic.notify("Müzik klasörü: " .. pmusic.music_dir())
end)

pmusic.on_song_change(function(track)            -- track.name, .path, .folder
  pmusic.notify("▶ " .. track.name)
end)

pmusic.on_state_change(function(state)            -- "playing", "paused", "stopped"
  if state == "paused" then pmusic.notify("duraklatıldı") end
end)

require("plugins/listen-time")                    -- lua/plugins/listen-time.lua
```

| Fonksiyon | İşlev |
|---|---|
| `pmusic.set_theme(t)` / `pmusic.get_theme()` | Renkleri ayarla / oku (`#RRGGBB`) |
| `pmusic.register_keymap(tuş, eylem\|fonksiyon)` | Kısayol tanımla |
| `pmusic.on_song_change(f)` | Parça değişince çağrılır |
| `pmusic.on_state_change(f)` | Çalma durumu değişince çağrılır |
| `pmusic.notify(metin)` | Durum satırında ileti göster |
| `pmusic.current_track()` | Çalan parça: `name`, `path`, `folder` (çalan yoksa boş) |
| `pmusic.music_dir()`, `pmusic.config_dir()` | Klasör yolları |
| `pmusic.version` | Lua API sürümü |

`require("plugins/x")` ve `require("themes/x")` aramaları `lua/` klasörüne
göredir. [Mağazadan](#mağaza) kurulabilen hazır eklentiler: `listen-time`
(oturumdaki dinleme süresi), `stats` (aynı parçanın kaçıncı kez çaldığı),
`notify-send` (masaüstü bildirimi), `statusline` (çalan parçayı bir dosyaya
yazar; panel betikleri için), `logger` (olay günlüğü), `theme-scheduler`
(saate göre tema), `keymaps` (hazır kısayol seti). Temalar: `gruvbox`,
`catppuccin`, `tokyo-night`.

## Ses

- **Biçimler:** MP3, FLAC, WAV; `formats` özelliğiyle OGG/Vorbis ve AAC/M4A
  (`.ogg`, `.oga`, `.m4a`, `.aac`). Opus desteklenmez: kullanılan çözücü
  kütüphanesinde (Symphonia 0.5) Opus yok. `.opus` dosyaları taranmaz.
- **Boşluksuz geçiş:** Sıradaki parça, çalan parçanın bitmesine 4 saniye kala
  hazırlanır ve aynı akışa eklenir; albümler arada sessizlik olmadan çalar.
  Kuyruk ya da tekrar sonradan değişirse yine doğru parçaya geçilir.
  Kapatmak için `"gapless": false`.
- **ReplayGain:** Dosyada ReplayGain etiketi varsa ses düzeyi eşitlenir
  (`track`: parça kazancı, `album`: albüm kazancı; biri yoksa diğeri). Tepe
  değeri biliniyorsa kırpılma önlenir. Etiketsiz dosyanın sesi değişmez.
- **Ses cihazı:** İlk çalmada açılır; 15 saniye boşta kalınca kapanır ve ses
  sunucusunu artık uyandırmaz. Duraklatılmış parça kaldığı yerden sürer.
  Cihaz destekliyorsa parçanın örnekleme hızıyla açılır, böylece fazladan
  dönüştürme yapılmaz. Takılma olursa `audio_buffer_ms` değerini büyüt.

## Masaüstü entegrasyonu

pmusic oturumun D-Bus'ında `org.mpris.MediaPlayer2.pmusic.instance<pid>` adıyla
görünür. Klavyenin medya tuşları, GNOME/KDE medya denetimleri, Waybar ve
benzeri panel eklentileri çalan parçanın adını, sanatçısını, albümünü ve
süresini gösterir; oynat/duraklat, sonraki/önceki, sarma ve ses düzeyi
dışarıdan yönetilebilir.

```bash
playerctl -p pmusic play-pause
playerctl -p pmusic next
playerctl -p pmusic metadata --format '{{ artist }} — {{ title }}'
```

Çalarken ekran koruyucu ve otomatik ekran kilidi `org.freedesktop.ScreenSaver`
üzerinden engellenir; duraklatınca ya da çıkınca bırakılır. Bu hizmet yoksa
`systemd-inhibit` kullanılır. SSH ya da TTY gibi D-Bus olmayan ortamlarda MPRIS
sessizce kapanır. Tamamen kapatmak için `PMUSIC_NO_MPRIS=1`.

## Dosyalar

| Yol | İçerik |
|---|---|
| `~/.config/pmusic/config.json` | Müzik klasörü (`music_dir`) |
| `~/.config/pmusic/ui.json` | Arayüz ve ses tercihleri |
| `~/.config/pmusic/queue.json` | Kalıcı kuyruk |
| `~/.config/pmusic/enabled.json` | Mağazada açılan eklenti ve temalar |
| `~/.config/pmusic/lua/` | `init.lua`, `plugins/`, `themes/` |
| `~/.config/pmusic/library.gl`, `gl/` | GenLang katalogları |
| `~/.local/state/pmusic/listening-stats.json` | Dinleme geçmişi |
| `~/.local/state/pmusic/command-history` | Komut geçmişi |
| `~/.cache/pmusic/meta/` | Parça bilgisi önbelleği (silinebilir) |
| `~/.cache/pmusic/covers/` | Kapak önbelleği (silinebilir) |

Kalıcı dosyalar yarım kalmaması için atomik yazılır; izinleri `0600`,
oluşturulan klasörlerin `0700` olur. Önbellek klasörleri silinirse pmusic
gerekeni yeniden oluşturur.

## Go sürümünden geçiş

Ek bir adım gerekmez: `config.json`, `queue.json`, `listening-stats.json`,
`library.gl` ve Lua betikleri iki sürümde aynı biçimdedir. Rust sürümü kendi
tercihlerini ayrı bir `ui.json`'a yazar, Go'nun dosyalarını bozmaz; iki sürümü
aynı arşivle dönüşümlü kullanabilirsin.

Bilinen farklar:

- Arayüz yeniden tasarlandı (sekmeler, mini oynatıcı, albüm paneli).
- Rust sürümü OGG/AAC çalar, MPRIS, boşluksuz geçiş ve ReplayGain sunar. Go
  sürümü bu dosyaları kütüphanede görmez.
- Komut hataları Go'daki çok satırlı kutu yerine tek satırda gösterilir.
- Mağazada kurulu olmayan öğe tek başına indirilebilir (Go `pmusic -s` ister).

Davranış eşleşmesinin ayrıntısı [`PARITY.md`](PARITY.md), puan dökümü
[`PARITY-SCORE.md`](PARITY-SCORE.md) (94,4/100).

## Performans

Bütün sayılar aynı makinede, 2026-12-03'te, sürümün kendi ölçüm araçlarıyla
alındı.

### Kütüphane büyüklüğüne göre

`pmusic bench`; her boyut ayrı süreçte, sentetik kütüphaneyle, 120×34 terminal:

| Parça sayısı | İlk görüntü | Tarama | Parça bilgisi (ilk / önbellekten) | Bellek (RSS) |
|---:|---:|---:|---:|---:|
| 1.000 | 1,2 ms | 0,3 ms | 6 ms / 1 ms | 6,3 MiB |
| 10.000 | 5,4 ms | 4,7 ms | 59 ms / 17 ms | 8,4 MiB |
| 50.000 | 25,5 ms | 24,0 ms | 286 ms / 86 ms | 16,8 MiB |

### Boşta ve çalarken

`tools/measure.py`; 4.000 parça, 20 sn pencere, yalıtılmış ayar klasörleriyle:

| Ölçüm | Go pmusic | pmusic (Rust) |
|---|---:|---:|
| Boşta işlemci | %3,1 | **%0,0** |
| Boşta uyanma | 1.877 /sn | **0 /sn** |
| Boşta bellek | 24,7 MiB | **8,9 MiB** |
| Çalarken işlemci | — | %0,5 |
| Çalarken bellek | — | 15,2 MiB |
| Dosya boyutu | 10,24 MB | 7,97 MB (özelliksiz 3,61 MB) |

Çalarken saniyedeki ~107 uyanmanın ~94'ü ses sunucusunun (PipeWire) kendi
iş parçacığıdır ve uygulamadan azaltılamaz; ses çıkışı 10, arayüz yaklaşık 2,
MPRIS 0,2 kez uyanır. Go sürümü çalarken aynı araçla güvenilir biçimde
ölçülemediği için o satırlar boş bırakıldı.

> Bunlar tek makinede, sentetik dosyalarla ve sıcak disk önbelleğiyle alınmış
> ölçümlerdir; her donanımda aynı sonucu vaat etmez. Gerçek büyük bir arşivde
> soğuk disk taraması ve düşük güçlü donanımda ölçüm henüz yapılmadı.

### Kendin ölç

```bash
pmusic bench                                     # 1k, 10k, 50k parça
pmusic bench --tracks 4000,50000 --json sonuc.json
tools/bench_check.py sonuc.json                  # bench/budget.json bütçesiyle karşılaştır
pmusic bench --decode parça.flac                 # çözme ve dönüştürme maliyeti
tools/measure.py --seconds 30                    # boşta
tools/measure.py --seconds 30 --play             # çalarken
```

Ölçüm araçları senin ayar, kuyruk ve istatistik dosyalarına dokunmaz; geçici
klasörler kullanır. CI her push'ta bütçeyi denetler.

## Sorun giderme

- **Ses yok ya da cızırtı var:** `pmusic play <dosya>` ile arayüzsüz dene.
  Takılma varsa `ui.json`'da `"audio_buffer_ms": 250` yap. Ses sunucusunun
  (PipeWire/PulseAudio) çalıştığından emin ol.
- **Parçalarım listede yok:** Desteklenen uzantılar `.mp3 .flac .wav` ve
  `formats` ile `.ogg .oga .m4a .aac`. Klasör değiştiyse `:reload library`.
- **Medya tuşları çalışmıyor:** `busctl --user list | grep pmusic` ile adın
  göründüğünü kontrol et; görünmüyorsa D-Bus oturumu yoktur ya da derleme
  `mpris` özelliği olmadan yapılmıştır.
- **Kapak görünmüyor:** `chafa` kurulu olmalı. Albüm paneli internetten kapak
  aramaz; `c` görünümü arar.
- **Lua hatası:** Hata durum satırında görünür; dosyayı düzeltip `Ctrl+r`.
- **`pmusic` eski sürümü açıyor:** `which -a pmusic` ile PATH sırasına bak;
  `~/.local/bin` genelde `/usr/bin`'den önce gelir.
- **Tuhaf karakterler:** Terminal yazı tipi Unicode çizgileri desteklemiyorsa
  `:ascii on`.

## Geliştirme

Depo bir Cargo çalışma alanıdır:

| Crate | Görev |
|---|---|
| `pmusic-core` | Kütüphane tarama, parça bilgisi ve önbelleği, ayar dosyaları |
| `pmusic-audio` | Çalma (rodio/Symphonia), boşluksuz geçiş, ReplayGain |
| `pmusic-listen` | Dinleme istatistikleri |
| `pmusic-catalog` | GenLang katalogları ve mağaza |
| `pmusic-search` | Yerel arama, YouTube arama/indirme |
| `pmusic-lua` | Lua 5.1 motoru |
| `pmusic-cover` | Kapak bulma ve çizme |
| `pmusic-tui` | Arayüz, komutlar, MPRIS |
| `pmusic-cli` | `pmusic` programı |

Her değişiklikten önce:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo clippy -p pmusic-cli --no-default-features --all-targets -- -D warnings
cargo test -p pmusic-audio -- --ignored          # gerçek ses cihazı gerekir
```

- Arayüz görüntüleri `crates/pmusic-tui/src/snapshots/` altında testle
  karşılaştırılır; bilinçli bir değişiklikten sonra
  `PMUSIC_UPDATE_SNAPSHOTS=1 cargo test -p pmusic-tui` ile güncellenir.
- Bu README'deki ekran görüntüsü gerçek çizimden üretilir:
  `cargo test -p pmusic-tui readme_preview -- --ignored` (ses cihazı gerekir).
- Değişiklikler kullanıcı diliyle [`news.md`](news.md)'ye, yol haritası
  [`ROADMAP.md`](ROADMAP.md)'ye işlenir.

## Lisans

GPL-3.0-or-later. Ayrıntı: [`LICENSE`](LICENSE).
