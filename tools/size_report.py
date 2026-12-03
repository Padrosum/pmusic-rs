#!/usr/bin/env python3
"""Release binary boyutunu crate bazında raporlar (`cargo bloat` gerekmez).

Kullanım: tools/size_report.py [--no-default-features] [--top 20]

Strip edilmemiş bir release derlemesini ayrı bir hedef klasörde yapar, `nm`
ile sembol boyutlarını demangle edilmiş adın ilk yol parçasına göre toplar.
Sembolü olmayan veri ve C kodu "other" altında kalır; sayılar yaklaşıktır.
"""

import argparse
import collections
import os
import re
import subprocess
import sys
from pathlib import Path


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--no-default-features", action="store_true")
    parser.add_argument("--top", type=int, default=20)
    args = parser.parse_args()

    root = Path(__file__).resolve().parent.parent
    target = root / "target" / "size-report"
    env = dict(os.environ, CARGO_PROFILE_RELEASE_STRIP="false", CARGO_TARGET_DIR=str(target))
    cmd = ["cargo", "build", "--release", "-p", "pmusic-cli"]
    if args.no_default_features:
        cmd.append("--no-default-features")
    subprocess.run(cmd, cwd=root, env=env, check=True)
    binary = target / "release" / "pmusic"

    stripped = target / "pmusic.stripped"
    subprocess.run(["strip", "-o", str(stripped), str(binary)], check=True)

    nm = subprocess.run(
        ["nm", "-C", "--size-sort", "-S", str(binary)],
        capture_output=True, text=True, check=True,
    ).stdout
    sizes: collections.Counter[str] = collections.Counter()
    for line in nm.splitlines():
        parts = line.split(None, 3)
        if len(parts) < 4:
            continue
        match = re.match(r"(?:<|_<)?(?:impl )?(?:<)?([a-z_][a-z0-9_]*)::", parts[3])
        sizes[match.group(1) if match else "other"] += int(parts[1], 16)

    mode = "özelliksiz" if args.no_default_features else "varsayılan"
    print(f"\n{mode}: stripped {stripped.stat().st_size / 1e6:.2f} MB")
    print("| crate | KiB |\n|---|---:|")
    for name, size in sizes.most_common(args.top):
        print(f"| {name} | {size / 1024:.0f} |")
    return 0


if __name__ == "__main__":
    sys.exit(main())
