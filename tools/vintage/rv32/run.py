"""Count RV32 instructions per emulated second on local MAME sets."""
import argparse
import csv
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


def measure(build, rom, game=None):
    phases = phase_names(game)
    with rom.open("rb") as data:
        run = subprocess.run(
            ["qemu-riscv32", "-plugin", build / "phases.so", build / "bench", rom.stem],
            stdin=data, capture_output=True, text=True, timeout=180,
            env=dict(os.environ, V10_GAME=game) if game else None,
        )
    if run.returncode == 77:
        return None
    if run.returncode:
        raise RuntimeError(f"{rom}: {run.stderr}")
    counts = list(map(int, run.stderr.split()))
    markers = run.stdout.splitlines()
    if len(counts) != 6 or len(markers) != 6:
        raise ValueError(f"{rom}: unexpected number of timestamps")
    row = [rom.stem]
    for i, phase in enumerate(phases):
        start, end = markers[2*i:2*i+2]
        if start != f"start {phase}" or not end.startswith("end "):
            raise ValueError(f"{rom}: unexpected markers")
        elapsed = float(end.split()[1])
        row.append(round((counts[2*i+1] - counts[2*i]) / elapsed))
    return row


def phase_names(game):
    if game:
        return ("b1a3" if game == "na3" else "e2e4", "d2d4", "g1f3")
    return ("boot", "poll", "play")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    parser.add_argument("roms", type=Path)
    parser.add_argument("sets", nargs="*")
    parser.add_argument("-j", type=int, default=4)
    parser.add_argument("--v10-game", choices=("e4", "na3"),
                        help="time the three Fidelity V10 replies from the board scenario")
    args = parser.parse_args()
    files = [args.roms / f"{s}.zip" for s in args.sets] or sorted(args.roms.glob("*.zip"))
    if args.v10_game:
        if args.sets and args.sets != ["feagv10"]:
            parser.error("--v10-game requires feagv10")
        files = [args.roms / "feagv10.zip"]
    if not files:
        parser.error("no ROM sets found")
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(["set", *phase_names(args.v10_game)])
    n = 0
    with ThreadPoolExecutor(args.j) as pool:
        rows = pool.map(lambda path: measure(args.build, path, args.v10_game), files)
        for rom, row in zip(files, rows):
            if row:
                out.writerow(row)
                n += 1
            elif args.sets:
                parser.error(f"unsupported set {rom.stem}")
    print(f"{n} measured, {len(files) - n} unsupported", file=sys.stderr)


if __name__ == "__main__":
    main()
