"""Compare two campaigns of the board's benchmark, as board.py decodes them: a release and the one
before it.

    python3 tools/vintage/rv32/campaigns.py BEFORE/vintage.csv AFTER/vintage.csv [--gaia BEFORE/gaia.csv AFTER/gaia.csv]

Prints how the time on the board has changed in each phase, then the searches that are slower by more
than --over percent. Fails when a reply has changed: the two builds did not play the same.
"""

import argparse
import csv
import sys
from pathlib import Path
from statistics import median

from board import PHASES

# A row's name: the set and its first move, or Gaia's depth and position.
Key = tuple[str, str]
Rows = dict[Key, dict[str, str]]


def read(path: Path, *names: str) -> Rows:
    with path.open(newline="") as source:
        rows = {(row[names[0]], row[names[1]]): row for row in csv.DictReader(source)}
    if not rows:
        raise ValueError(f"{path}: an empty campaign")
    return rows


def ratios(before: Rows, after: Rows, column: str) -> dict[Key, float]:
    """After over before: over 1, the board takes longer."""
    return {
        key: int(after[key][column]) / int(before[key][column])
        for key in sorted(before.keys() & after.keys())
        if before[key][column] and after[key][column]
    }


def report(before: Rows, after: Rows, columns: dict[str, str], over: float) -> list[str]:
    """What to print of two campaigns: the columns' names, by the phase each one times."""
    lines = [
        f"{len(before.keys() & after.keys())} in both, {len(before.keys() ^ after.keys())} in one only"
    ]
    for phase, column in columns.items():
        changes = ratios(before, after, column)
        if not changes:
            continue
        values = changes.values()
        lines.append(
            f"{phase}: median {median(values):.3f}, from {min(values):.3f} to {max(values):.3f}"
        )
        slower = sorted(
            ((x, key) for key, x in changes.items() if x > 1 + over / 100), reverse=True
        )
        lines += [f"  {' '.join(key)}: {x:.3f}" for x, key in slower]
    return lines


def changed(before: Rows, after: Rows) -> list[Key]:
    common = sorted(before.keys() & after.keys())
    return [key for key in common if before[key]["reply"] != after[key]["reply"]]


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--gaia", nargs=2, type=Path, metavar=("BEFORE", "AFTER"))
    parser.add_argument("--over", type=float, default=3.0, help="percent (3)")
    args = parser.parse_args()
    before, after = (read(path, "set", "played") for path in (args.before, args.after))
    phases = {phase: f"{phase}_wall_us" for phase in PHASES}
    print("\n".join(report(before, after, phases, args.over)))
    others = changed(before, after)
    if args.gaia:
        before, after = (read(path, "depth", "position") for path in args.gaia)
        print("Gaia:", "\n".join(report(before, after, {"wall": "wall_us"}, args.over)))
        others += changed(before, after)
    for key in others:
        print("another reply:", *key)
    if others:
        sys.exit(1)


if __name__ == "__main__":
    main()
