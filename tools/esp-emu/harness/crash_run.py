"""The crashes' scenario (#278): what the starts after a crash make of it."""

import argparse
import pathlib
import queue
import re
import shutil
import subprocess
import sys
import time

from harness.builds import HERE, build, configure_board, emu_tools
from harness.checks import Check, Log, conclude, seen
from harness.emulators import (
    OTHER_NETWORK,
    next_line,
    start_frames,
    start_p4,
    stop_all,
)
from harness.measures import card_file
from harness.processes import Process, free_port, say

# The faults that the card asks for (`src/fault.rs`), a session each.
FAULTS = ("panic", "content", "freeze")
REPORT = "logs/crash.txt"
# The task watchdog's period (`sdkconfig.defaults`), and what its message may take.
PERIOD_S, SLACK_S = 45, 5
STARTED = r"FemtoChess \S+ on the CoreP4X"
CONFIRMED = r"updates: firmware \S+ (?:confirmed|ran a while)[^\n]*"
FRAMES = 400


def make_card(out: pathlib.Path, fault: str) -> None:
    command = [sys.executable, str(HERE / "make-card.py"), str(out / "card.img")]
    subprocess.run([*command, "--bare", "--fault", fault], check=True, stdout=subprocess.DEVNULL)


def follow(p4: Process, lines: queue.Queue, deadline: float) -> None:
    """The console, until a start has run for a while: the last of the session."""
    while time.monotonic() < deadline and p4.proc.poll() is None:
        name, text = next_line(lines)
        if text is None:
            if name is not None:
                return
            continue
        if re.search(rf"{STARTED}|crash: |install: last reset|task_wdt|{CONFIRMED}", text):
            say(text)
        if re.search(CONFIRMED, text):
            return


def session(
    args: argparse.Namespace, out: pathlib.Path, image: pathlib.Path, elf: pathlib.Path, fault: str
) -> None:
    """A board switched on with a card that asks for `fault`, left alone until a start holds."""
    say(f"a card that asks for: {fault}")
    make_card(out, fault)
    ports = {name: free_port() for name in ("frames", "control")}
    lines = queue.Queue()
    procs: list[Process] = []
    options = ["--firmware", str(image), "--elf", str(elf), "--no-panic-intercept"]
    options += ["--net", f"user,net={OTHER_NETWORK}", "--sd", "card.img,cs=50"]
    options += ["--cosim-tcp", f"127.0.0.1:{ports['frames']}"]
    options += ["--control-tcp", f"127.0.0.1:{ports['control']}"]
    try:
        p4 = start_p4(args, out, lines, options, f"-{fault}")
        procs.append(p4)
        time.sleep(1)
        procs.append(start_frames(out, emu_tools(args), ports["frames"], FRAMES, f"-{fault}"))
        follow(p4, lines, time.monotonic() + args.seconds)
    finally:
        stop_all(procs)
    shutil.copy(out / "card.img", out / f"card-{fault}.img")


def starts(log: Log) -> list[Log]:
    """The console of each start."""
    at = [m.start() for m in re.finditer(STARTED, log.text)] + [len(log.text)]
    return [Log(log.text[a:b]) for a, b in zip(at, at[1:])]


def told(name: str, log: Log, report: bytes | None, wanted: str) -> list[Check]:
    """The next start tells the crash on the console, and the card keeps it."""
    text = (report or b"").decode(errors="replace")
    line = next((line for line in text.splitlines() if re.search(wanted, line)), None)
    return [
        log.says(f"{name}: said at the next start", rf"crash: {wanted}[^\n]*"),
        log.says(f"{name}: written to the card", r"crash: written to [^\n]*"),
        seen(f"{name}: {REPORT}", line),
        log.never(f"{name}: no rescue", r"flasher: [^\n]*"),
    ]


def panic_checks(log: Log, report: bytes | None) -> list[Check]:
    count = len(starts(log))
    return [
        *told("a panic", log, report, r"message: on purpose: a panic asked for"),
        log.says("a panic: its line", r"crash: place: src/fault\.rs:[^\n]*"),
        Check("a panic: the next start holds", count == 2, f"{count} starts"),
        log.says("a panic: that start confirmed", CONFIRMED),
    ]


def content_checks(log: Log, report: bytes | None) -> list[Check]:
    each = starts(log)
    left_out = [bool(start.found(r"the card's content left out")) for start in each]
    shown = ", ".join("without the content" if out else "with it" for out in left_out)
    return [
        *told(
            "a card that crashes", log, report, r"message: on purpose: this card's content crashes"
        ),
        Check("a card that crashes: the starts", left_out == [False, False, True], shown),
        log.says("a card that crashes: the last start confirmed", CONFIRMED),
    ]


def freeze_checks(log: Log, report: bytes | None) -> list[Check]:
    stopped = log.time(r"fault: the interface's thread stops here")
    barked = log.time(r"task_wdt: Task watchdog got triggered")
    waited = None if stopped is None or barked is None else (barked - stopped) / 1000
    return [
        *told("a frozen interface", log, report, r"kind: a watchdog's reset"),
        Check(
            f"a frozen interface: a reset within {PERIOD_S} s",
            waited is not None and 0 < waited <= PERIOD_S + SLACK_S,
            f"{waited} s after its last tick",
        ),
        log.says("a frozen interface: the next start confirmed", CONFIRMED),
    ]


CHECKS = {"panic": panic_checks, "content": content_checks, "freeze": freeze_checks}


def crash_main(args: argparse.Namespace, out: pathlib.Path) -> bool:
    """Builds, plays a session for each fault, without the radio, and judges them."""
    args.no_radio = True
    image, elf = build(args, out)
    configure_board(out)
    checks = []
    for fault in FAULTS:
        session(args, out, image, elf, fault)
        log = Log((out / f"p4-{fault}.log").read_text(errors="replace"))
        checks += CHECKS[fault](log, card_file(out, REPORT, f"card-files-{fault}"))
    return conclude(out, checks, [])
