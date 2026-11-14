# Parite listesi

Go sürümüyle (`~/Projeler/pmusic`, 12.806 satır) davranış paritesi için yürüyen
kontrol listesi. Bir satır ✅ olduğunda ilgili Go testleri Rust tarafında
karşılanmış sayılır.

## Çekirdek

| Go | Rust | Durum |
|---|---|---|
| `internal/persistence` | `pmusic-core::persistence` | ✅ 8 test (eksik dosya, bozuk JSON, fazladan değer, doğrulama, izin, yarım yazım, izinler) |
| `internal/fs` | `pmusic-core::library` | ✅ 6 test (gizli, sıralama, döngü, düz liste, JSON alanları) |
| `internal/meta` | `pmusic-core::meta` | ✅ 2 test (etiketli WAV, etiketsiz/eksik dosya) |
| `internal/config` (config + queue) | `pmusic-core::config` | ✅ 4 test (anahtar adları, bilinmeyen alan, tur) |
| `internal/player` | `pmusic-audio::player` | ✅ 2 test + 2 cihaz testi (çal, duraklat, sar, bitiş bir kez) |

## Taşınacak

| Go | Hedef crate | Not |
|---|---|---|
| `internal/listening` (316) | `pmusic-listen` | İstatistik JSON `version: 1` biçimi korunacak |
| `internal/catalog` + `internal/store` (1.269) | `pmusic-catalog` | `genlang convert --json` alt süreci aynı |
| `internal/lua` (396) | `pmusic-lua` | `mlua` `lua51` özelliği; `pmusic.*` API ve 8 örnek eklenti parite testi |
| `internal/ui` (5.299) | `pmusic-tui` | En büyük iş: Elm döngüsü → immediate mode |
| `internal/ui/command` (1.100) | `pmusic-tui::command` | 19 komut, tamamlama, geçmiş, yardım |
| `internal/cover` (205) | `pmusic-tui::cover` | `chafa` alt süreci korunur |
| `internal/watcher` (121) | `pmusic-tui` | `notify` |
| `internal/search` + `download` (380) | `pmusic-search` | `yt-dlp` alt süreci |
| `internal/inhibit` (74) | `pmusic-core` | `zbus` ScreenSaver inhibit; sonra MPRIS |
| `internal/blackjack` (676) | `pmusic-tui::blackjack` | En son; düşürülebilir aday |
| `internal/urlutil` (26) | `pmusic-core` | Küçük yardımcı |

## Sıra

1. ✅ Çekirdek + ses (bu aşama)
2. `pmusic-listen` + `pmusic-catalog` — veri katmanı tamamlanır, TUI'siz test edilir
3. `pmusic-tui` iskeleti: iki panel, oynatma çubuğu, kısayollar, fare
4. Komut sistemi + yardım + geçmiş
5. `pmusic-lua` köprüsü + örnek eklentiler
6. Kapak, izleyici, arama/indirme, inhibit
7. CI, PKGBUILD, `news.md`/README paritesi, ilk sürüm
