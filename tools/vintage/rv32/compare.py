"""Check replies and compare two RV32 first-move campaigns."""

import argparse
import csv
import sys
from pathlib import Path

OPENINGS = ("b1a3", "g2g4")
PHASES = ("boot", "input", "reply")


def read(path: Path) -> dict[str, tuple[str, list[int]]]:
    rows = {}
    with path.open(newline="") as src:
        for row in csv.DictReader(src):
            name = row["set"]
            if not name or name in rows or not row["move"]:
                raise ValueError(f"{path}: missing or duplicate result for {name!r}")
            rates = [int(row[phase]) for phase in PHASES]
            if min(rates) <= 0:
                raise ValueError(f"{path}: invalid rate for {name}")
            rows[name] = row["move"], rates
    if not rows:
        raise ValueError(f"{path}: empty campaign")
    return rows


def compare(before: Path, after: Path) -> tuple[list[list], dict[str, list[int]]]:
    results = []
    peaks = {}
    for move in OPENINGS:
        old, new = (read(root / f"{move}.csv") for root in (before, after))
        if not peaks:
            peaks = {name: [0, 0] for name in old}
        for data in (old, new):
            mismatch = peaks.keys() ^ data.keys()
            if mismatch:
                raise ValueError(f"{move}: inconsistent sets {sorted(mismatch)}")
        for name, peak in peaks.items():
            reply, a = old[name]
            actual, b = new[name]
            if reply != actual:
                raise ValueError(f"{name} after {move}: expected {reply}, got {actual}")
            peak[0] = max(peak[0], *a)
            peak[1] = max(peak[1], *b)
            results.append([name, move, reply, *a, *b])
    return results, peaks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for variant in ("before", "after"):
        parser.add_argument(variant, type=Path, help="directory with b1a3.csv and g2g4.csv")
    args = parser.parse_args()
    try:
        results, peaks = compare(args.before, args.after)
    except (OSError, KeyError, ValueError) as error:
        parser.error(str(error))
    print(f"{len(results)} replies matched across {len(peaks)} sets", file=sys.stderr)
    for budget in (280, 300, 320, 360):
        a, b = (sum(row[i] <= budget * 1_000_000 for row in peaks.values()) for i in range(2))
        print(f"{budget} M/s across all phases: {a} -> {b}", file=sys.stderr)
    out = csv.writer(sys.stdout, lineterminator="\n")
    columns = [f"{phase}_{suffix}" for suffix in ("before", "after") for phase in PHASES]
    out.writerow(["set", "played", "reply", *columns])
    out.writerows(results)


if __name__ == "__main__":
    main()
