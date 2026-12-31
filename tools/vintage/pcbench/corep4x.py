"""Summarise physical board runs alongside 86Box, preserving missing cases."""

import argparse
import csv
import statistics
import sys
from collections import defaultdict
from collections.abc import Iterable, Iterator
from dataclasses import dataclass
from pathlib import Path
from typing import TextIO

from . import detect, pc, profiles


@dataclass(frozen=True)
class Case:
    game: str
    move: str


@dataclass(frozen=True)
class Phase:
    guest: int
    wall: int


@dataclass(frozen=True)
class Run:
    case: Case
    reply: str
    boot: Phase
    entry: Phase
    search: Phase
    label: Phase | None = None


def runs(lines: Iterable[str]) -> Iterator[Run]:
    """Only accept complete trials. USB can also carry logs from other tasks."""
    case = None
    phases: dict[str, Phase] = {}
    for line in lines:
        if line.startswith("COMET LABEL "):
            if not case or case.game != "comet" or phases.keys() != {"boot", "input"}:
                raise ValueError("Unexpected Comet label")
            _, _, cycles, wall = line.split()
            phases["label"] = Phase(int(cycles), int(wall))
            continue
        if not line.startswith("BOARDTEST "):
            continue
        match line.split()[1:]:
            case ["BEGIN", game, move] if case is None:
                case = Case(game, move)
                phases.clear()
            case ["PHASE", name, guest, wall] if case and name not in phases:
                phases[name] = Phase(int(guest), int(wall))
            case ["END", game, move, reply, _] if case and Case(game, move) == case:
                label = phases.pop("label", None)
                if phases.keys() != {"boot", "input", "search"} or reply not in detect.REPLIES:
                    raise ValueError(f"Incomplete or invalid trial for {case}")
                if (
                    any(p.guest < 0 or p.wall < 0 for p in phases.values())
                    or not phases["search"].wall
                ):
                    raise ValueError(f"Invalid phase time for {case}")
                if label and not (label.guest > 0 and 0 < label.wall <= phases["search"].wall):
                    raise ValueError("Invalid Comet label interval")
                yield Run(case, reply, phases["boot"], phases["input"], phases["search"], label)
                case = None
            case ["PHASE", *_] if case is None:
                # The separate multi-move replay also reports its phases.
                continue
            case ["BEGIN" | "END" | "ERROR" | "PHASE", *_]:
                raise ValueError(f"Unexpected record: {line.strip()}")
    if case:
        raise ValueError(f"Unfinished trial for {case}")


def summarise(samples: list[Run]) -> dict[str, object]:
    if any(s.label for s in samples):
        raise ValueError("Use --comet-restart for the separate control")
    if not samples:
        return {"trials": 0, "status": "missing"}
    replies = sorted({s.reply for s in samples})
    result: dict[str, object] = {"trials": len(samples), "reply": "/".join(replies)}
    if len(replies) != 1 or len({s.search.guest for s in samples}) != 1:
        return dict(result, status="varied")
    return dict(
        result,
        status="observed",
        boot_us=statistics.median(s.boot.wall for s in samples),
        input_us=statistics.median(s.entry.wall for s in samples),
        search_us=statistics.median(s.search.wall for s in samples),
        guest_search_us=samples[0].search.guest,
    )


def report(reference: TextIO, samples: Iterable[Run], output: TextIO) -> None:
    groups: dict[Case, list[Run]] = defaultdict(list)
    for sample in samples:
        groups[sample.case].append(sample)
    by_case: dict[Case, dict[str, dict[str, str]]] = {}
    for row in csv.DictReader(reference):
        key = Case(row["game"], row["move"])
        targets = by_case.setdefault(key, {})
        cpu = row["cpu"]
        if cpu not in pc.CPUS or cpu in targets:
            raise ValueError(f"Unknown or duplicate CPU for {key}")
        targets[cpu] = row
    if extra := groups.keys() - by_case.keys():
        raise ValueError(f"No PC reference for {extra}")
    fields = [
        "game",
        "move",
        "trials",
        "status",
        "reply",
        "boot_us",
        "input_us",
        "search_us",
        "guest_search_us",
        "pc_interval",
    ]
    for cpu in pc.CPUS:
        fields.extend([f"{cpu}_status", f"{cpu}_reply", f"{cpu}_ms"])
    writer = csv.DictWriter(output, fields, lineterminator="\n")
    writer.writeheader()
    for key, targets in by_case.items():
        fixed = key.game in detect.MARKERS
        interval = "indicator_to_reply_ms" if fixed else "response_ms"
        result = summarise(groups[key])
        result.update(game=key.game, move=key.move, pc_interval=interval)
        for cpu in pc.CPUS:
            row = targets.get(cpu, {})
            result[f"{cpu}_status"] = row.get("status", "missing")
            result[f"{cpu}_reply"] = row.get("reply", "")
            result[f"{cpu}_ms"] = row.get(interval, "")
        writer.writerow(result)


def read_logs(paths: list[Path], fixed: bool) -> Iterator[Run]:
    for path in paths:
        with path.open(errors="replace") as source:
            for sample in runs(source):
                if (
                    sample.case.move in profiles.MOVES
                    and (sample.case.game in detect.MARKERS) == fixed
                ):
                    yield sample


def comet_trials(samples: Iterable[Run], output: TextIO) -> None:
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow(["move", "reply", "driver_us", "label_cycles", "label_us"])
    for sample in samples:
        if sample.case.game != "comet":
            continue
        if not sample.label:
            raise ValueError("Missing Comet label interval")
        writer.writerow(
            [
                sample.case.move,
                sample.reply,
                sample.search.wall,
                sample.label.guest,
                sample.label.wall,
            ]
        )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--comet-restart", action="store_true", help="Extract Comet label times from --fixed logs"
    )
    parser.add_argument(
        "--fixed", type=Path, action="append", default=[], help="No-book fixed-depth log"
    )
    parser.add_argument("logs", type=Path, nargs="*", help="Normal driver logs")
    args = parser.parse_args()
    if args.comet_restart:
        if not args.fixed or args.logs:
            parser.error("Provide only --fixed logs for the Comet control")
        comet_trials(read_logs(args.fixed, True), sys.stdout)
        return
    samples = [*read_logs(args.fixed, True), *read_logs(args.logs, False)]
    with Path(__file__).with_name("results.csv").open(newline="") as reference:
        report(reference, samples, sys.stdout)


if __name__ == "__main__":
    main()
