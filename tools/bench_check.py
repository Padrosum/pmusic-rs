#!/usr/bin/env python3
"""`pmusic bench` sonucunu performans bütçesiyle karşılaştırır.

    pmusic bench --tracks 4000,50000 --json sonuc.json
    tools/bench_check.py sonuc.json                  # uyarı verir, 0 döner
    tools/bench_check.py sonuc.json --strict         # bütçe aşılırsa 1 döner

Paylaşımlı CI makineleri gürültülü olduğundan CI yalnız uyarı üretir
(GitHub Actions `::warning::` biçimi). Kesin kapı (`--strict`) yerel referans
makinede kullanılır. Bütçe `bench/budget.json` içindedir; `--slack` ile
tolerans verilir (varsayılan %20).
"""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("results")
    parser.add_argument("--budget", default=str(ROOT / "bench" / "budget.json"))
    parser.add_argument("--slack", type=float, default=0.20)
    parser.add_argument("--strict", action="store_true")
    args = parser.parse_args()

    results = json.loads(Path(args.results).read_text())
    budget = json.loads(Path(args.budget).read_text())
    github = os.environ.get("GITHUB_ACTIONS") == "true"

    over = 0
    print(f"{'parça':>7}  {'ölçüm':<15} {'değer':>10} {'bütçe':>10}  durum")
    for result in results:
        limits = budget.get(str(result["tracks"]))
        if not limits:
            continue
        for key, limit in limits.items():
            value = result[key]
            allowed = limit * (1 + args.slack)
            status = "ok" if value <= limit else ("tolerans" if value <= allowed else "AŞILDI")
            print(f"{result['tracks']:>7}  {key:<15} {value:>10} {limit:>10}  {status}")
            if value > allowed:
                over += 1
                message = (
                    f"{result['tracks']} parça: {key} {value} > bütçe {limit} "
                    f"(+%{args.slack * 100:.0f} tolerans)"
                )
                print(f"::warning::{message}" if github else f"uyarı: {message}")
    if over and args.strict:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
