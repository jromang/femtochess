"""The runs with an e-board: the tutor's, the game's and the short one."""

import argparse
import pathlib
import queue
import re
import subprocess
import sys
import time

from harness.builds import HERE, ROOT, build, configure_board, emu_tools
from harness.checks import conclude
from harness.emulators import (
    OTHER_NETWORK,
    UPDATES_NETWORK,
    next_line,
    start_c6,
    start_frames,
    start_p4,
    stop_all,
)
from harness.firmware_checks import CRASH
from harness.game import Game, ShortGame
from harness.game_checks import AIR_ID, USB_ID, Played, checks
from harness.processes import Process, free_port, say
from harness.tutor import TutorGame
from harness.user import Player

# The most frames kept, of a run of the tutor and of another.
TUTOR_FRAMES, GAME_FRAMES = 4000, 400
# How long (real seconds) a finished run goes on, for its last frames and its game's file.
SETTLE = 15


class Radio:
    """What a run with the radio waits for besides the game: Wi-Fi's checks, then the phone, which
    looks for the board once told: a phone on the Pegasus emulation takes the board over, and
    under esp-emu one that scans or is connected keeps the module's Wi-Fi from working."""

    def __init__(self, phone: Process | None) -> None:
        self.phone = phone
        self.network_done = self.phone_done = phone is None
        self.phone_told = False
        # What the phone read of the board, for the checks.
        self.dump: str | None = None

    def line(self, name: str, text: str) -> None:
        if name == "p4" and ("emu: mDNS" in text or "emu: no network address" in text):
            self.network_done = True
        if name == "ble" and "pegasus-central: board dump" in text:
            self.dump = "board dump received"
        if name == "ble" and ("done" in text or "FAILED" in text):
            self.phone_done = True
            say(text)

    def tick(self, user: Player) -> None:
        if self.phone and user.done and self.network_done and not self.phone_told:
            self.phone_told = True
            self.phone.send("go\n")
            user.note("the phone told to look for the board")

    def done(self) -> bool:
        return self.network_done and self.phone_done


def make_card(args: argparse.Namespace, out: pathlib.Path) -> None:
    card = [sys.executable, str(HERE / "make-card.py"), str(out / "card.img")]
    card += ["--vintage68k", str(args.vintage68k)] if args.vintage68k else []
    card += ["--genius", str(args.genius)] if args.genius else []
    card += ["--tutor"] if args.scenario == "tutor" else []
    # The PIE boot checks evaluate positions with both networks before the first move.
    card += ["--bare"] if args.scenario == "short" and not args.pie_check else []
    card += ["--no-int8"] if args.no_int8 else []
    subprocess.run(card, check=True, stdout=subprocess.DEVNULL)


def start_phone(
    args: argparse.Namespace, out: pathlib.Path, port: int, lines: queue.Queue
) -> Process:
    """The Bluetooth controller of the C6 and a phone on it (`pegasus_central.py`)."""
    script = ["uv", "run", "-q", "--locked", "--script", str(HERE / "pegasus_central.py")]
    options = [str(port), "--go", "--wait", str(args.seconds // 3)]
    phone = Process("ble", [*script, *options], out, stdin=True, lines=lines)
    time.sleep(3)
    return phone


def player(args: argparse.Namespace, p4: Process, eboard: Process, ctrl: int) -> Player:
    radio = not args.no_radio
    if args.scenario == "tutor":
        return TutorGame(p4, eboard, ctrl, radio)
    if args.scenario == "short":
        return ShortGame(p4, eboard, ctrl, radio)
    return Game(p4, eboard, ctrl, radio, args.na3)


def follow(lines: queue.Queue, user: Player, radio: Radio, deadline: float) -> None:
    """The run, until everything is done, the board's emulator ends, or the time is over."""
    settled = None
    while time.monotonic() < deadline:
        try:
            name, text = next_line(lines)
        except KeyboardInterrupt:
            say("interrupted")
            return
        if name == "p4" and text is None:
            return
        if name is not None and text is not None:
            radio.line(name, text)
            if name == "p4":
                user.line(text)
                if re.search(CRASH, text) and not user.gave_up:
                    user.give_up(f"the firmware crashed: {text.strip()[:150]}")
        user.tick()
        radio.tick(user)
        if user.done and (user.gave_up or radio.done()):
            settled = settled or time.monotonic() + SETTLE
            if time.monotonic() > settled:
                return


def play(args: argparse.Namespace, out: pathlib.Path) -> bool:
    """Builds, plays the scenario and judges it: whether it passes."""
    image, elf = build(args, out)
    tools = emu_tools(args)
    make_card(args, out)
    configure_board(out)
    ports = {name: free_port() for name in ("frames", "control", "eboard", "ble")}
    lines = queue.Queue()
    procs: list[Process] = []
    phone = None
    try:
        if not args.no_radio:
            phone = start_phone(args, out, ports["ble"], lines)
            procs.append(phone)
            procs.append(start_c6(args, out, UPDATES_NETWORK, ble_port=ports["ble"]))
        options = [
            "--firmware",
            str(image),
            "--elf",
            str(elf),
            "--net",
            f"user,net={OTHER_NETWORK}",
        ]
        options += ["--sd", "card.img,cs=50", "--i2s-wav", "sound.wav"]
        options += ["--cosim-tcp", f"127.0.0.1:{ports['frames']}"]
        options += ["--control-tcp", f"127.0.0.1:{ports['control']}"]
        vid, pid = USB_ID.split(":")
        device = f"cdc-acm:tcp:127.0.0.1:{ports['eboard']},port=0,vid=0x{vid},pid=0x{pid}"
        if not (args.replug or args.chessnut):
            options += ["--usb-device", device]
        p4 = start_p4(args, out, lines, options)
        procs.append(p4)
        port = None
        if args.replug:
            bridge = [
                sys.executable,
                "-I",
                str(HERE / "usb_serial.py"),
                str(tools),
                str(ports["frames"]),
                str(ports["eboard"]),
                USB_ID,
            ]
            port = Process("serial", bridge, out, stdin=True)
            procs.append(port)
        # The virtual serial port drops writes until a client connects. The e-board
        # retries while the emulator starts, so connect before waiting for the screen.
        eboard_command = [str(ROOT / "target/debug/femtochess-eboard")]
        eboard_command.append(f"127.0.0.1:{ports['eboard']}")
        if args.chessnut:
            eboard_command = [
                sys.executable,
                "-I",
                str(HERE / "chessnut.py"),
                str(tools),
                str(ports["frames"]),
                AIR_ID,
            ]
        eboard = Process("eboard", eboard_command, out, stdin=True)
        procs.append(eboard)
        user = player(args, p4, eboard, ports["control"])
        if port is not None and isinstance(user, Game):
            user.port = port
        time.sleep(1)
        most = TUTOR_FRAMES if args.scenario == "tutor" else GAME_FRAMES
        procs.append(start_frames(out, tools, ports["frames"], most))
        radio = Radio(phone)
        follow(lines, user, radio, time.monotonic() + args.seconds)
    finally:
        stop_all(procs)
    return conclude(out, checks(out, Played.of(args), user, radio.dump), user.events)
