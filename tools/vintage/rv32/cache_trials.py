"""Verify vintage games and extract P4 cache traffic, without private boot logs."""

import argparse
import csv
import re
from collections import Counter
from collections.abc import Iterator
from pathlib import Path

import board

LOCALITY = ["Baseline", "Chains", "Dense", "Combined"]
BUDGET = ["Combined", "Budget", "Reuse", "WideBudget"]
BYTES = ["Reuse", "Pairs", "Delayed", "Fused"]
RETURNS = ["Pairs", "Mono", "Multi", "Fanout"]
SPLIT = ["Multi", "Split", "Islands", "Cluster"]
LIVE = ["Cluster", "Sink", "Narrow", "Live"]
LOOPS = ["Sink", "Scan", "Probe", "Walk"]
WIDTH = ["Walk", "Extend", "Copies", "Flow"]
DEADLINES = ["Flow", "Counted", "LongBudget", "LongCounted"]
MEMORY = ["LongCounted", "Packed", "Paired", "Vector"]
BURSTS = ["LongCounted", "Stream", "Burst", "CompactBurst"]
SCHEDULE = ["Stream", "Latency", "Stagger", "Ahead"]
BYTE_TEST = ["Latency", "LateByte", "ByteTest", "LateTest"]
RELATIVE = ["Latency", "RelBoard", "RelStack", "RelSet"]

HEADER = [
    "l2_kib",
    "trial",
    "set",
    "played",
    "reply",
    "go_us",
    "phase",
    "guest_us",
    "wall_us",
    "cycles",
    "l1_i0_miss",
    "l1_i1_miss",
    "l1_d0_miss",
    "l1_d1_miss",
    "l1_i1_hit",
    "l1_i1_conflict",
    "l1_i1_reads",
    "l2_i1_hit",
    "l2_i1_miss",
    "l2_i1_reads",
    "l1_d1_reads",
    "l1_d1_writes",
    "l2_d1_reads",
    "l2_d1_writes",
]


# The reference row of each opening.
References = dict[board.Opening, dict[str, str]]


def references(
    *, z8: bool = False, u880: bool = False, korchnoi: bool = False, r40: bool = False
) -> References:
    refs = {}
    if r40:
        machines, sources = ("tascr40", "tascr40a", "tascr40b", "tascr40g"), ("r40",)
    elif korchnoi:
        machines, sources = ("cncchess3",), ("korchnoi",)
    elif u880:
        machines, sources = ("lc80e", "poly880s", "slc1a"), ("u880",)
    elif z8:
        machines, sources = ("miniscco", "cac_z8", "cbo_z8"), ("z8",)
    else:
        machines = ("feagv5", "feagv10", "feagv11")
        sources = ("fidelity-slices", "fidelity-exits")
    moves = ("b1a3", "c2c3", "h2h3", "g2g4")
    for stem in sources:
        with (board.HERE / f"{stem}.csv").open() as source:
            for row in csv.DictReader(source):
                if row["set"] in machines and row["played"] in moves:
                    refs[row["set"], row["played"]] = row
    if len(refs) != len(machines) * len(moves):
        raise ValueError(f"incomplete reference games for {machines}")
    return refs


def fidelity_r40_references(kib: int) -> References:
    """Match the short baseline or the full four-opening validation run."""
    games = references() | references(r40=True)
    if kib == 128:
        return {
            key: row
            for key, row in games.items()
            if key[0] in ("feagv11", "tascr40a", "tascr40b") and key[1] in ("b1a3", "g2g4")
        }
    if kib == 256:
        return {key: row for key, row in games.items() if key[0] != "feagv5"}
    raise ValueError(f"unsupported L2 size {kib}")


def decode(
    log: Path, trials: Counter[int], refs: References | None, *, modes: list[str] | None = None
) -> Iterator[list]:
    text = log.read_text(errors="replace")
    sizes = re.findall(r"P4L2 (\d+)", text)
    if (
        len(sizes) != 1
        or int(sizes[0]) not in (131072, 262144)
        or text.count("BOARDTEST FINISHED") != 1
        or "BOARDTEST ERROR" in text
        or "Failed to create task" in text
    ):
        raise ValueError(f"{log}: expected one completed boot and one L2 setting")
    kib = int(sizes[0]) // 1024
    # The original 128 KiB captures predate the worker stack marker.
    stacks = re.findall(r"P4V5PSRAM (\w+)", text)
    if (kib == 256 and stacks != ["true"]) or (kib == 128 and stacks not in ([], ["false"])):
        raise ValueError(f"{log}: unexpected V5 worker stack configuration")
    if refs is None:
        expected = [str(kib == 256).lower()]
        if stacks != expected or re.findall(r"P4ENGINEPSRAM (\w+)", text) != expected:
            raise ValueError(f"{log}: unexpected engine or V5 stack configuration")
        if "BOARDTEST TRACE " in text:
            raise ValueError(f"{log}: expected the default 68040 layout")
        refs = fidelity_r40_references(kib)
    trials[kib] += 1
    if modes:
        parts = re.split(r"BOARDTEST TRACE (\w+)", text)
        if (
            kib != 256
            or re.findall(r"P4ENGINEPSRAM (\w+)", text) != ["true"]
            or parts[1::2] != modes
        ):
            raise ValueError(f"{log}: unexpected cache, engine stack or trace modes")
        if "BOARDTEST BEGIN" in parts[0]:
            raise ValueError(f"{log}: unexpected games before the first mode")
        if (
            modes in (MEMORY, BURSTS, SCHEDULE, BYTE_TEST, RELATIVE)
            and parts[0].count("P4COPY verified") != 1
        ):
            raise ValueError(f"{log}: missing or repeated P4 copy verification")
        for mode, section in zip(parts[1::2], parts[2::2], strict=True):
            for row in samples(log, section, refs, kib, trials[kib]):
                yield [mode.lower(), *row]
    else:
        yield from samples(log, text, refs, kib, trials[kib])


def samples(log: Path, text: str, refs: References, kib: int, trial: int) -> Iterator[list]:
    games, counters, cache = {}, {}, {}
    board.read_trace(log, games, {}, {}, counters, text=text, cache=cache)
    if games.keys() != refs.keys():
        raise ValueError(f"{log}: unexpected set of games")
    for key, (reply, phases, total) in sorted(games.items()):
        if reply != refs[key]["reply"]:
            raise ValueError(f"{log}: unexpected reply for {key}")
        for phase in board.PHASES:
            guest, wall = phases[phase]
            if abs(guest - float(refs[key][phase + "_s"]) * 1e6) >= 1 or wall <= 0:
                raise ValueError(f"{log}: unexpected timing for {key} {phase}")
            if (key, phase) not in cache:
                raise ValueError(f"{log}: missing cache sample for {key} {phase}")
            cycles, *misses = counters[key][phase]
            values = [*misses, *cache[key, phase]]
            if cycles <= 0 or any(v < 0 or v >= 0xFFFFFFFF for v in values):
                raise ValueError(f"{log}: invalid counters for {key} {phase}")
            yield [kib, trial, *key, reply, total, phase, guest, wall, cycles, *values]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group()
    group.add_argument(
        "--v11-r40", action="store_true", help="Fidelity V11 and Tasc R40 cache comparison"
    )
    group.add_argument("--r40", action="store_true", help="Tasc R40 King and Gideon")
    group.add_argument("--korchnoi", action="store_true", help="Conic Computer Chess 7013")
    group.add_argument(
        "--u880", action="store_true", help="LC 80 Export, Poly 880 SC 1 and SLC 1 v2"
    )
    group.add_argument("--z8", action="store_true", help="Mini Sensory with and without cartridges")
    group.add_argument(
        "--locality",
        dest="modes",
        action="store_const",
        const=LOCALITY,
        help="FEMTOCHESS_BENCH_TRACES=3",
    )
    group.add_argument(
        "--budget",
        dest="modes",
        action="store_const",
        const=BUDGET,
        help="FEMTOCHESS_BENCH_TRACES=4",
    )
    group.add_argument(
        "--bytes", dest="modes", action="store_const", const=BYTES, help="FEMTOCHESS_BENCH_TRACES=5"
    )
    group.add_argument(
        "--returns",
        dest="modes",
        action="store_const",
        const=RETURNS,
        help="FEMTOCHESS_BENCH_TRACES=6",
    )
    group.add_argument(
        "--split", dest="modes", action="store_const", const=SPLIT, help="FEMTOCHESS_BENCH_TRACES=7"
    )
    group.add_argument(
        "--live", dest="modes", action="store_const", const=LIVE, help="FEMTOCHESS_BENCH_TRACES=8"
    )
    group.add_argument(
        "--loops", dest="modes", action="store_const", const=LOOPS, help="FEMTOCHESS_BENCH_TRACES=9"
    )
    group.add_argument(
        "--width",
        dest="modes",
        action="store_const",
        const=WIDTH,
        help="FEMTOCHESS_BENCH_TRACES=10",
    )
    group.add_argument(
        "--deadlines",
        dest="modes",
        action="store_const",
        const=DEADLINES,
        help="FEMTOCHESS_BENCH_TRACES=11",
    )
    group.add_argument(
        "--memory",
        dest="modes",
        action="store_const",
        const=MEMORY,
        help="FEMTOCHESS_BENCH_TRACES=12",
    )
    group.add_argument(
        "--bursts",
        dest="modes",
        action="store_const",
        const=BURSTS,
        help="FEMTOCHESS_BENCH_TRACES=13",
    )
    group.add_argument(
        "--schedule",
        dest="modes",
        action="store_const",
        const=SCHEDULE,
        help="FEMTOCHESS_BENCH_TRACES=14",
    )
    group.add_argument(
        "--byte-test",
        dest="modes",
        action="store_const",
        const=BYTE_TEST,
        help="FEMTOCHESS_BENCH_TRACES=15",
    )
    group.add_argument(
        "--relative",
        dest="modes",
        action="store_const",
        const=RELATIVE,
        help="FEMTOCHESS_BENCH_TRACES=16",
    )
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("logs", nargs="+", type=Path)
    args = parser.parse_args()
    if len({log.resolve() for log in args.logs}) != len(args.logs):
        parser.error("provide distinct trial logs")
    trials = Counter()
    # For the cross-machine comparison, the L2 size in each log
    # determines which subset of the references to check.
    refs = (
        None
        if args.v11_r40
        else references(z8=args.z8, u880=args.u880, korchnoi=args.korchnoi, r40=args.r40)
    )
    if args.modes and refs:
        refs = {key: row for key, row in refs.items() if key[0] == "feagv11"}
    rows = [row for log in args.logs for row in decode(log, trials, refs, modes=args.modes)]
    if args.v11_r40 and set(trials) != {128, 256}:
        parser.error("provide both 128 and 256 KiB logs")
    if min(trials.values()) < 3:
        parser.error("provide at least three boots per L2 setting")
    board.write_csv(args.out, ["mode", *HEADER] if args.modes else HEADER, rows)


if __name__ == "__main__":
    main()
