"""Record what MAME's processors do, one instruction at a time, as vectors for the emulator's tests.

    python3 tools/vintage/conformance/record.py --mame /usr/lib/mame/mame --roms rom [CORE …]

README.md, beside this file, says how. The vectors go to crates/retro-cpu/tests/vectors/.
"""

import argparse
import dataclasses
import gzip
import itertools
import json
import os
import random
import subprocess
import sys
import tempfile
from collections.abc import Iterator
from dataclasses import dataclass, field
from pathlib import Path

from case import Case, Core
from cores import CORES

HERE = Path(__file__).resolve().parent
WARM_UP = 4
VECTORS = HERE.parents[2] / "crates/retro-cpu/tests/vectors"


@dataclass
class Result:
    """What MAME did with a case."""

    name: str
    before: dict[str, int] = field(default_factory=dict)
    after: dict[str, int] = field(default_factory=dict)
    clocks: float = 0.0
    read: dict[tuple[str, int], int] = field(default_factory=dict)
    written: dict[tuple[str, int], int] = field(default_factory=dict)


def lines_of(case: Case) -> Iterator[str]:
    """The case as record.lua reads it."""
    yield f"C {case.seed} {case.steps} {case.name}"
    for name, value in case.registers.items():
        yield f"R {name} {value}"
    for name, value in case.lead.items():
        yield f"L {name} {value}"
    for (space, address), value in case.memory.items():
        yield f"M {space} {address} {value}"
    for space, mask in case.masks.items():
        yield f"K {space} {mask}"
    yield "E"


def registers(text: str) -> dict[str, int]:
    pairs = (pair.rsplit("=", 1) for pair in text.split())
    return {name: int(float(value)) for name, value in pairs}


def results(path: Path) -> Iterator[Result]:
    result = Result("")
    for line in path.read_text().splitlines():
        kind, rest = line[:1], line[2:]
        if kind == "C":
            result = Result(rest)
        elif kind == "I":
            result.before = registers(rest)
        elif kind == "F":
            result.after = registers(rest)
        elif kind == "T":
            result.clocks = float(rest)
        elif kind in "MW":
            space, address, value = rest.split()
            bytes_ = result.read if kind == "M" else result.written
            bytes_[space, int(address)] = int(value)
        elif kind == "E":
            yield result


def run(args: argparse.Namespace, core: Core, cases: list[Case], work: Path) -> Path:
    """MAME, without a screen or sound, on the cases: the file it wrote."""
    asked, answered = work / "cases.txt", work / "results.txt"
    asked.write_text("".join(f"{line}\n" for case in cases for line in lines_of(case)))
    environment = os.environ | {
        "RECORD_CPU": core.tag,
        "RECORD_IN": str(asked),
        "RECORD_OUT": str(answered),
        "RECORD_CLOCK": str(core.clock),
        "RECORD_SPACES": ",".join(core.spaces),
        "RECORD_INSIDE": ",".join(f"{space}={size}" for space, size in core.inside.items()),
        "RECORD_FILLER": "" if core.filler is None else str(core.filler),
        "RECORD_ITEMS": ",".join(
            name for name in [*core.registers, *core.hidden] if name[0] == "@"
        ),
        "SDL_VIDEODRIVER": "dummy",
        "SDL_AUDIODRIVER": "dummy",
        "QT_QPA_PLATFORM": "offscreen",
    }
    command = [args.mame, *core.machine, "-rompath", args.roms, "-homepath", str(work)]
    command += ["-debug", "-debugger", "none", "-video", "none", "-sound", "none"]
    command += ["-nothrottle", "-skip_gameinfo", "-noreadconfig", "-noplugins"]
    command += ["-autoboot_delay", "0", "-autoboot_script", str(HERE / "record.lua")]
    try:
        done = subprocess.run(
            command,
            cwd=work,
            env=environment,
            capture_output=True,
            text=True,
            check=False,
            timeout=args.timeout,
        )
    except subprocess.TimeoutExpired:
        # An instruction that never ends: an opcode the processor does not have.
        last = [line for line in answered.read_text().splitlines() if line.startswith("C ")][-1:]
        sys.exit(f"{core.name}: MAME still runs after {args.timeout} s, at {last}")
    if done.returncode != 0 or not answered.exists():
        text = [
            line
            for line in (done.stdout + done.stderr).splitlines()
            if "component image" not in line
        ]
        sys.exit("\n".join(["MAME failed:", *text[-20:]]))
    return answered


def vector(core: Core, case: Case, result: Result) -> dict[str, object] | None:
    """The case as the tests read it, or None when it touched what the core leaves to its board."""
    ram = result.read | {
        place: value for place, value in case.memory.items() if place[0] in core.inside
    }
    for place in list(ram) + list(result.written):
        if core.outside(*place):
            return None
    if any(result.before[name] != value for name, value in case.at.items()):
        return None
    core.settle(result.after)
    initial: dict[str, object] = {}
    final: dict[str, object] = {}
    for name, ours in core.registers.items():
        before, after = result.before[name], result.after[name]
        asked = case.registers.get(name, before)
        if before != asked:
            sys.exit(f"{core.name} {case.name}: {name} is {before}, not {asked}")
        # What is not given is 0.
        if before != 0:
            initial[ours] = before
        if after != before:
            final[ours] = after
    for space in core.spaces:
        cells = sorted((a, v) for (s, a), v in ram.items() if s == space)
        changed = sorted((a, v) for (s, a), v in result.written.items() if s == space)
        if cells:
            initial[core.spaces[space]] = [list(cell) for cell in cells]
        if changed:
            final[core.spaces[space]] = [list(cell) for cell in changed]
    cycles = result.clocks / core.clocks_per_cycle
    if core.timed and abs(cycles - round(cycles)) > 0.01:
        sys.exit(f"{core.name} {case.name}: {result.clocks} clocks")
    if core.too_long is not None and cycles >= core.too_long:
        return None
    made: dict[str, object] = {"name": case.name, "initial": initial, "final": final}
    if core.timed:
        made["cycles"] = round(cycles)
    if case.steps != 1:
        made["steps"] = case.steps
    return made


def record(args: argparse.Namespace, core: Core) -> None:
    source = random.Random(f"{core.name} 271")
    cases = [case for _ in range(core.spares) for case in core.cases(source)]
    # A few to throw away: the processor may still have its reset to finish.
    cases[:0] = [dataclasses.replace(cases[0]) for _ in range(WARM_UP)]
    for number, case in enumerate(cases):
        case.seed = number + 1
    made: list[dict[str, object]] = []
    kept: dict[str, int] = {}
    with tempfile.TemporaryDirectory(dir=args.work) as folder:
        answered = run(args, core, cases, Path(folder))
        answers = zip(cases, results(answered), strict=True)
        for case, result in itertools.islice(answers, WARM_UP, None):
            if result.name != case.name:
                sys.exit(f"{core.name}: {result.name} is not {case.name}")
            if kept.get(case.name, 0) == core.each:
                continue
            if (one := vector(core, case, result)) is not None:
                kept[case.name] = kept.get(case.name, 0) + 1
                made.append(one)
    made.sort(key=lambda one: str(one["name"]))
    short = {case.name for case in cases if kept.get(case.name, 0) < core.each}
    version = subprocess.run([args.mame, "-version"], capture_output=True, text=True, check=True)
    head = {
        "processor": core.name,
        "recorded_from": f"MAME {version.stdout.split()[0]}, {' '.join(core.machine)}, {core.tag}",
    }
    body = ",\n".join(json.dumps(one, separators=(",", ":")) for one in made)
    text = f'{json.dumps(head)[:-1]}, "cases": [\n{body}\n]}}\n'
    path = VECTORS / f"{core.name}.json.gz"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(gzip.compress(text.encode(), 9, mtime=0))
    print(
        f"{core.name}: {len(made)} cases of {len(kept)} kinds, {path.stat().st_size / 1024:.0f} KB"
        + (f"; fewer than {core.each} of {', '.join(sorted(short))}" if short else "")
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    parser.add_argument("--mame", default="mame", help="MAME's program")
    parser.add_argument("--roms", default="rom", help="the folders of the ROM archives")
    parser.add_argument("--work", help="where to put the temporary files")
    parser.add_argument("--timeout", type=float, default=300, help="seconds, for a processor")
    parser.add_argument("cores", nargs="*", metavar="CORE", help="; ".join(CORES))
    args = parser.parse_args()
    args.roms = ";".join(str(Path(folder).resolve()) for folder in args.roms.split(";"))
    for name in args.cores or CORES:
        record(args, CORES[name])


if __name__ == "__main__":
    main()
