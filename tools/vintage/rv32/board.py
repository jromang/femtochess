"""Decode the CoreP4X board-bench serial trace. Keep private board logs out of the CSV."""

import argparse
import csv
import re
import sys
from collections.abc import Collection, Iterable, Iterator
from pathlib import Path
from typing import Any

from run import DEFAULT_OPENINGS, parse_openings

sys.path.append(str(Path(__file__).resolve().parents[2]))
from femtotools import MACHINES, machines

HERE = Path(__file__).resolve().parent
PHASES = ("boot", "input", "search")
# A set and its first move.
Opening = tuple[str, str]
# The guest's and the board's microseconds of each phase.
Phases = dict[str, tuple[int, int]]
# The reply, its phases, and the whole search as the board saw it.
Games = dict[Opening, tuple[str, Phases, int]]
# By opening and mode: the reply, the search, its counters and the compilations.
Replays = dict[Any, tuple[str, tuple[int, int], tuple[int, ...], list[int]]]


def expected_moves(value: str) -> dict[tuple[str, int], str]:
    """The board runs one independent game per named set."""
    expected = {}
    for game in value.split(","):
        words = game.split()
        if len(words) < 2 or (words[0], 1) in expected:
            raise argparse.ArgumentTypeError("expected one set and its White moves per game")
        for turn, move in enumerate(words[1:], 1):
            expected[words[0], turn] = move
    return expected


def references(openings: Collection[str] = DEFAULT_OPENINGS) -> dict[Opening, str]:
    """Recorded opening replies for checking RV32 runs independently of speed."""
    replies = {}
    for stem, build in (
        # These physical runs include continuous games and three controls.
        # Prefer the independent QEMU replies for the controls.
        ("corep4x/p4-369-after", ""),
        ("corep4x/p4-369-consoles", ""),
        ("protected", ""),
        ("h8s-jit", ""),
        ("hmcs400", ""),
        ("arm", ""),
        ("r40", ""),
        ("z8", ""),
        ("u880", ""),
        ("korchnoi", ""),
        ("osa", "optimized"),
        ("maestro", ""),
        ("analyst", ""),
        ("sparc", ""),
        ("conchess", ""),
        ("milano", ""),
        ("saitek-dpp", ""),
        ("conic", ""),
        ("cc1", ""),
        ("berlin24", ""),
        ("modular24", ""),
        ("genius66", ""),
        ("elite2265", ""),
        ("ssapphire-openings", ""),
        ("elite2325", ""),
        ("elitev9", ""),
        ("chesscard", ""),
        ("chessmachine", ""),
        ("additions364", ""),
        # Fresh FemtoChess interpreter games. The 86Box PCs can play
        # different moves under their own opening books and time controls.
        ("dos-openings", ""),
    ):
        with (HERE / f"{stem}.csv").open() as source:
            for row in csv.DictReader(source):
                if row.get("turn", "start") != "start" or row["played"] not in openings:
                    continue
                if row.get("build", "") == build:
                    replies[row["set"], row["played"]] = row["reply"]
    return replies


def read_trace(
    path: Path,
    games: Games,
    gaia: dict[tuple[int, int], tuple[str, int, int]],
    lines: dict[tuple[str, int], tuple[str, str, Phases]],
    counters: dict[Any, dict[str, tuple[int, ...]]],
    replays: Replays | None = None,
    waits: list[list] | None = None,
    linked: list[list] | None = None,
    *,
    text: str | None = None,
    cache: dict[tuple[Any, str], tuple[int, ...]] | None = None,
) -> None:
    active = None
    mode = None
    compile_us = []
    phases = {}
    samples = {}
    if text is None:
        text = path.read_text(errors="replace")
    for n, line in enumerate(text.splitlines(), 1):
        if replays is not None and "P4REPLAY " in line:
            match line.split("P4REPLAY ", 1)[1].split():
                case ["BEGIN", name, move, kind] if not active and kind in ("first", "warm"):
                    active, mode = (name, move), kind
                    phases, samples, compile_us = {}, {}, []
                case ["END", name, move, kind, reply] if (name, move) == active and kind == mode:
                    if tuple(phases) != ("search",) or (active, mode) in replays:
                        raise ValueError(
                            f"{path}:{n}: missing search or duplicate replay for {active}"
                        )
                    replays[active, mode] = reply, phases["search"], samples["search"], compile_us
                    active = mode = None
                case _:
                    raise ValueError(f"{path}:{n}: unexpected replay boundary")
            continue
        if replays is not None and "P4PROMOTE " in line:
            cpu, duration, ok = line.split("P4PROMOTE ", 1)[1].split()
            if not active or mode != "cold" or tuple(phases) != PHASES[:2] or ok != "true":
                raise ValueError(
                    f"{path}:{n}: failed or unexpected promotion of {cpu} for {active}"
                )
            compile_us.append(int(duration))
            continue
        if active and linked is not None and "P4LINKED " in line:
            phase, entries, early, steps = line.split("P4LINKED ", 1)[1].split()
            if phase not in PHASES or not 0 <= int(early) <= int(entries) or int(steps) < 0:
                raise ValueError(f"{path}:{n}: invalid linked counters")
            linked.append([active[0], active[-1], mode, phase, entries, early, steps])
            continue
        if active and waits is not None and "P4WAIT " in line:
            phase, role, *values = line.split("P4WAIT ", 1)[1].split()
            if phase not in PHASES or role not in ("primary", "secondary") or len(values) != 4:
                raise ValueError(f"{path}:{n}: malformed wait counters")
            waits.append([active[0], active[-1], mode, phase, role, *map(int, values)])
            continue
        if active and "P4COUNTERS " in line:
            phase, *values = line.split("P4COUNTERS ", 1)[1].split()
            if phase not in PHASES or phase in samples or len(values) != 5:
                raise ValueError(f"{path}:{n}: malformed or duplicate counters for {active}")
            samples[phase] = tuple(map(int, values))
            continue
        if cache is not None and "P4CACHE " in line:
            phase, *values = line.split("P4CACHE ", 1)[1].split()
            if (
                not active
                or phase not in samples
                or (active, phase) in cache
                or len(values) != 10
                or phase in phases
            ):
                raise ValueError(f"{path}:{n}: malformed or duplicate cache record")
            cache[active, phase] = tuple(map(int, values))
            continue
        if "BOARDTEST " not in line:
            continue
        fields = line.split("BOARDTEST ", 1)[1].split()
        match fields:
            case ["GAIA", depth, index, reply, nodes, wall]:
                gaia[int(depth), int(index)] = reply, int(nodes), int(wall)
            case ["BEGIN", name, move]:
                if active or (name, move) in games:
                    raise ValueError(
                        f"{path}:{n}: overlapping or duplicate trial for {name} {move}"
                    )
                active = name, move
                mode, compile_us = "cold", []
                phases = {}
                samples = {}
            case ["LINE", name, turn, move]:
                index = int(turn)
                if (
                    active
                    or index < 1
                    or (name, index) in lines
                    or (index > 1 and (name, index - 1) not in lines)
                ):
                    raise ValueError(f"{path}:{n}: unexpected turn {turn} for {name}")
                active = name, index, move
                mode = "line"
                phases = {}
                samples = {}
            case ["PHASE", phase, guest, wall] if active and phase in PHASES:
                if phase in phases:
                    raise ValueError(f"{path}:{n}: duplicate phase for {active}")
                phases[phase] = int(guest), int(wall)
            case ["END", name, move, reply, wall] if active == (name, move):
                expected = {"turochamp": (), "microchess": ("search",)}.get(name, PHASES)
                if tuple(phases) == expected:
                    games[active] = reply, phases, int(wall)
                    counters[active] = samples
                    if replays is not None:
                        replays[active, mode] = (
                            reply,
                            phases["search"],
                            samples["search"],
                            compile_us,
                        )
                else:
                    raise ValueError(f"{path}:{n}: incomplete timing for {active}")
                active = None
            case ["REPLY", reply] if active and len(active) == 3:
                name, turn, move = active
                if tuple(phases) != (PHASES if turn == 1 else PHASES[1:]):
                    raise ValueError(f"{path}:{n}: incomplete timing for {active}")
                if phases["search"][1] <= 0:
                    raise ValueError(f"{path}:{n}: invalid search time for {active}")
                lines[name, turn] = move, reply, phases
                counters[active] = samples
                active = None
            case ["REPLY" | "LINE", *_]:
                raise ValueError(f"{path}:{n}: unexpected game boundary")
            case ["ERROR", *_]:
                print(f"{path}:{n}: {' '.join(fields)}", file=sys.stderr)
                active = None
    if active and len(active) == 3:
        raise ValueError(f"{path}: missing reply for {active}")


def write_csv(path: Path, header: Iterable[str], rows: Iterable[Iterable]) -> None:
    with path.open("w", newline="") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(header)
        writer.writerows(rows)


def replay_rows(games: Games, replays: Replays) -> Iterator[list]:
    modes = ("cold", "warm", "first")
    if replays.keys() != {(key, mode) for key in games for mode in modes}:
        raise ValueError("expected a fresh search and both replays per opening")
    for (key, mode), (reply, (guest, wall), counters, durations) in sorted(replays.items()):
        best, phases, _ = games[key]
        if reply != best or guest != phases["search"][0]:
            raise ValueError(f"replay changed move or guest time for {key} {mode}")
        yield [
            *key,
            mode,
            reply,
            guest,
            wall,
            f"{guest / wall:.6f}",
            len(durations),
            sum(durations),
            *counters,
        ]


def write_positions(source: Path, path: Path) -> None:
    """Use the benchmark positions of the GaiaChess revision pinned by this board."""
    text = source.read_text().split("const POSITIONS:")[1].split("];")[0]
    fens = re.findall(r'^    "([^"]+)",', text, re.M)
    if len(fens) != 27 or any(len(fen.split()) != 6 for fen in fens):
        raise ValueError(f"{source}: expected 27 benchmark FENs")
    path.write_text("\n".join(fens) + "\n")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", nargs="*", type=Path)
    parser.add_argument(
        "--positions", type=Path, help="extract positions from GaiaChess src/bench.rs"
    )
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument(
        "--sets", help="expected ROMs for a filtered run, as in FEMTOCHESS_BENCH_SETS"
    )
    parser.add_argument(
        "--openings",
        type=parse_openings,
        default=DEFAULT_OPENINGS,
        help="expected first moves, as in FEMTOCHESS_BENCH_OPENINGS",
    )
    parser.add_argument(
        "--gaia",
        action="store_true",
        help="require Gaia in a filtered run (FEMTOCHESS_BENCH_GAIA=1)",
    )
    parser.add_argument(
        "--line", type=expected_moves, help="comma-separated games as in FEMTOCHESS_BENCH_LINE"
    )
    parser.add_argument(
        "--replay", action="store_true", help="verify FEMTOCHESS_BENCH_REPLAY=1 runs"
    )
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    if args.positions:
        write_positions(args.positions, args.out / "positions.txt")
        if not args.logs:
            return
    if not args.logs:
        parser.error("provide logs or --positions")
    games, gaia, lines, counters = {}, {}, {}, {}
    replays = {} if args.replay else None
    waits, linked = [], []
    for path in args.logs:
        read_trace(path, games, gaia, lines, counters, replays, waits, linked)
    if linked:
        write_csv(
            args.out / "linked.csv",
            ["set", "played", "mode", "phase", "entries", "early_exits", "interpreter_steps"],
            linked,
        )
    if waits:
        write_csv(
            args.out / "waits.csv",
            [
                "set",
                "played",
                "mode",
                "phase",
                "role",
                "native_work_cycles",
                "native_wait_cycles",
                "rust_wait_cycles",
                "fallback_cycles",
            ],
            waits,
        )
    if replays is not None:
        rows = list(replay_rows(games, replays))
        write_csv(
            args.out / "replay.csv",
            [
                "set",
                "played",
                "mode",
                "reply",
                "guest_us",
                "wall_us",
                "x",
                "promotions",
                "compile_us_sum",
                "cycles",
                "i0",
                "i1",
                "d0",
                "d1",
            ],
            rows,
        )
    if any(counters.values()):
        # Older firmware reports only the low 32 bits of cycles.
        rows = [
            (key[0], key[1] if len(key) == 3 else None, key[-1], phase, *values)
            for key, samples in counters.items()
            for phase, values in samples.items()
        ]
        write_csv(
            args.out / "counters.csv",
            ["set", "turn", "played", "phase", "cycles", "i0", "i1", "d0", "d1"],
            rows,
        )

    if args.line and args.line != {key: row[0] for key, row in lines.items()}:
        parser.error("incomplete or unexpected game")
    if lines:
        rows = []
        for key, (move, reply, phases) in sorted(lines.items()):
            guest, wall = phases["search"]
            rows.append([*key, move, reply, guest, wall, f"{guest / wall:.6f}"])
        write_csv(
            args.out / "line.csv",
            ["set", "turn", "played", "reply", "search_guest_us", "search_wall_us", "search_x"],
            rows,
        )

    write_csv(
        args.out / "gaia.csv",
        ["depth", "position", "reply", "nodes", "wall_us"],
        [(*key, *row) for key, row in sorted(gaia.items())],
    )
    for depth in sorted({depth for depth, _ in gaia}):
        rows = [v for k, v in gaia.items() if k[0] == depth]
        nodes = sum(n for _, n, _ in rows)
        wall = sum(us for _, _, us in rows) / 1e6
        print(
            f"Gaia depth {depth}: {len(rows)} positions, {nodes} nodes / {wall:.3f}s = {nodes / wall:.1f} nps"
        )

    refs = references(args.openings)
    names = [machine["set"] for machine in machines(MACHINES.read_text(encoding="utf-8"))]
    if args.sets is not None:
        selected = args.sets.split()
        if not selected or set(selected) - set(names):
            parser.error("expected a space-separated list of registered vintage sets")
        names = selected
    expected = {(name, move) for name in names for move in args.openings}
    rows = []
    differences = []
    for key, (reply, phases, total) in sorted(games.items()):
        row = [*key, reply, total]
        if key not in refs and key[0] not in ("turochamp", "microchess"):
            differences.append((key, "missing reference", reply))
        elif key in refs and refs[key] != reply:
            differences.append((key, refs[key], reply))
        for phase in PHASES:
            guest, wall = phases.get(phase, (None, None))
            row.extend((guest, wall, f"{guest / wall:.6f}" if wall else None))
        rows.append(row)
    header = ["set", "played", "reply", "go_us"]
    header += [f"{phase}_{unit}" for phase in PHASES for unit in ("guest_us", "wall_us", "x")]
    write_csv(args.out / "vintage.csv", header, rows)
    missing = expected - games.keys()
    print(
        f"{len(games)}/{len(expected)} vintage replies, {len(refs.keys() & games.keys())} comparable, {len(differences)} differences"
    )
    for item in differences:
        print("reply mismatch:", *item)
    if missing:
        print(
            "Missing sets:",
            " ".join(name for name in names if any((name, m) in missing for m in args.openings)),
        )
    expected_gaia = (
        set() if args.sets and not args.gaia else {(9, i) for i in range(27)} | {(12, 0)}
    )
    if set(gaia) != expected_gaia:
        print(
            f"Gaia rows: expected {len(expected_gaia)}, found {len(gaia)}. Check the --gaia flag and capture."
        )
    if missing or differences or games.keys() - expected or set(gaia) != expected_gaia:
        sys.exit(1)


if __name__ == "__main__":
    main()
