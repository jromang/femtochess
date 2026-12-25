"""Paired RV32 searches on all legal first moves, one fixed V11 binary."""

import argparse
import csv
import os
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from openings import MOVES, paired


def compare(build: Path, rom: Path, move: str) -> tuple[str, str | None, float, int, int]:
    env = dict(os.environ, FIRST_MOVE=move, AOT_REQUIRE="1")
    env.pop("AOT_DISABLE", None)
    reply, jit, direct = paired(build, build, rom, move, dict(env, AOT_DISABLE="1"), env)
    return move, reply, jit[-1][1], jit[-1][0], direct[-1][0]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    parser.add_argument("rom", type=Path)
    args = parser.parse_args()
    with ThreadPoolExecutor(4) as pool:
        rows = list(pool.map(lambda move: compare(args.build, args.rom, move), MOVES))
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(
        [
            "played",
            "reply",
            "guest_seconds",
            "jit_search_instructions",
            "direct_search_instructions",
        ]
    )
    out.writerows(rows)
    baseline, candidate = [sum(r[i] for r in rows if r[0] != "b1a3") for i in (3, 4)]
    print(
        f"19 held-out searches: {baseline} -> {candidate} ({candidate / baseline - 1:+.3%})",
        file=sys.stderr,
    )


if __name__ == "__main__":
    main()
