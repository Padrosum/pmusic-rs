# Go → Rust parite durumu

Kaynak: `~/Projeler/pmusic` (Go, 12.806 satır). Port yeni `~/Projeler/pmusic-rs`
deposunda. 100 maddelik çalışma planı tamamlandı (`PROGRESS.md`); bu, her Go
testinin birebir taşındığı iddiası değildir. Aşağıdaki tabloda uygulama/test
durumu ve bilinen farklılıklar açıkça tutulur.

## Paket eşlemesi

| Go paketi | Rust crate/modül | Doğrulama |
|---|---|---|
| `internal/persistence` | `pmusic-core::persistence` | 8 test: eksik/bozuk/ek JSON, doğrulama, atomik yazım, izinler |
| `internal/fs` | `pmusic-core::library` | 6 test: tarama, gizli dosya, sıralama, symlink döngüsü, JSON |
| `internal/meta` | `pmusic-core::meta` | 2 test: WAV metadata, boş/eksik metadata |
| `internal/config` | `pmusic-core::config` | 4 test: Go anahtarları, kuyruk round-trip |
| `internal/player` | `pmusic-audio` | 2 birim + 2 gerçek cihaz testi; MP3/FLAC/WAV probe/play |
| `internal/listening` | `pmusic-listen` | 9 test: sürüm 1, plays/skips/completions, süre, dönem ve sanatçı |
| `internal/catalog`, `internal/store` | `pmusic-catalog` | 21 test: şema, GenLang süreci, yol/set/tür, üretim, manifest/seed |
| `internal/search`, `download`, `urlutil` | `pmusic-search` | 8 test: URL, sahte yt-dlp, metadata, iptal/process group, indirme yolu/symlink |
| `internal/lua` | `pmusic-lua` | 6 gerçek Lua testi: theme/API/hooks/notify/require/reload |
| `internal/cover` | `pmusic-cover` | 3 test: klasör kapağı, metadata fallback, ANSI stripping |
| `internal/ui` | `pmusic-tui` | 59 test: gezinme, playback state, kuyruk, arama, render, stats/store/catalog/help |
| `internal/blackjack` | `pmusic-tui::blackjack` | 4 test: deste, as, görünmeyen kart, bahis/yeni el |
| `internal/watcher` | `pmusic-tui` | `notify` recursive watcher; değişiklikte yeniden tarama |
| `internal/inhibit` | `pmusic-tui::inhibit` | `systemd-inhibit` idle child; pause/stop/close'ta kapanır |

## Korunan kalıcı sözleşmeler

- `~/.config/pmusic/config.json`: `music_dir` anahtarı.
- `queue.json`: Go `Name`/`Path`/`Ext` alanları.
- Dinleme JSON'u: Go `version: 1`, `tracks` ve `days`; yol
  `~/.local/state/pmusic/listening-stats.json`.
- Yazım atomik; kullanıcı dosyası `0600`, oluşturulan config dizinleri `0700`.
- `library.gl` ve Lua `enabled.json` aynı config konumunu kullanır.

## Bilinen farklar / kalan ince ayar

- Go `ui` testleri birebir çevrilmedi; davranış sözleşmeleri taşındı
  (2026-12-03): oynatma hatası (ileti, seçim korunur, otomatik ilerleme
  dönmez), kuyruğun yalnız değişince yazılması ve kayıt hatasının görünmesi,
  dinleme kaydı (başlatma/atlama/tamamlama), harf duyarsız komut çözümü,
  yazım hatası önerisi, `:stats` kapsamları. Go'daki marquee ve eski panel
  düzeni Faz 2'deki yeni arayüzle bilerek değişti.
- Komut hataları tek satırlık durum satırında gösterilir; Go çok satırlı
  bildirim kutusu kullanır (ör. "Did you mean" listesi tek satırda).
- `:stats` Go ile aynı kapsam, başlık ve süre biçimini kullanır; Rust ek
  olarak İstatistik sekmesinde `h`/`l` ile dönemler arasında gezinir.
- Mağaza: kurulu öğeler ağsız açılıp kapanır (Go gibi). Rust, kurulu olmayan
  öğeyi tek başına ve arka planda indirebilir (Go `pmusic -s` ister); `Esc`
  iptal eder. Süren bir HTTP isteği kesilemez, en çok 15 sn'de biter ve
  sonucu yazılmaz.
- Ekran koruyucu Go gibi D-Bus ScreenSaver cookie API'siyle engellenir
  (`mpris` özelliği); hizmet yoksa `systemd-inhibit` yedeği kullanılır.
- Cover online cache dosyası iTunes yanıtından alınır; embedded/folder/cache
  önceliği korunur. chafa bulunmaması yalnız `:art` görünümünü etkiler.
- Rust, Go'dan fazlasını yapar: OGG/Vorbis ve AAC/M4A (`formats`), MPRIS,
  gapless geçiş ve ReplayGain. Go'nun kütüphane taraması bu dosyaları
  görmez; aynı `config.json`/kuyruk/istatistik dosyaları yine uyumludur.

## Kontroller

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release --locked -p pmusic-cli
```

Gerçek cihazda ayrıca `cargo test -p pmusic-audio -- --ignored` çalıştırıldı.
