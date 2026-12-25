"""Decode independent fresh CoreP4X trials and summarize phase ratios."""

import argparse
import csv
import subprocess
import sys
from pathlib import Path
from statistics import median

import board


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--sets", required=True)
    parser.add_argument("logs", nargs="+", type=Path)
    args = parser.parse_args()
    if len({log.resolve() for log in args.logs}) != len(args.logs) or len(args.logs) < 3:
        parser.error("provide at least three distinct trial logs")
    samples = {}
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
            [sys.executable, board.__file__, "--sets", args.sets, "--out", out, log], check=True
        )
        with (out / "vintage.csv").open() as source:
            for row in csv.DictReader(source):
                for phase in board.PHASES:
                    key = row["set"], row["played"], phase
                    if not row[f"{phase}_x"]:
                        parser.error(f"{log}: missing phase ratio for {key}")
                    samples.setdefault(key, []).append(float(row[f"{phase}_x"]))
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
