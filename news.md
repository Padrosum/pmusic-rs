# Değişiklik günlüğü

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
