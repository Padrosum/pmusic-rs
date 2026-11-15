# Feature parity score

## Current score: 87.7 / 100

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
| GenLang/catalog/store | 8 | 85% | 6.80 | Resolution, playlists, albums and seed tested; store currently syncs the full manifest |
| Search/download | 7 | 85% | 5.95 | Background TUI worker, cancelable process group, URL/path tests; store sync still blocks |
| TUI interactions | 30 | 85% | 25.50 | Main panels, playback, queue, mouse, catalog, stats and overlays; some polish reduced |
| Command mode | 15 | 80% | 12.00 | 22 commands/aliases and parser present; help/history and some command semantics are simpler |
| Lua | 8 | 90% | 7.20 | Lua 5.1 API/hooks/require/reload tests; not every bundled Go plugin was exercised |
| System/package/release | 7 | 75% | 5.25 | Watcher, idle inhibit, CI and PKGBUILD present; inhibit uses systemd helper, remote release unverified |
| **Total** | **100** |  | **87.70** |  |

## Highest-impact next gap

Make store synchronization cancellable background work and deepen catalog UI
parity against the Go command/view tests. Re-score when those tests and user
flows pass; current 87.7 remains an estimate, not an empirical benchmark.

The estimates should move only when backed by code/tests; they are not a claim
that every Go test has already been ported. Known behavioral differences stay
listed in `PARITY.md`.
