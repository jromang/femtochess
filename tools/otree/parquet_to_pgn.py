# /// script
# requires-python = ">=3.11"
# dependencies = ["pyarrow>=17"]
# ///
"""Lichess's games on Hugging Face (Lichess/standard-chess-games: parquet, CC0) as compact PGN
for femtochess-otree: only the games it keeps (both ratings, a result, neither abandoned nor
ended by a rules infraction, at the chosen speeds), only the tags it reads, and the first moves
without their comments. Each parquet file gives a PGN file of the same name in OUT_DIR, several
at a time.

    uv run tools/otree/parquet_to_pgn.py OUT_DIR FILE.parquet... [--speeds rapid,classical]
        [--plies 40] [--jobs 6]
"""

import argparse
import os
import re
import sys
from concurrent.futures import ProcessPoolExecutor

import pyarrow.compute as pc
import pyarrow.parquet as pq

COLUMNS = ["WhiteElo", "BlackElo", "Result", "Termination", "TimeControl", "movetext"]
RESULTS = {"1-0", "0-1", "1/2-1/2"}
UNWANTED = {"Abandoned", "Rules infraction"}
MOVE_NUMBER = re.compile(r"^\d+\.(\.\.)?$")


def speed(time_control: str | None) -> str | None:
    """Lichess's speed of a time control, as femtochess-otree sorts it (base + 40 × increment)."""
    if time_control == "-":
        return "correspondence"
    base, plus, increment = (time_control or "").partition("+")
    if not plus or not base.isdigit() or not increment.isdigit():
        return None
    estimate = int(base) + 40 * int(increment)
    if estimate < 180:
        return "bullet"
    if estimate < 480:
        return "blitz"
    if estimate < 1500:
        return "rapid"
    return "classical"


def first_moves(movetext: str, plies: int) -> str:
    """The first `plies` moves, numbered, without comments, numbers of Black's moves or result."""
    out, count = [], 0
    for token in movetext.split():
        if MOVE_NUMBER.match(token) or token in RESULTS or token == "*":
            continue
        if count % 2 == 0:
            out.append(f"{count // 2 + 1}.")
        out.append(token)
        count += 1
        if count >= plies:
            break
    return " ".join(out)


def convert(job: tuple[str, str, set[str], int]) -> tuple[str, int, int]:
    source, target, speeds, plies = job
    kept = read = 0
    speeds_of = {}
    with open(target + ".part", "w", encoding="utf-8") as out:
        for batch in pq.ParquetFile(source).iter_batches(batch_size=65536, columns=COLUMNS):
            read += batch.num_rows
            moves = pc.replace_substring_regex(batch.column("movetext"), r"\{[^}]*\}", "")
            rows = zip(
                batch.column("WhiteElo").to_pylist(),
                batch.column("BlackElo").to_pylist(),
                batch.column("Result").to_pylist(),
                batch.column("Termination").to_pylist(),
                batch.column("TimeControl").to_pylist(),
                moves.to_pylist(),
            )
            for white, black, result, termination, time_control, movetext in rows:
                if time_control not in speeds_of:
                    speeds_of[time_control] = speed(time_control) in speeds
                if (
                    not speeds_of[time_control]
                    or white is None
                    or black is None
                    or result not in RESULTS
                    or termination in UNWANTED
                    or not movetext
                ):
                    continue
                kept += 1
                out.write(
                    f'[WhiteElo "{white}"]\n[BlackElo "{black}"]\n[Result "{result}"]\n'
                    f'[TimeControl "{time_control}"]\n[Termination "{termination}"]\n\n'
                    f"{first_moves(movetext, plies)} {result}\n\n"
                )
    os.replace(target + ".part", target)
    return source, read, kept


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("out_dir")
    parser.add_argument("files", nargs="+")
    parser.add_argument("--speeds", default="rapid,classical")
    parser.add_argument("--plies", type=int, default=40)
    parser.add_argument("--jobs", type=int, default=6)
    args = parser.parse_args()
    os.makedirs(args.out_dir, exist_ok=True)
    speeds = set(args.speeds.split(","))
    jobs = []
    for source in args.files:
        name = os.path.basename(os.path.dirname(source)) + "-" + os.path.basename(source)
        target = os.path.join(args.out_dir, name.removesuffix(".parquet") + ".pgn")
        if not os.path.exists(target):
            jobs.append((source, target, speeds, args.plies))
    total_read = total_kept = 0
    with ProcessPoolExecutor(max_workers=args.jobs) as pool:
        for source, read, kept in pool.map(convert, jobs):
            total_read += read
            total_kept += kept
            print(f"{os.path.basename(source)}: {kept} of {read} games", file=sys.stderr)
    print(f"{total_kept} of {total_read} games kept", file=sys.stderr)


if __name__ == "__main__":
    main()
