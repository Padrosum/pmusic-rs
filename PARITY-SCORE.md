# Feature parity score

## Current score: 94.40 / 100 (2026-12-03; was 87.7)

This is an **engineering estimate**, not a benchmark. The 100-point checklist
(`PROGRESS.md`) measures whether planned Rust features exist and pass local
checks. This score separately estimates how closely their behavior matches the
Go implementation. Each planned checkpoint contributes one point; groups are
weighted by their number of checkpoints.

Formula: `Σ(checkpoints × estimated fidelity) / 100`.

| Area | Checkpoints | Fidelity estimate | Contribution | Main evidence / gap |
|---|---:|---:|---:|---|
| Core and persistence | 15 | 100% | 15.00 | Go JSON field names, atomic write, mode, scanning and metadata tests |
| Audio | 10 | 100% | 10.00 | MP3/FLAC/WAV; device tests for pause/seek/end; same supported formats |
| GenLang/catalog/store | 8 | 95% | 7.60 | Installed items toggle offline like Go; missing items download alone, in the background, cancellable |
| Search/download | 7 | 95% | 6.65 | Cancellable workers for search, download and store; stale results dropped |
| TUI interactions | 30 | 90% | 27.00 | Playback-failure, queue-persistence and listening-lifecycle contracts ported; layout intentionally redesigned (Phase 2) |
| Command mode | 15 | 90% | 13.50 | Case-insensitive resolve, typo suggestions, Go `:stats` scopes/format; help is single-line status rather than multi-line overlay |
| Lua | 8 | 100% | 8.00 | All 7 Go plugins, 3 themes and the sample init.lua run hermetically (`pmusic-lua/tests/go_plugins.rs`) |
| System/package/release | 7 | 95% | 6.65 | CI feature matrix, hardened release; D-Bus ScreenSaver inhibit like Go (systemd-inhibit fallback) |
| **Total** | **100** |  | **94.40** |  |

## Highest-impact next gap

A real-archive week of use (Phase 4). Features beyond Go (OGG/AAC, MPRIS,
gapless, ReplayGain) are not counted in the score. The TUI layout differs from
Go on purpose (Phase 2 redesign); its fidelity is scored on behaviour, not on
pixel equality.

The estimates move only when backed by code/tests; they are not a claim that
every Go test has been ported one to one. Known behavioral differences stay
listed in `PARITY.md`.
