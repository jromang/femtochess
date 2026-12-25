"""Verify and extract the four V11 variants in each CoreP4X boot."""

import argparse
import csv
import re
from collections.abc import Iterator
from pathlib import Path

import board


def decode(
    log: Path, trial: int, refs: dict[board.Opening, dict[str, str]], modes: list[str]
) -> Iterator[list]:
    text = log.read_text(errors="replace")
    if text.count("BOARDTEST FINISHED") != 1 or "BOARDTEST ERROR" in text:
        raise ValueError(f"{log}: expected one completed boot")
    parts = re.split(r"BOARDTEST TRACE (\w+)", text)
    if parts[1::2] != modes:
        raise ValueError(f"{log}: expected modes {modes}")
    for mode, section in zip(modes, parts[2::2], strict=True):
        games = {}
        board.read_trace(log, games, {}, {}, {}, text=section)
        if games.keys() != refs.keys():
            raise ValueError(f"{log}: unexpected set of games for {mode}")
        for key, (reply, phases, total) in sorted(games.items()):
            if reply != refs[key]["reply"]:
                raise ValueError(f"{log}: unexpected reply for {mode} {key}")
            row = [mode.lower(), trial, *key, reply, total]
            for phase in board.PHASES:
                guest, wall = phases[phase]
                expected = float(refs[key][phase + "_s"]) * 1e6
                if abs(guest - expected) >= 1 or wall <= 0:
                    raise ValueError(f"{log}: unexpected timing for {mode} {key} {phase}")
                row.extend([guest, wall, f"{guest / wall:.6f}"])
            yield row


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--in-place", action="store_true", help="FEMTOCHESS_BENCH_TRACES=2")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("logs", nargs="+", type=Path)
    args = parser.parse_args()
    if len(args.logs) < 3 or len({p.resolve() for p in args.logs}) != len(args.logs):
        parser.error("provide at least three distinct boots")
    modes = (
        ["Baseline", "Strict", "Linear", "InPlace"]
        if args.in_place
        else ["Baseline", "Layout", "Inline", "Grouped"]
    )
    with (board.HERE / "fidelity-exits.csv").open() as source:
        refs = {
            (r["set"], r["played"]): r
            for r in csv.DictReader(source)
            if r["set"] == "feagv11" and r["played"] in ("b1a3", "c2c3", "h2h3", "g2g4")
        }
    rows = [row for i, log in enumerate(args.logs, 1) for row in decode(log, i, refs, modes)]
    header = ["build", "trial", "set", "played", "reply", "go_us"]
    header += [f"{phase}_{unit}" for phase in board.PHASES for unit in ("guest_us", "wall_us", "x")]
    board.write_csv(args.out, header, rows)


if __name__ == "__main__":
    main()
