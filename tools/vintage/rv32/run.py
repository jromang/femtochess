"""Count RV32 instructions per emulated second on local MAME sets."""

import argparse
import csv
import os
import subprocess
import sys
from collections.abc import Mapping, Sequence
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

DEFAULT_OPENINGS = ("b1a3", "g2g4")
MOVES = [f"{file}2{file}{rank}" for rank in "34" for file in "abcdefgh"]
MOVES += ["b1a3", "b1c3", "g1f3", "g1h3"]


# For each phase: host instructions, and guest seconds.
Timings = list[tuple[int, float]]


def parse_openings(value: str) -> list[str]:
    moves = value.split()
    if not moves or len(set(moves)) != len(moves) or set(moves) - set(MOVES):
        raise argparse.ArgumentTypeError("expected distinct legal first moves separated by spaces")
    return moves


SHARED_ARCHIVES = {
    "feagv2": "feagv4b",
    "feagv3": "feagv4a",
    "feagv6": "feagv7b",
    "feagv6_oc": "feagv7b",
    "feagv7a_oc": "feagv7a",
    "feagv7c_oc": "feagv7c",
    "feagv9": "feagv7",
    "feagv9_oc": "feagv7",
    "feagv9a": "feagv7a",
    "feagv9a_oc": "feagv7a",
    "feagv9b": "feagv7b",
    "feagv9b_oc": "feagv7b",
    "feagv9c": "feagv7c",
    "feagv9c_oc": "feagv7c",
    "gen32_oc": "gen32",
    "gen32a_oc": "gen32a",
    "gen32l_oc": "gen32l",
    "berl16l_oc": "berl16l",
    "osa_maestrod2": "osa_analyst",
    "osa_analystc1": "osa_maestroc1",
    "osa_analystc2": "osa_maestroc2",
    "osa_analystc3": "osa_maestroc3",
    "osa_analystd1": "osa_maestro",
    "osa_analystdp": "osa_maestrodp",
    "osa_analystdpp": "osa_maestrodpp",
}


def measure(build: Path, rom: Path, game: str | None = None) -> list | None:
    phases = phase_names(game)
    env = None
    if game:
        key = "FIRST_MOVE" if phases[-1] == "reply" else "V10_GAME"
        env = {**os.environ, key: game}
    result = measure_phases(build, rom, phases, env)
    if result is None:
        return None
    timings, reply = result
    row = [rom.stem, *(round(count / elapsed) for count, elapsed in timings)]
    if reply:
        row.append(reply)
    return row


def measure_phases(
    build: Path, rom: Path, phases: Sequence[str], env: Mapping[str, str] | None
) -> tuple[Timings, str | None] | None:
    """Keep raw instruction counts for aggregate or paired measurements."""
    archive = rom
    if rom.stem in ("tascr40", "tascr40a", "tascr40b", "tascr40g"):
        archive = rom.with_name(rom.name.replace("tascr40", "tascr30"))
    elif rom.stem in SHARED_ARCHIVES:
        archive = rom.with_name(SHARED_ARCHIVES[rom.stem] + ".zip")
    with archive.open("rb") as data:
        run = subprocess.run(
            ["qemu-riscv32", "-plugin", build / "phases.so", build / "bench", rom.stem],
            stdin=data,
            capture_output=True,
            text=True,
            timeout=180,
            env=env,
            check=False,
        )
    if run.returncode == 77:
        return None
    if run.returncode:
        raise RuntimeError(f"{rom}: {run.stderr}")
    counts = list(map(int, run.stderr.split()))
    markers = run.stdout.splitlines()
    with_reply = phases[-1] == "reply"
    if len(counts) != 6 + with_reply or len(markers) != 6 + with_reply:
        raise ValueError(f"{rom}: unexpected number of timestamps")
    timings = []
    for i, phase in enumerate(phases):
        start, end = markers[2 * i : 2 * i + 2]
        if start != f"start {phase}" or not end.startswith("end "):
            raise ValueError(f"{rom}: unexpected markers")
        elapsed = float(end.split()[1])
        timings.append((counts[2 * i + 1] - counts[2 * i], elapsed))
    reply = None
    if with_reply:
        if not markers[-1].startswith("move "):
            raise ValueError(f"{rom}: missing reply")
        reply = markers[-1].split()[1]
    return timings, reply


def phase_names(game: str | None) -> tuple[str, str, str]:
    if game in DEFAULT_OPENINGS:
        return ("boot", "input", "reply")
    if game:
        return ("b1a3" if game == "na3" else "e2e4", "d2d4", "g1f3")
    return ("boot", "poll", "play")


def write_references(args: argparse.Namespace, sets: Sequence[str], moves: Sequence[str]) -> None:
    """One fresh game per model and opening, with raw counts and guest durations."""

    def measure_one(pair: tuple[str, str]) -> list:
        name, move = pair
        env = dict(os.environ, FIRST_MOVE=move)
        for key in ("ARM_GAME", "JIT_EXITS"):
            env.pop(key, None)
        result = measure_phases(
            args.build, args.roms / f"{name}.zip", ("boot", "input", "reply"), env
        )
        if result is None:
            raise ValueError(f"{args.build} does not support {name}")
        timings, reply = result
        return [
            name,
            move,
            reply,
            *(f"{t:.8f}".rstrip("0").rstrip(".") for _, t in timings),
            *(n for n, _ in timings),
        ]

    pairs = [(name, move) for move in moves for name in sets]
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(
        [
            "set",
            "played",
            "reply",
            "boot_s",
            "input_s",
            "search_s",
            "boot_rv32",
            "input_rv32",
            "search_rv32",
        ]
    )
    with ThreadPoolExecutor(args.j) as pool:
        out.writerows(pool.map(measure_one, pairs))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    parser.add_argument("roms", type=Path)
    parser.add_argument("sets", nargs="*")
    parser.add_argument("-j", type=int, default=4)
    parser.add_argument(
        "--openings",
        type=parse_openings,
        help="first moves for --references, as in FEMTOCHESS_BENCH_OPENINGS",
    )
    scenario = parser.add_mutually_exclusive_group()
    scenario.add_argument(
        "--references", action="store_true", help="record board references (default 1.Na3 and 1.g4)"
    )
    scenario.add_argument(
        "--first-move",
        choices=DEFAULT_OPENINGS,
        help="time startup, move input and a complete reply (h8, avr, sparc or arm build)",
    )
    scenario.add_argument(
        "--v10-game",
        choices=("e4", "na3"),
        help="time the three Fidelity V10 replies from the board scenario",
    )
    args = parser.parse_args()
    if args.openings and not args.references:
        parser.error("--openings requires --references")
    if args.references:
        if not args.sets:
            parser.error("--references needs at least one set")
        return write_references(args, args.sets, args.openings or DEFAULT_OPENINGS)
    files = [args.roms / f"{s}.zip" for s in args.sets] or sorted(args.roms.glob("*.zip"))
    if args.v10_game:
        if args.sets and args.sets != ["feagv10"]:
            parser.error("--v10-game requires feagv10")
        files = [args.roms / "feagv10.zip"]
    if args.first_move and not args.sets:
        parser.error("--first-move needs at least one set")
    game = args.first_move or args.v10_game
    if not files:
        parser.error("no ROM sets found")
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(["set", *phase_names(game)] + (["move"] if args.first_move else []))
    n = 0
    with ThreadPoolExecutor(args.j) as pool:
        rows = pool.map(lambda path: measure(args.build, path, game), files)
        for rom, row in zip(files, rows):
            if row:
                out.writerow(row)
                n += 1
            elif args.sets:
                parser.error(f"unsupported set {rom.stem}")
    print(f"{n} measured, {len(files) - n} unsupported", file=sys.stderr)


if __name__ == "__main__":
    main()
