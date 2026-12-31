"""Measure DOS first replies in emulated time, one clean boot per trial."""

import argparse
import concurrent.futures
import csv
import multiprocessing
import subprocess
import sys
import zipfile
from dataclasses import asdict, dataclass
from pathlib import Path

from femtotools import sha256

from . import detect, pc, profiles


@dataclass(frozen=True)
class Job:
    lab: Path
    dirs: list[Path]
    cpu: str
    game: str
    move: str
    trial: int
    shots: Path | None
    limit: int
    adapter: pc.Adapter = pc.Adapter.VGA


@dataclass(frozen=True)
class Outcome:
    status: str
    reply: str | None = None
    response_ms: int | None = None
    indicator_to_reply_ms: int | None = None


def play(
    vm: pc.PC,
    game: str,
    move: str,
    photo: Path | None,
    limit: int,
    adapter: pc.Adapter = pc.Adapter.VGA,
) -> Outcome:
    if adapter is pc.Adapter.CGA:
        if game != "rex230":
            raise ValueError("CGA requires the RexChess board detector")
        # Acknowledge the BIOS equipment change before starting FreeDOS.
        vm.advance(9000)
        vm.type_keys([[0x3B]])
        vm.advance(24000)
    else:
        vm.advance(33000 if game not in ("genius3", "genius5") else 98000)
    vm.type_keys(profiles.codes(profiles.START.get(game, "")))
    # On a 486, Colossus also interprets the last Insert as selecting e4.
    if game == "colossus" and vm.cpu != "386":
        vm.type_keys(profiles.codes("1000 enter"))
    vm.advance(5500)
    if photo:
        vm.photo(photo.with_suffix(".before.png"))
    bounds = (294, 48, 352, 136) if adapter is pc.Adapter.CGA else profiles.BOARDS[game]
    before = vm.samples(bounds)
    marker = detect.REX_CGA if adapter is pc.Adapter.CGA else detect.MARKERS.get(game)
    if marker and marker.thinking(vm):
        raise ValueError("Search indicator active before the first move")
    *prefix, last = profiles.codes(profiles.move_keys(game, move))
    if isinstance(last, int):
        raise ValueError("A move must end with a key press")
    vm.type_keys(prefix)
    vm.key(last, True)
    previous = None
    thinking = None
    depth_seen = False
    candidate = None
    step = 5 if marker else 20
    for elapsed in range(step, limit + 1, step):
        vm.advance(step)
        if elapsed == 60:
            vm.key(last, False)
        after = vm.samples(bounds)
        if marker and not depth_seen and marker.thinking(vm):
            if thinking is None:
                thinking = elapsed
            depth_seen = marker.at_depth(vm)
        current = detect.reply(before, after, move, game)
        if current != previous:
            candidate = elapsed
            previous = current
        if current and candidate is not None and elapsed - candidate >= 400:
            if marker and (not depth_seen or thinking is None or thinking >= candidate):
                return Outcome("unverified", current, candidate)
            return Outcome(
                "observed",
                current,
                candidate,
                candidate - thinking if thinking is not None else None,
            )
    return Outcome("unresolved")


def measure(job: Job) -> dict[str, object]:
    game = job.game
    row = dict(game=game, cpu=job.cpu, move=job.move, trial=job.trial, sha256=None)
    outcome = Outcome("missing")
    try:
        archive = next(
            (p / (game + ".zip") for p in job.dirs if (p / (game + ".zip")).is_file()), None
        )
        if archive:
            row["sha256"] = sha256(archive)
            path = job.shots / f"{game}-{job.cpu}-{job.move}-{job.trial}" if job.shots else None
            with pc.game_pc(job.lab, job.cpu, game, archive, job.adapter) as vm:
                outcome = play(vm, game, job.move, path, job.limit, job.adapter)
                if path:
                    vm.photo(path.with_suffix(".after.png"))
    except (
        OSError,
        KeyError,
        ValueError,
        RuntimeError,
        subprocess.SubprocessError,
        zipfile.BadZipFile,
    ) as error:
        print(game, job.cpu, job.move, error, file=sys.stderr, flush=True)
        outcome = Outcome("error")
    if job.adapter is pc.Adapter.CGA:
        row["adapter"] = job.adapter.value
    return {**row, **asdict(outcome)}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lab", type=Path, default=Path("target/dos-lab"))
    parser.add_argument("--init", action="store_true")
    parser.add_argument(
        "--rex-cga", action="store_true", help="Separate CGA control for --game rex230"
    )
    parser.add_argument("--roms", type=Path, action="append")
    parser.add_argument("--cpu", nargs="+", choices=pc.CPUS, default=list(pc.CPUS))
    parser.add_argument("--game", nargs="+", choices=profiles.BOARDS, default=list(profiles.BOARDS))
    parser.add_argument("--move", nargs="+", choices=profiles.MOVES, default=profiles.MOVES)
    parser.add_argument("--repeat", type=int, help="default: 3 fixed-depth trials, 1 otherwise")
    parser.add_argument("--jobs", type=int, default=1)
    parser.add_argument("--shots", type=Path)
    parser.add_argument("--limit", type=int, default=36000)
    args = parser.parse_args()
    if args.rex_cga and args.game != ["rex230"]:
        parser.error("--rex-cga requires --game rex230")
    adapter = pc.Adapter.CGA if args.rex_cga else pc.Adapter.VGA
    if args.jobs < 1 or args.limit < 500 or (args.repeat is not None and args.repeat < 1):
        parser.error("Expected positive jobs and repeats and at least 500 ms")
    lab = args.lab.resolve()
    if sha256(lab / "FD14LITE.img") != pc.IMAGE:
        parser.error("Expected the original FreeDOS 1.4 LiteUSB image")
    if args.init:
        pc.initialise(lab)
        return
    if args.shots:
        args.shots.mkdir(parents=True, exist_ok=True)
    dirs = args.roms or [Path("rom"), lab / "roms"]
    jobs = [
        Job(lab, dirs, cpu, game, move, trial, args.shots, args.limit, adapter)
        for game in args.game
        for cpu in args.cpu
        for move in args.move
        for trial in range(1, 1 + (args.repeat or (3 if game in detect.MARKERS else 1)))
    ]
    with concurrent.futures.ProcessPoolExecutor(
        args.jobs, mp_context=multiprocessing.get_context("spawn")
    ) as pool:
        results = pool.map(measure, jobs)
        first = next(results)
        writer = csv.DictWriter(sys.stdout, first.keys(), lineterminator="\n")
        writer.writeheader()
        writer.writerow(first)
        for row in results:
            writer.writerow(row)
            sys.stdout.flush()


if __name__ == "__main__":
    main()
