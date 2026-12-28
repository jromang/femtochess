"""The network's scenario: Ethernet alone, or with Wi-Fi beside it."""

import argparse
import pathlib
import queue
import re
import time

from harness.builds import build, configure_board
from harness.checks import Check, Log, conclude
from harness.emulators import (
    OTHER_NETWORK,
    UPDATES_NETWORK,
    next_line,
    start_c6,
    start_p4,
    stop_all,
)
from harness.firmware_checks import CRASH, LOCAL_PAGES, crash
from harness.processes import PASSWORD, SSID, Process, improv_join, say

# What the board says on the wired network, then on both. Distinct subnets catch station joins
# completed by wired DHCP.
WIRED = (
    "ethernet: address 10.0.3.2",
    "emu: Ethernet's address 10.0.3.2",
    "emu: FemtoChess Web, its page: HTTP/1.1 200",
    "emu: FemtoChess Web, a pairing: HTTP/1.1 200",
    f"{LOCAL_PAGES} 10.0.3.2",
    "emu: HTTPS GET https://example.com/: 200",
    "clock: set from the network",
    "emu: mDNS:",
    "the first screen drawn",
)
WIRELESS = (
    "wifi: address 10.0.2.2",
    f"{LOCAL_PAGES} 10.0.2.2",
    "emu: Ethernet failover passed",
)
# What cannot come right any more.
STOPS = (
    CRASH,
    r"emu: no network address",
    r"emu: failover failed",
    r"FemtoChess Web FAILED",
    r"wifi: address 10\.0\.3\.2",
)


def expected(radio: bool) -> tuple[str, ...]:
    return WIRED + WIRELESS if radio else WIRED


def network_checks(log: Log, radio: bool) -> list[Check]:
    """Each line expected is in the log, and none that says the network went wrong."""
    checks = [crash(log)]
    for line in expected(radio):
        found = next((text for text in log.text.splitlines() if line in text), None)
        checks.append(Check(line, found is not None, (found or "")[: Log.WIDTH]))
    if radio:
        checks.append(log.never("no failover failed", r"emu: failover failed[^\n]*"))
        # A wired lease must never complete a station join.
        checks.append(log.never("no wired lease on the station", r"wifi: address 10\.0\.3\.2\b"))
    return checks


def follow(p4: Process, lines: queue.Queue, radio: bool, deadline: float) -> None:
    """The console, until every line expected came, or one that ends the run."""
    pending = set(expected(radio))
    while pending and time.monotonic() < deadline:
        name, text = next_line(lines)
        if text is None:
            if name is not None:
                return
            continue
        if radio and "the application started" in text:
            p4.send(improv_join(SSID, PASSWORD))
        came = {line for line in pending if line in text}
        if came or "emu: route source" in text:
            say(text)
        pending -= came
        if any(re.search(stop, text) for stop in STOPS):
            say(text)
            return


def ethernet(args: argparse.Namespace, out: pathlib.Path) -> bool:
    """Boots without a card, and judges the network: whether it passes."""
    image, elf = build(args, out)
    configure_board(out)
    lines = queue.Queue()
    procs: list[Process] = []
    radio = not args.no_radio
    try:
        if radio:
            procs.append(start_c6(args, out, UPDATES_NETWORK))
        options = ["--firmware", str(image), "--elf", str(elf)]
        options += ["--net", f"user,net={OTHER_NETWORK}"]
        p4 = start_p4(args, out, lines, options)
        procs.append(p4)
        follow(p4, lines, radio, time.monotonic() + args.seconds)
    finally:
        stop_all(procs)
    log = Log((out / "p4.log").read_text(errors="replace"))
    return conclude(out, network_checks(log, radio), [])
