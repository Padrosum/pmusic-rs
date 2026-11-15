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

- Go testlerinin tamamı Rust'a birebir çevrilmedi; Rust testleri ana davranış
  sözleşmelerini kapsıyor. Komut registry'sinde 22 komut var, ancak bazı
  mağaza/harici işlem akışları Go sürümündeki kadar asenkron değil.
- `:stats` özet/top-track overlay'i verir; Go'daki tüm filtre ve sıralama
  etkileşimleri henüz birebir değil.
- `systemd-inhibit` screen idle'ını engeller; Go'nun doğrudan D-Bus
  ScreenSaver cookie API'si değil. MPRIS kapsam dışı (Go sürümünde de yok).
- Store seçimi `sync` ile manifestteki dosyaları indirir; tek varlık indirme
  kadar dar değil. Bu yalnız kullanıcı `g` ile açıkça istediğinde ağa çıkar.
- YouTube araması/indirme artık iptal edilebilir worker'da; store senkronu hâlâ
  terminal olay döngüsünü bekletiyor. `yt-dlp` yoksa yerel oynatma etkilenmez.
- Cover online cache dosyası iTunes yanıtından alınır; embedded/folder/cache
  önceliği korunur. chafa bulunmaması yalnız `:art` görünümünü etkiler.
- Rodio destekli ek formatlar (OGG/Opus/AAC) şimdilik açılmadı; MP3/FLAC/WAV
  Go davranışıyla tutuldu.

## Kontroller

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release --locked -p pmusic-cli
```

Gerçek cihazda ayrıca `cargo test -p pmusic-audio -- --ignored` çalıştırıldı.
