"""Paired RV32 searches on all legal first moves, one fixed V11 binary."""
import argparse
import csv
import os
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from run import measure_phases


def compare(build, rom, move):
    env = dict(os.environ, FIRST_MOVE=move, AOT_REQUIRE="1")
    env.pop("AOT_DISABLE", None)
    phases = ("boot", "input", "reply")
    jit, reference = measure_phases(build, rom, phases, dict(env, AOT_DISABLE="1"))
    direct, reply = measure_phases(build, rom, phases, env)
    if reference != reply or any(a[1] != b[1] for a, b in zip(jit, direct, strict=True)):
        raise ValueError(f"{move}: guest time or reply changed")
    return move, reply, jit[-1][1], jit[-1][0], direct[-1][0]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    parser.add_argument("rom", type=Path)
    args = parser.parse_args()
    moves = [f"{file}2{file}{rank}" for rank in "34" for file in "abcdefgh"]
    moves += ["b1a3", "b1c3", "g1f3", "g1h3"]
    with ThreadPoolExecutor(4) as pool:
        rows = list(pool.map(lambda move: compare(args.build, args.rom, move), moves))
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(["played", "reply", "guest_seconds", "jit_search_instructions",
                  "direct_search_instructions"])
    out.writerows(rows)
    baseline, candidate = [sum(r[i] for r in rows if r[0] != "b1a3") for i in (3, 4)]
    print(f"19 held-out searches: {baseline} -> {candidate} ({candidate / baseline - 1:+.3%})",
          file=sys.stderr)


if __name__ == "__main__":
    main()
