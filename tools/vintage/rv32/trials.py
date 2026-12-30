"""Decode independent fresh CoreP4X trials and summarize phase ratios."""

import argparse
import csv
import subprocess
import sys
from pathlib import Path
from statistics import median

import board
from femtotools import ROOT

Game = dict[tuple[str, int], tuple[str, str]]


def recorded(sets: str) -> Game:
    """Use the host regression fixture, keeping Black's replies out of the firmware."""
    names = sets.split()
    if not names or len(set(names)) != len(names):
        raise ValueError("expected distinct machine names")
    expected = {}
    with (ROOT / "crates/retro/tests/it/golden.tsv").open(encoding="utf-8") as source:
        for name, black, _ in csv.reader(source, delimiter="\t"):
            if name in names:
                moves = black.split()
                if not moves or len(moves) % 2 or (name, 1) in expected:
                    raise ValueError(f"invalid recorded game for {name}")
                for index in range(0, len(moves), 2):
                    expected[name, index // 2 + 1] = moves[index], moves[index + 1]
    missing = [name for name in names if (name, 1) not in expected]
    if missing:
        raise ValueError(f"no recorded game for {missing}")
    return expected


def white_moves(expected: Game) -> str:
    games: dict[str, list[str]] = {}
    for (name, _), (move, _) in sorted(expected.items()):
        games.setdefault(name, [name]).append(move)
    return ",".join(" ".join(game) for game in games.values())


def check_line(path: Path, expected: Game) -> dict[tuple[str, int], float]:
    speeds = {}
    with path.open() as source:
        for row in csv.DictReader(source):
            key = row["set"], int(row["turn"])
            pair = row["played"], row["reply"]
            if key in speeds or expected.get(key) != pair:
                raise ValueError(
                    f"{path}: unexpected {pair} at {key}, expected {expected.get(key)}"
                )
            speeds[key] = float(row["search_x"])
    if speeds.keys() != expected.keys():
        raise ValueError(f"{path}: missing turns {expected.keys() - speeds.keys()}")
    return speeds


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--sets", required=True)
    parser.add_argument("--emit-lines", action="store_true", help="print FEMTOCHESS_BENCH_LINE")
    parser.add_argument("--golden", action="store_true", help="verify all recorded continuations")
    parser.add_argument("logs", nargs="*", type=Path)
    args = parser.parse_args()
    if args.emit_lines:
        if args.logs or args.golden or args.out:
            parser.error("--emit-lines takes only --sets")
        print(white_moves(recorded(args.sets)))
        return
    if not args.out:
        parser.error("provide an output directory with --out")
    if len({log.resolve() for log in args.logs}) != len(args.logs) or len(args.logs) < 3:
        parser.error("provide at least three distinct trial logs")
    expected = recorded(args.sets) if args.golden else {}
    options = ["--line", white_moves(expected)] if expected else []
    samples = {}
    turns: dict[tuple[str, int], list[float]] = {}
    for index, log in enumerate(args.logs, 1):
        trace = log.read_text(errors="replace")
        if (
            trace.count("BOARDTEST FINISHED") != 1
            or "BOARDTEST ERROR" in trace
            or "P4REPLAY " in trace
        ):
            parser.error(f"{log}: expected one completed fresh trial")
        out = args.out / f"trial-{index}"
        subprocess.run(
            [sys.executable, board.__file__, "--sets", args.sets, *options, "--out", out, log],
            check=True,
        )
        if expected:
            for key, speed in check_line(out / "line.csv", expected).items():
                turns.setdefault(key, []).append(speed)
        with (out / "vintage.csv").open() as source:
            for row in csv.DictReader(source):
                for phase in board.PHASES:
                    sample = row["set"], row["played"], phase
                    if not row[f"{phase}_x"]:
                        parser.error(f"{log}: missing phase ratio for {sample}")
                    samples.setdefault(sample, []).append(float(row[f"{phase}_x"]))
    if turns:
        board.write_csv(
            args.out / "line-summary.csv",
            ["set", "turn", "played", "reply", "trials", "min_x", "median_x", "max_x"],
            [
                (*key, *expected[key], len(values), min(values), median(values), max(values))
                for key, values in sorted(turns.items())
            ],
        )
    board.write_csv(
        args.out / "summary.csv",
        ["set", "played", "phase", "trials", "min_x", "median_x", "max_x"],
        [
            (*key, len(values), min(values), median(values), max(values))
            for key, values in sorted(samples.items())
        ],
    )


if __name__ == "__main__":
    main()
