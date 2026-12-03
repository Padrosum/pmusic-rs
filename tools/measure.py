#!/usr/bin/env python3
"""pmusic'in boşta ve çalarken kaynak kullanımını ölçer.

Uygulamayı yalıtılmış XDG dizinleriyle sahte bir terminalde (PTY) açar, belirli
süre bekler ve `/proc/<pid>` üzerinden şunları okur:

- CPU süresi (utime + stime, tüm iş parçacıkları)
- gönüllü bağlam değişimi sayısı (uyanma sayısının yaklaşık ölçüsü)
- pencere sonundaki RSS

Kullanıcının gerçek config'ine, kuyruğuna veya istatistiklerine dokunmaz.

Örnekler:
    tools/measure.py --tracks 4000 --seconds 30
    tools/measure.py --play --seconds 30          # sessiz WAV çalarken
    tools/measure.py --binary ~/.local/bin/pmusic --json sonuc.json
"""

from __future__ import annotations

import argparse
import json
import os
import pty
import select
import signal
import struct
import sys
import tempfile
import time
from pathlib import Path

CLK_TCK = os.sysconf("SC_CLK_TCK")


def write_silent_wav(path: Path, seconds: int, rate: int = 8000) -> None:
    samples = seconds * rate
    data_len = samples * 2
    header = b"RIFF" + struct.pack("<I", 36 + data_len) + b"WAVEfmt "
    header += struct.pack("<IHHIIHH", 16, 1, 1, rate, rate * 2, 2, 16)
    header += b"data" + struct.pack("<I", data_len)
    with path.open("wb") as handle:
        handle.write(header)
        handle.write(b"\0" * data_len)


def make_library(root: Path, tracks: int, play_seconds: int, rate: int = 8000) -> None:
    # "00 Sessiz.wav" ilk klasörün ilk parçası olsun diye en üst sıradadır.
    first = root / "000 Ölçüm"
    first.mkdir(parents=True)
    write_silent_wav(first / "00 Sessiz.wav", play_seconds, rate)
    per_folder = 200
    for index in range(tracks):
        folder = root / f"Albüm {index // per_folder:03d}"
        folder.mkdir(exist_ok=True)
        (folder / f"{index % per_folder:03d} Parça {index}.mp3").write_bytes(b"")


def proc_sample(pid: int) -> dict[str, int]:
    utime = stime = 0
    voluntary = involuntary = 0
    threads: dict[str, int] = {}
    task_dir = Path(f"/proc/{pid}/task")
    for task in task_dir.iterdir():
        try:
            stat = (task / "stat").read_text()
            fields = stat[stat.rindex(")") + 2 :].split()
            utime += int(fields[11])
            stime += int(fields[12])
            for line in (task / "status").read_text().splitlines():
                if line.startswith("voluntary_ctxt_switches"):
                    count = int(line.split()[1])
                    voluntary += count
                    name = (task / "comm").read_text().strip()
                    threads[name] = threads.get(name, 0) + count
                elif line.startswith("nonvoluntary_ctxt_switches"):
                    involuntary += int(line.split()[1])
        except (FileNotFoundError, ProcessLookupError):
            continue
    rss_kib = 0
    for line in Path(f"/proc/{pid}/status").read_text().splitlines():
        if line.startswith("VmRSS:"):
            rss_kib = int(line.split()[1])
    return {
        "cpu_ticks": utime + stime,
        "voluntary": voluntary,
        "involuntary": involuntary,
        "rss_kib": rss_kib,
        "threads": threads,
    }


def drain(fd: int, until: float) -> int:
    """PTY çıktısını okur (yoksa uygulama yazarken bloklanır); bayt sayısı döner."""
    total = 0
    while True:
        remaining = until - time.monotonic()
        if remaining <= 0:
            return total
        ready, _, _ = select.select([fd], [], [], remaining)
        if not ready:
            continue
        try:
            chunk = os.read(fd, 65536)
        except OSError:
            return total
        if not chunk:
            return total
        total += len(chunk)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--binary", default="target/release/pmusic")
    parser.add_argument("--tracks", type=int, default=4000)
    parser.add_argument("--seconds", type=float, default=30.0)
    parser.add_argument("--warmup", type=float, default=3.0)
    parser.add_argument("--play", action="store_true", help="ilk parçayı çal")
    parser.add_argument("--cols", type=int, default=120)
    parser.add_argument("--rows", type=int, default=34)
    parser.add_argument("--json", help="sonucu bu dosyaya da yaz")
    parser.add_argument("--rate", type=int, default=8000, help="çalınan WAV örnekleme hızı")
    parser.add_argument("--buffer-ms", type=int, help="ui.json audio_buffer_ms")
    args = parser.parse_args()

    binary = Path(args.binary).expanduser().resolve()
    if not binary.is_file():
        print(f"binary bulunamadı: {binary}", file=sys.stderr)
        return 2

    with tempfile.TemporaryDirectory(prefix="pmusic-measure-") as tmp:
        tmp_path = Path(tmp)
        music = tmp_path / "music"
        play_seconds = int(args.warmup + args.seconds + 30)
        make_library(music, args.tracks, play_seconds, args.rate)
        config_home = tmp_path / "config"
        (config_home / "pmusic").mkdir(parents=True)
        (config_home / "pmusic" / "config.json").write_text(
            json.dumps({"music_dir": str(music)})
        )
        if args.buffer_ms is not None:
            (config_home / "pmusic" / "ui.json").write_text(
                json.dumps({"audio_buffer_ms": args.buffer_ms})
            )
        env = dict(os.environ)
        env.update(
            {
                "HOME": str(tmp_path),
                "XDG_CONFIG_HOME": str(config_home),
                "XDG_STATE_HOME": str(tmp_path / "state"),
                "XDG_CACHE_HOME": str(tmp_path / "cache"),
                "XDG_DATA_HOME": str(tmp_path / "data"),
                "TERM": env.get("TERM", "xterm-256color"),
                "COLUMNS": str(args.cols),
                "LINES": str(args.rows),
            }
        )

        pid, fd = pty.fork()
        if pid == 0:
            os.execve(str(binary), [str(binary)], env)

        import fcntl
        import termios

        fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", args.rows, args.cols, 0, 0))
        os.kill(pid, signal.SIGWINCH)

        try:
            drain(fd, time.monotonic() + 1.0)
            if args.play:
                # Sol panelde ilk klasör seçili; sağa geç ve ilk parçayı çal.
                os.write(fd, b"l")
                drain(fd, time.monotonic() + 0.3)
                os.write(fd, b"\r")
            drain(fd, time.monotonic() + args.warmup)

            before = proc_sample(pid)
            start = time.monotonic()
            output = drain(fd, start + args.seconds)
            elapsed = time.monotonic() - start
            after = proc_sample(pid)
        finally:
            try:
                os.write(fd, b"q")
                drain(fd, time.monotonic() + 1.0)
            except OSError:
                pass
            try:
                os.kill(pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                os.waitpid(pid, 0)
            except ChildProcessError:
                pass
            os.close(fd)

    cpu_seconds = (after["cpu_ticks"] - before["cpu_ticks"]) / CLK_TCK
    result = {
        "binary": str(binary),
        "mode": "playing" if args.play else "idle",
        "tracks": args.tracks,
        "seconds": round(elapsed, 2),
        "cpu_percent": round(100 * cpu_seconds / elapsed, 3),
        "cpu_ms": round(cpu_seconds * 1000, 1),
        "wakeups_per_sec": round((after["voluntary"] - before["voluntary"]) / elapsed, 2),
        "preemptions_per_sec": round(
            (after["involuntary"] - before["involuntary"]) / elapsed, 2
        ),
        "terminal_bytes_per_sec": round(output / elapsed, 1),
        "rss_kib": after["rss_kib"],
        "wakeups_by_thread": {
            name: round((count - before["threads"].get(name, 0)) / elapsed, 1)
            for name, count in sorted(after["threads"].items())
            if count - before["threads"].get(name, 0) > 0
        },
    }
    print(json.dumps(result, ensure_ascii=False, indent=2))
    if args.json:
        Path(args.json).write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
