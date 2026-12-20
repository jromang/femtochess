"""Compare RV32 builds on every legal opening move, with fresh machines."""
import argparse
import csv
import os
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from run import measure_phases

MOVES = [f"{file}2{file}{rank}" for rank in "34" for file in "abcdefgh"]
MOVES += ["b1a3", "b1c3", "g1f3", "g1h3"]
PHASES = ("boot", "input", "reply")


def paired(before, after, rom, move, env, candidate=None):
    def measure(build, settings):
        run = measure_phases(build, rom, PHASES, settings)
        if run is None:
            raise ValueError(f"{build} does not support {rom.stem}")
        return run

    a, reference = measure(before, env)
    b, reply = measure(after, env if candidate is None else candidate)
    if reference != reply or any(x[1] != y[1] for x, y in zip(a, b, strict=True)):
        raise ValueError(f"{rom.stem} after {move}: guest time or reply changed")
    return reply, a, b


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("roms", type=Path)
    parser.add_argument("sets", nargs="+")
    parser.add_argument("--control", action="append", default=[],
                        help="additional set to test on 1.Na3 and 1.g4 only")
    parser.add_argument("-j", type=int, default=4)
    args = parser.parse_args()
    if "V5_PARALLEL" in os.environ or "INTERPRET" in os.environ:
        parser.error("unset V5_PARALLEL and INTERPRET for deterministic JIT counts")

    def compare(pair):
        name, move = pair
        rom = args.roms / f"{name}.zip"
        reply, a, b = paired(args.before, args.after, rom, move, dict(os.environ, FIRST_MOVE=move))
        return [name, move, reply, *(seconds for _, seconds in a),
                *(cost for cost, _ in a), *(cost for cost, _ in b)]

    pairs = [(name, move) for move in MOVES for name in args.sets]
    pairs.extend((name, move) for name in args.control for move in ("b1a3", "g2g4"))
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(["set", "played", "reply", "boot_s", "input_s", "search_s",
                  "before_boot", "before_input", "before_search",
                  "after_boot", "after_input", "after_search"])
    with ThreadPoolExecutor(args.j) as pool:
        out.writerows(pool.map(compare, pairs))


if __name__ == "__main__":
    main()
