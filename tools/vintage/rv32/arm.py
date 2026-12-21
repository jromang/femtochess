"""Measure ARM replies and a takeback in QEMU using local MAME sets."""
import argparse
import csv
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from run import measure_phases

SETS = "risc2500 risc2500a montreux tascr30 tascr30a tascr30b tascr30g mrisc mrisca mrisc2".split()


def measure(build, rom, game):
    moves = ["b1a3", "d2d4", "g1f3"] if game else ["g2g4"]
    env = os.environ.copy()
    for key in ("ARM_GAME", "FIRST_MOVE", "JIT_EXITS"):
        env.pop(key, None)
    if game:
        env["ARM_GAME"] = "1"
    else:
        env["FIRST_MOVE"] = moves[0]
    with rom.open("rb") as data:
        run = subprocess.run(
            ["qemu-riscv32", "-plugin", build / "phases.so", build / "bench", rom.stem],
            stdin=data, capture_output=True, text=True, timeout=300, env=env,
        )
    if run.returncode:
        raise RuntimeError(f"{rom}: {run.stdout} {run.stderr}")
    lines = run.stdout.splitlines()
    counts = list(map(int, run.stderr.split()))
    if len(lines) != 2 + 5 * len(moves) or len(lines) != len(counts):
        raise ValueError(f"{rom}: unexpected timestamps")

    def phase(i, name):
        if lines[i] != f"start {name}" or not lines[i+1].startswith("end "):
            raise ValueError(f"{rom}: missing {name}")
        elapsed = float(lines[i+1].split()[1])
        return round(elapsed, 6), round((counts[i+1] - counts[i]) / elapsed)

    boot = phase(0, "boot")
    rows = []
    for index, played in enumerate(moves):
        i = 2 + index * 5
        if not lines[i+4].startswith("move "):
            raise ValueError(f"{rom}: missing reply")
        reply = lines[i+4].split()[1]
        rows.append([rom.stem, played, reply, *(boot if not index else ("", "")),
                     *phase(i, "input"), *phase(i+2, "reply")])
    return rows


def r40_references(args):
    """Four fresh games per model, using the corresponding R30 archive."""
    def measure_one(pair):
        name, move = pair
        env = dict(os.environ, FIRST_MOVE=move)
        for key in ("ARM_GAME", "JIT_EXITS"):
            env.pop(key, None)
        timings, reply = measure_phases(args.build, args.roms / f"{name}.zip",
                                        ("boot", "input", "reply"), env)
        return [name, move, reply, *(f"{t:.8f}".rstrip("0") for _, t in timings),
                *(n for n, _ in timings)]

    pairs = [(name, move) for move in ("b1a3", "g2g4", "h2h3", "c2c3")
             for name in ("tascr40", "tascr40a", "tascr40b", "tascr40g")]
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(["set", "played", "reply", "boot_s", "input_s", "search_s",
                  "boot_rv32", "input_rv32", "search_rv32"])
    with ThreadPoolExecutor(args.j) as pool:
        out.writerows(pool.map(measure_one, pairs))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    parser.add_argument("roms", type=Path)
    parser.add_argument("-j", type=int, default=4)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--r40", action="store_true", help="Tasc R40 fresh opening references")
    mode.add_argument("--compare", type=Path, metavar="CSV",
                        help="check replies and emulated durations against an earlier campaign")
    args = parser.parse_args()
    if args.r40:
        return r40_references(args)
    reference = {}
    if args.compare:
        with args.compare.open(newline="") as src:
            reference = {(row["set"], row["played"]): row for row in csv.DictReader(src)}
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(["set", "played", "reply", "boot_s", "boot_rv32_per_s",
                  "input_s", "input_rv32_per_s", "reply_s", "reply_rv32_per_s"])
    with ThreadPoolExecutor(args.j) as pool:
        jobs = [pool.submit(measure, args.build, args.roms / f"{name}.zip", game)
                for name in SETS for game in (True, False)]
        for job in jobs:
            for row in job.result():
                if args.compare:
                    key = (row[0], row[1])
                    before = reference.pop(key, None)
                    if before is None:
                        raise ValueError(f"{key} missing from reference")
                    for i, field in ((2, "reply"), (3, "boot_s"), (5, "input_s"), (7, "reply_s")):
                        if before[field] != str(row[i]):
                            raise ValueError(f"{key} {field} changed from {before[field]} to {row[i]}")
                out.writerow(row)
    if reference:
        raise ValueError(f"unmeasured reference rows: {list(reference)}")


if __name__ == "__main__":
    main()
