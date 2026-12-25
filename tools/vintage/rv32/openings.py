"""Compare RV32 builds on every legal opening move, with fresh machines."""

import argparse
import csv
import os
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from run import DEFAULT_OPENINGS, MOVES, Timings, measure_phases

PHASES = ("boot", "input", "reply")
Environment = dict[str, str]


def paired(
    before: Path,
    after: Path,
    rom: Path,
    move: str,
    env: Environment,
    candidate: Environment | None = None,
    *,
    check_v5: bool = False,
) -> tuple[str | None, Timings, Timings]:
    def measure(build: Path, settings: Environment) -> tuple[Timings, str | None]:
        run = measure_phases(build, rom, PHASES, settings)
        if run is None:
            raise ValueError(f"{build} does not support {rom.stem}")
        return run

    a, reference = measure(before, env)

    def checked(settings: Environment, mode: str) -> Timings:
        phases, reply = measure(after, settings)
        if reference != reply or any(x[1] != y[1] for x, y in zip(a, phases, strict=True)):
            raise ValueError(f"{rom.stem} after {move}: {mode} guest time or reply changed")
        return phases

    settings = env if candidate is None else candidate
    b = checked(settings, "candidate")
    if check_v5 and rom.stem == "feagv5":
        # Spin waits depend on host scheduling. Only the serial run
        # contributes counts to the CSV.
        checked(dict(settings, V5_PARALLEL="1"), "two-thread")
    return reference, a, b


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("roms", type=Path)
    parser.add_argument("sets", nargs="+")
    parser.add_argument(
        "--control",
        action="append",
        default=[],
        help="additional set to test on 1.Na3 and 1.g4 only",
    )
    parser.add_argument(
        "--check-v5",
        action="store_true",
        help="also check V5 replies and guest times with two threads",
    )
    parser.add_argument("-j", type=int, default=4)
    args = parser.parse_args()
    if "V5_PARALLEL" in os.environ or "INTERPRET" in os.environ:
        parser.error("unset V5_PARALLEL and INTERPRET for deterministic JIT counts")

    def compare(pair: tuple[str, str]) -> list:
        name, move = pair
        rom = args.roms / f"{name}.zip"
        env = dict(os.environ, FIRST_MOVE=move)
        reply, a, b = paired(args.before, args.after, rom, move, env, check_v5=args.check_v5)
        return [
            name,
            move,
            reply,
            *(seconds for _, seconds in a),
            *(cost for cost, _ in a),
            *(cost for cost, _ in b),
        ]

    pairs = [(name, move) for move in MOVES for name in args.sets]
    pairs.extend((name, move) for name in args.control for move in DEFAULT_OPENINGS)
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(
        [
            "set",
            "played",
            "reply",
            "boot_s",
            "input_s",
            "search_s",
            "before_boot",
            "before_input",
            "before_search",
            "after_boot",
            "after_input",
            "after_search",
        ]
    )
    with ThreadPoolExecutor(args.j) as pool:
        out.writerows(pool.map(compare, pairs))


if __name__ == "__main__":
    main()
