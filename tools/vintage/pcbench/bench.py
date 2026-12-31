"""Measure DOS first replies in emulated time, one clean boot per trial."""

import argparse
import concurrent.futures
import csv
import multiprocessing
import subprocess
import sys
import zipfile
from dataclasses import asdict, dataclass
from enum import Enum
from pathlib import Path

from femtotools import sha256

from . import detect, pc, profiles


class Control(Enum):
    STANDARD = "standard"
    REX_CGA = "rex-cga"
    COMET_RESTART = "comet-restart"

    @property
    def adapter(self) -> pc.Adapter:
        return pc.Adapter.CGA if self is Control.REX_CGA else pc.Adapter.VGA

    def startup(self, game: str) -> str:
        if self is Control.REX_CGA and game != "rex230":
            raise ValueError("CGA requires the RexChess board detector")
        if self is Control.COMET_RESTART:
            if game != "comet":
                raise ValueError("The restart command requires Comet")
            return profiles.COMET_RESTART
        return profiles.START.get(game, "")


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
    control: Control = Control.STANDARD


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
    control: Control = Control.STANDARD,
) -> Outcome:
    startup = control.startup(game)
    adapter = control.adapter
    if adapter is pc.Adapter.CGA:
        # Acknowledge the BIOS equipment change before starting FreeDOS.
        vm.advance(9000)
        vm.type_keys([[0x3B]])
        vm.advance(24000)
    else:
        vm.advance(33000 if game not in ("genius3", "genius5") else 98000)
    vm.type_keys(profiles.codes(startup))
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


@dataclass(frozen=True)
class CometSearch:
    label_us: int
    visits_1585f: int
    visits_1687c: int

    @classmethod
    def parse(cls, line: bytes, cpu: str) -> "CometSearch":
        start, end, first, second = map(int, line.split())
        if not (0 < start < end and first > 0 and second > 0):
            raise ValueError("Incomplete Comet search markers")
        return cls(round((end - start) * 1_000_000 / pc.CPUS[cpu][1]), first, second)


def measure(job: Job) -> dict[str, object]:
    game = job.game
    row = dict(game=game, cpu=job.cpu, move=job.move, trial=job.trial, sha256=None)
    outcome = Outcome("missing")
    search = None
    try:
        archive = next(
            (p / (game + ".zip") for p in job.dirs if (p / (game + ".zip")).is_file()), None
        )
        if archive:
            row["sha256"] = sha256(archive)
            path = job.shots / f"{game}-{job.cpu}-{job.move}-{job.trial}" if job.shots else None
            with pc.game_pc(job.lab, job.cpu, game, archive, job.control.adapter) as vm:
                outcome = play(vm, game, job.move, path, job.limit, job.control)
                if path:
                    vm.photo(path.with_suffix(".after.png"))
                if job.control is Control.COMET_RESTART and outcome.status == "observed":
                    vm.send("comet")
                    search = CometSearch.parse(vm.output.readline(128), job.cpu)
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
    if job.control is Control.REX_CGA:
        row["adapter"] = job.control.adapter.value
    if job.control is Control.COMET_RESTART:
        row["control"] = job.control.value
        row.update(asdict(search) if search else dict.fromkeys(CometSearch.__annotations__))
    return {**row, **asdict(outcome)}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lab", type=Path, default=Path("target/dos-lab"))
    parser.add_argument("--init", action="store_true")
    controls = parser.add_mutually_exclusive_group()
    parser.set_defaults(control=Control.STANDARD)
    for control in (Control.REX_CGA, Control.COMET_RESTART):
        controls.add_argument(
            "--" + control.value, dest="control", action="store_const", const=control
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
    for game in args.game:
        try:
            args.control.startup(game)
        except ValueError as error:
            parser.error(str(error))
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
        Job(lab, dirs, cpu, game, move, trial, args.shots, args.limit, args.control)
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
