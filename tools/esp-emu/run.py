#!/usr/bin/env python3
"""FemtoChess's CoreP4X firmware in Espressif's emulator, esp-emu, headless, from boot to a game
(#190): the bring-up checklist of `docs/book/board/bring-up.md` as far as the emulator allows.

  tools/esp-emu/run.py [--esp-emu PATH] [--out DIR] [--seconds N] [--no-radio] [--pie-check]
                       [--test-sound] [--no-build] [--emu-log LEVEL] [--wifi-auth MODE]
                       [--scenario tutor|game|ethernet|update|release] [--release DIR] [--no-int8]
                       [--genius GEN32.ZIP | --vintage SET.ZIP] [--na3]
                       [--assets-zstd]

What it runs, each process's output in OUT (default: target/esp-emu/run):
- the ESP32-P4: the firmware built with its `emu` feature (`src/emu.rs`), merged as the installer
  flashes it, with 32 MB of PSRAM (`p4.log`); the SD card image on SPI, CS on GPIO 50
  (`make-card.py`, `card.img`); the board's I2C chips as virtual parts (`parts/`, `board.json`):
  the expander, the power management chip, the clock (set to the PC's time), the codec, the ADC,
  the IMU and the touch panel, which the script taps; the screen's frames from the MIPI-DSI panel
  (`frames.py`, `frames/`); the sound from I2S 0 (`sound.wav`, and `sound-heard.wav`, its
  non-silent parts); the e-board on UART1 (`femtochess-eboard`, `eboard.log`);
- the ESP32-C6, unless `--no-radio`: ESP-Hosted's slave firmware (`network_adapter`, esp_hosted
  2.13.1, as the firmware's host side, built by `build-c6.sh`) on the P4's SDIO slot 1, its reset
  on GPIO 42 (`c6.log`); the emulator's access point and user-mode network (10.0.2.0/24); Google
  Bumble's virtual Bluetooth controller with a phone on the Pegasus emulation
  (`pegasus_central.py`, `ble.log`).

The script plays the user: it joins Wi-Fi from Improv Serial on the USB console (as the installer
does), then plays one of two scenarios on the screen and the e-board, the engine's moves played on
the board as they are announced:
- `tutor` (the default; #155, #90): Maia in int8 and Gaia in memory together, the tutor at
  "Mistakes and players", 10 s a move (`make-card.py --tutor`). Wi-Fi's checks first (with the
  radio); then the tutor's mock-up's Ruy Lopez, on the board from the start, set up from the
  screen (Home's "or set up the pieces", "Set up a position", Start; the log counts its moves
  from 1); once the judge (Gaia beside Maia) sees the position to depth 10, Bb5??, Maia's answer
  left off the board, the tutor's screen, Take back and the board set back; O-O, its players'
  share; a hint (Gaia beside Maia, Maia never read again), played; then New game, Strong, Start: a
  game against Gaia with the tutor's own Maia beside it for the shares, 1. e3, 2. Ke2 and 3. Ke1
  (out of the opening tree), each once the judge sees the position to depth 10, and 3. Ke1, whose
  share is Maia's, once the tutor's Maia is built too (or after five minutes); the result declared
  with the two kings in the centre. The summary picks the frames of the tutor's screens and sums
  the heap's lowest marks up. Some 8 minutes with the builds. With the radio, run it with
  `--pie-check`: without the check's hold at the boot, the emulated station's DHCP never answered
  (`docs/book/board/emulator.md`, "What esp-emu lacks for us").
- `game`: Play then Start, a game against Maia in int8 (a takeback by hand, the result declared
  with the two kings in the centre).
- `update` (#58): the board's own updates, end to end. Three firmwares are built (`emu` and
  `pie-check`): v1 (0.1.0), v2 (0.1.1) and v3 (0.1.2, failing at every start), their versions
  given at build time (`FEMTOCHESS_EMU_VERSION`, `FEMTOCHESS_EMU_PANIC`), never in the package;
  each image saved with our bootloader, as a release must be. A server on
  this PC (port 8649, which the emulated network reaches at 10.0.2.1, its gateway) serves
  releases made by `release-tool release` and signed with the test key, each with its
  firmware and a changed card file; the card is small, with that file and its record. Four
  sessions, each a power-on (both emulators started again on the flash the last one saved,
  `--save-state`: under esp-emu the C6 module's network works in the first start of its emulator
  only, `update_session`):
  1. v1 finds release 0.1.1 by itself, its image saved without our bootloader; Settings ›
     Updates opened by taps (the list swiped to its end), Download, Restart to install: the
     install mode refuses it before writing, and v1 says so;
  2. the right 0.1.1 published; Check now, Download, Restart to install: the install mode, the
     flasher; v2 says it was updated and confirms;
  3. release 0.1.2 published; Check now, Download, Restart to install: v3 fails three times, the
     rescue puts v2 back, which says so and confirms;
  4. 0.1.2 installed once more, and the power cut (`reset` on the control channel) while the
     flasher writes, after its 16th block; the session ends once the bootloader has found no
     bootable application three times; then the flash, as the cut left it, started in a new
     emulator with its console on UART0, for the bootloader's lines (`boot-after-cut.log`).
  The flash below the factory partition is read at each point of no return and at the next
  start's first line (`read-region`), and the factory partition after each install. Without the
  e-board, the phone, or Bumble.
- `release` (#58, `--release DIR`): a real release, as `tools/release.sh` leaves it in DIR (its
  manifest signed by the release key, the plain build's image), installed before it is published.
  v1 (0.1.0, `emu` and `pie-check`) is the board; the server on this PC serves DIR, and the `emu`
  build serves the releases' dataset from it (`src/emu.rs`, `Mirror`): the release's firmware URL
  on Hugging Face comes from DIR. The card has two of the release's items, Gaia's network and the
  French voice, with older files: the board downloads the release's from Hugging Face itself, over
  HTTPS (its CDN, and its cache's relative redirect). One session: v1 finds the release by itself,
  Download, Restart to install; the install mode checks the manifest (the release key), the
  flasher writes the image; the release's firmware, the plain build, starts, says it was updated,
  and confirms after 30 s. The `emu` build trusts the test key too: a folder signed by it runs (a
  dry run), and the summary then says it is not signed by the release key.
Once the game is over and Wi-Fi's checks are done, the phone looks for the board; at the end the
script reads the games saved on the card, and sums up the heap's lowest marks. With `--pie-check`,
the firmware is built with the `pie-check` feature too (Maia's int8 kernels and Gaia's P4-B kernels
checked at the boot, Maia's passes, Gaia's evaluations and searches after the bring-up);
with `--test-sound`, with the test sound (an A at the boot), whose pitch is measured; with
`--no-int8`, the card holds Maia's f32 file only, which the firmware quantizes while it reads it.

Needs: esp-emu 1.6.0 (`--esp-emu`, `$ESP_EMU`, or on the PATH; `install-esp-emu.sh` installs it),
Espressif's esp-emulator repository at v1.6.0 for its co-simulation tools (`--emu-tools`, cloned
into the cache otherwise), the firmware's toolchain (`boards/corep4x/README.md`), Rust's
wasm32-unknown-unknown target, mtools and mkfs.vfat, and uv (for Bumble). Every cargo build is
niced, two jobs at most. Emulated time is not the board's: no timing here is the board's.
"""

import argparse
import array
import hashlib
import json
import os
import pathlib
import queue
import re
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time
import wave
from collections.abc import Callable
from typing import Any

sys.path.append(str(pathlib.Path(__file__).resolve().parents[1]))
from femtotools import ROOT, checkout

HERE = ROOT / "tools/esp-emu"
BOARD = ROOT / "boards/corep4x"
RELEASE = BOARD / "target/riscv32imafc-esp-espidf/release"
EMU_VERSION = "v1.6.0"
EMU_COMMIT = "4e3f2e00b798f093b1a1fab2edeacc90db3e7384"
CACHE = pathlib.Path.home() / ".cache/femtochess/esp-emu"

# The emulator's access point, which Improv makes the firmware join. No 0x0A in the Improv packet.
SSID, PASSWORD = "FemtoEmu", "emulated-chess"
# The touch panel's coordinates of the screens' buttons (the window's pixel plus one,
# `parts/cst3530`): Home's Play card, then New game's Start.
PLAY = (241, 125)
START = (241, 433)
# The game: the player's moves, then a takeback of the second, then another.
FIRST, SECOND, AFTER_TAKEBACK = "e2e4", "d2d4", "g1f3"
DRAW_BY_KINGS = "8/8/8/3kK3/8/8/8/8"

# The tutor's run: the screens' buttons (as PLAY and START, from the PC's drawing of the screens,
# `cargo run -p femtochess-sim -- --snapshots DIR` and `--tutor-demo DIR`).
HOME_SET_UP = (241, 171)  # Home: the Play card's lower part, "or set up the pieces"
SET_UP_POSITION = (241, 341)  # Set up the pieces: "Set up a position"
SETUP_START = (366, 426)  # Set up a position: Start
BAR_HINT = (54, 438)  # a game's bar: Hint, its first button
BAR_NEW_GAME = (291, 438)  # and New game, its third
STRONG = (266, 122)  # New game: Strong
TUTOR_TAKE_BACK = (119, 422)  # the tutor's screen: Take back (its "Undo")
# The tutor's mock-up's Ruy Lopez (`sim/src/tutor_demo.rs`), White to play its fifth move.
RUY = "r1bqkb1r/1ppp1ppp/p1n2n2/4p3/B3P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 2 5"
BLUNDER, CASTLE = "a4b5", "e1g1"  # 5. Bb5?? (the bishop given to a6xb5), then 5. O-O
# Against Gaia: 1. e3, then the king out and back, legal whatever Gaia answers, out of the opening
# tree from the second move (after 1. e4 e5 2. Ke2 Nf6, 3. Ke1 is in it, its share the tree's).
GAIA_MOVES = ["e2e3", "e1e2", "e2e1"]
# How long (real seconds) the script waits for the judge's lines at depth 10 before a move, and
# for a step to happen before it gives up on it.
JUDGE_WAIT, STEP_WAIT = 300, 900


def say(text: str) -> None:
    print(f"[run] {text}", flush=True)


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def nice_cargo(args: list[str], cwd: pathlib.Path, env: dict[str, str] | None = None) -> None:
    subprocess.run(["nice", "-n", "19", "cargo", *args, "-j", "2"], cwd=cwd, check=True, env=env)


def configure_board(out: pathlib.Path) -> None:
    """Wire the CoreP4X virtual parts and disable emulator self-updates."""
    (out / "board.json").write_text(
        '{ "parts": {\n'
        f'    "chips": {{ "module": "corep4x_chips.wasm", "pins": {{ "SCL": 9, "SDA": 11, "EPOCH": {int(time.time())} }} }},\n'
        '    "touch": { "module": "cst3530.wasm", "pins": { "SCL": 9, "SDA": 11, "INT": 1 } }\n'
        "} }\n"
    )
    (out / "settings.json").write_text('{"autoupdate": false}\n')


def build(args: argparse.Namespace, out: pathlib.Path) -> tuple[pathlib.Path, pathlib.Path]:
    """The firmware (emu, and pie-check if asked), its merged image, the parts, the e-board, the
    C6's firmware."""
    features = ",".join(
        ["emu"]
        + (["emu-ethernet"] if args.scenario == "ethernet" and not args.no_radio else [])
        + (["assets-zstd"] if args.assets_zstd else [])
        + (["pie-check"] if args.pie_check else [])
        + (["test-sound"] if args.test_sound else [])
    )
    if not args.no_build:
        say(f"building the firmware with {features}")
        nice_cargo(["build", "--release", "--features", features], BOARD)
        say("building the parts")
        nice_cargo(["build", "--release", "--target", "wasm32-unknown-unknown"], HERE / "parts")
        if args.scenario != "ethernet":
            say("building the e-board")
            nice_cargo(["build", "-p", "femtochess-sim", "--bin", "femtochess-eboard"], ROOT)
        if not args.no_radio:
            subprocess.run(["nice", "-n", "19", str(HERE / "build-c6.sh")], check=True)
    image, elf = out / "p4.bin", out / "p4.elf"
    shutil.copy(RELEASE / "femtochess", elf)
    subprocess.run(
        [
            "espflash",
            "save-image",
            "--chip",
            "esp32p4",
            "--flash-size",
            "16mb",
            "--merge",
            "--bootloader",
            str(RELEASE / "bootloader.bin"),
            "--partition-table",
            str(BOARD / "partitions.csv"),
            "--partition-table-offset",
            "0x9000",
            str(elf),
            str(image),
        ],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    for wasm in (HERE / "parts/target/wasm32-unknown-unknown/release").glob("*.wasm"):
        shutil.copy(wasm, out / wasm.name)
    return image, elf


def emu_tools(args: argparse.Namespace) -> pathlib.Path:
    """Espressif's tools/ folder (cosim_tcp), cloned at the release into the cache."""
    if args.emu_tools:
        return pathlib.Path(args.emu_tools)
    repo = CACHE / f"esp-emulator-{EMU_VERSION}"
    checkout("https://github.com/espressif/esp-emulator", EMU_COMMIT, repo)
    return repo / "tools"


def improv_join(ssid: str, password: str) -> bytes:
    """Improv Serial's request to join a network, as the installer's page sends it."""
    args = bytes([len(ssid)]) + ssid.encode() + bytes([len(password)]) + password.encode()
    data = bytes([0x01, len(args)]) + args
    body = b"IMPROV" + bytes([1, 0x03, len(data)]) + data
    packet = body + bytes([sum(body) & 0xFF])
    assert b"\n" not in packet, "the emulator's console forwards lines: no newline in the packet"
    return b"\n" + packet + b"\n"


class Process:
    """A process whose output goes to a log, line by line, and to `lines` if given."""

    def __init__(
        self,
        name: str,
        cmd: list[str],
        out: pathlib.Path,
        cwd: pathlib.Path | None = None,
        stdin: bool = False,
        lines: queue.Queue | None = None,
        env: dict[str, str] | None = None,
    ) -> None:
        self.name = name
        self.log = open(out / f"{name}.log", "wb")
        self.proc = subprocess.Popen(
            cmd,
            cwd=cwd,
            env=env,
            stdin=subprocess.PIPE if stdin else subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
        self.lines = lines
        threading.Thread(target=self.pump, daemon=True).start()

    def pump(self) -> None:
        for raw in self.proc.stdout or ():
            self.log.write(raw)
            self.log.flush()
            if self.lines is not None:
                self.lines.put((self.name, raw.decode(errors="replace").rstrip()))
        if self.lines is not None:
            self.lines.put((self.name, None))

    def send(self, data: str | bytes) -> None:
        assert self.proc.stdin is not None, "only a process started with `stdin` is sent anything"
        try:
            self.proc.stdin.write(data if isinstance(data, bytes) else data.encode())
            self.proc.stdin.flush()
        except (BrokenPipeError, OSError):
            pass

    def stop(self, wait: float = 15, interrupt: bool = True) -> None:
        """Interrupts the process (or waits for it to end by itself), killing it after `wait`."""
        if self.proc.poll() is None:
            try:
                if interrupt:
                    os.killpg(self.proc.pid, signal.SIGINT)
                self.proc.wait(wait)
            except (subprocess.TimeoutExpired, ProcessLookupError):
                os.killpg(self.proc.pid, signal.SIGKILL)
                self.proc.wait()


def control(port: int, command: str) -> str:
    """One command on the emulator's control channel, its answer."""
    with socket.create_connection(("127.0.0.1", port), timeout=5) as s:
        s.sendall(command.encode() + b"\n")
        s.shutdown(socket.SHUT_WR)
        return s.makefile().readline().strip()


class Game:
    """The user: Wi-Fi from Improv, a tap on Play, the game on the e-board; driven by the
    firmware's log lines."""

    def __init__(
        self, p4: Process, eboard: Process, ctrl: int, radio: bool, na3: bool = False
    ) -> None:
        self.p4, self.eboard, self.ctrl, self.radio = p4, eboard, ctrl, radio
        self.first = "b1a3" if na3 else FIRST
        self.engine_moves = 0
        # The emulated time (ms) once Start has been tapped and its game is on the screen.
        self.play_from = None
        self.moved = False
        self.polled = 0.0
        self.took_back = False
        self.done = False
        self.events = []

    def note(self, what: str) -> None:
        self.events.append(what)
        say(what)

    def board(self, command: str) -> None:
        self.eboard.send(command + "\n")

    def tap(self, x: int, y: int, after_ms: int = 0) -> None:
        when = f" after {after_ms}" if after_ms else ""
        answer = control(self.ctrl, f"part touch input tap:{x},{y}{when}")
        self.note(f"tapped the touch panel at {x},{y}{when}: {answer}")

    def line(self, text: str) -> None:
        if "emu: the e-board on UART1" in text:
            self.board("start")
        elif "femtochess: the application started" in text:
            if self.radio:
                self.p4.send(improv_join(SSID, PASSWORD))
                self.note(f"Improv: asked the board to join {SSID!r}")
        elif "femtochess: the first screen drawn" in text:
            # Play, then Start on New game 2 s later (emulated time); the first move 1.5 s after.
            self.tap(*PLAY)
            self.tap(*START, after_ms=2000)
            self.play_from = emulated_ms(self.ctrl) + 3500
        elif m := re.search(r"game: the engine plays (\S+) \((\w+)\)", text):
            self.engine_moves += 1
            if self.engine_moves == 2 and not self.took_back:
                # The player takes their second move back instead of playing the engine's.
                self.took_back = True
                self.board("back")
            else:
                self.board(f"move {m.group(2)}")
        elif "on the board, by the engine" in text:
            if self.engine_moves == 1:
                self.board(f"move {SECOND}")
            elif self.engine_moves >= 3:
                self.board(f"setup {DRAW_BY_KINGS}")
        elif "move(s) taken back" in text:
            self.board(f"move {AFTER_TAKEBACK}")
        elif "game: over" in text:
            self.done = True

    def tick(self) -> None:
        """The first move, once the game started from the screen is shown."""
        if self.play_from is None or self.moved or time.monotonic() - self.polled < 1:
            return
        self.polled = time.monotonic()
        if emulated_ms(self.ctrl) >= self.play_from:
            self.moved = True
            self.board(f"move {self.first}")


class TutorGame:
    """The tutor's run (the module's notes): a step at a time, driven by the firmware's log lines
    (the `game:` lines, and the tutor's: its judge's lines, its verdicts and shares, the hint),
    the taps and the board's moves scheduled in emulated time."""

    def __init__(self, p4: Process, eboard: Process, ctrl: int, radio: bool) -> None:
        self.p4, self.eboard, self.ctrl, self.radio = p4, eboard, ctrl, radio
        self.step = "boot"
        self.since = time.monotonic()
        self.pending = []  # (emulated ms, what, action), in order
        self.polled = 0.0
        # When the judge last saw a position to depth 10, and when the board's position the
        # player moves from came (a position set up from the screen counts its moves from 1).
        self.judged_at = 0.0
        self.position_at = 0.0
        self.waiting = None  # the player's next move against Gaia, until the judge sees
        self.gaia_moves = list(GAIA_MOVES)
        self.maia_built = False  # the tutor's Maia beside Gaia, for the last move's share
        self.done = False
        self.events = []

    def note(self, what: str) -> None:
        self.events.append(what)
        say(what)

    def to(self, step: str) -> None:
        self.step = step
        self.since = time.monotonic()
        say(f"step: {step}")

    def board(self, command: str) -> None:
        self.eboard.send(command + "\n")
        say(f"e-board: {command}")

    def tap(self, xy: tuple[int, int], what: str) -> None:
        answer = control(self.ctrl, f"part touch input tap:{xy[0]},{xy[1]}")
        self.note(f"tapped {what} at {xy[0]},{xy[1]}: {answer}")

    def later(self, ms: int, what: str, action: Callable[[], object]) -> None:
        """`action` once `ms` more of emulated time have passed."""
        self.pending.append((emulated_ms(self.ctrl) + ms, what, action))

    def line(self, text: str) -> None:
        if "emu: the e-board on UART1" in text:
            # The Ruy Lopez on the board from the start (the pieces at their start would start a
            # game at once): Home offers to set it up.
            self.board(f"setup {RUY}")
        elif "femtochess: the application started" in text:
            if self.radio:
                self.join()
        elif "femtochess: the first screen drawn" in text and self.step == "boot":
            if self.radio:
                # Wi-Fi's checks first, then the engines' work.
                self.to("network")
            else:
                self.set_up()
        elif ("emu: mDNS" in text or "emu: no network address" in text) and self.step == "network":
            self.set_up()
        if m := re.search(r"tutor: the judge's lines before (\d+\.+), depth (\d+)", text):
            if int(m.group(2)) >= 10 and self.judged_at < self.position_at:
                self.judged_at = time.monotonic()
                self.note(f"the judge sees the position before {m.group(1)} to depth {m.group(2)}")
        if "game: a new game" in text and self.step == "ruy":
            self.position_at = time.monotonic()
            self.to("ruy-judge")
        elif m := re.search(r"game: the engine plays (\S+) \((\w+)\)", text):
            self.engine_plays(m.group(1), m.group(2))
        elif "on the board, by the engine" in text:
            self.engine_on_board()
        elif "stops the game on the tutor's screen" in text and self.step == "blunder":
            self.note(f"the tutor's screen: {text.split('tutor: ', 1)[-1]}")
            self.later(1500, "Take back", lambda: self.tap(TUTOR_TAKE_BACK, "Take back"))
            self.to("take-back")
        elif re.search(r"game: \d+ move\(s\) taken back", text) and self.step == "take-back":
            # The board set back by hand, then 5. O-O.
            self.board("back")
            self.later(4000, "5. O-O", lambda: self.board(f"move {CASTLE}"))
            self.to("castled")
        elif (m := re.search(r"game: the hint, (\S+) \((\w+)\)", text)) and self.step == "hinting":
            self.note(f"the hint: {m.group(1)}")
            uci = m.group(2)
            self.later(3000, "the hint played", lambda: self.board(f"move {uci}"))
            self.to("after-hint")
        elif re.search(r"engine: Gaia[ ,]", text) and self.step == "to-gaia":
            self.note("Gaia the opponent")
            self.to("gaia-start")
        elif "tutor: its Maia built" in text:
            self.maia_built = True
        elif "game: a new game" in text and self.step == "gaia-start":
            self.to("gaia")
            self.waiting = self.gaia_moves.pop(0)
        elif "game: over" in text:
            self.done = True

    def join(self) -> None:
        self.p4.send(improv_join(SSID, PASSWORD))
        self.note(f"Improv: asked the board to join {SSID!r}")

    def set_up(self) -> None:
        """Home's "or set up the pieces", "Set up a position", Start: a game from the Ruy Lopez
        already on the board."""
        self.later(3000, "Home's set-up", lambda: self.tap(HOME_SET_UP, "Home's set-up"))
        self.later(
            5500, "Set up a position", lambda: self.tap(SET_UP_POSITION, "Set up a position")
        )
        self.later(8000, "Start", lambda: self.tap(SETUP_START, "the set-up's Start"))
        self.to("ruy")

    def engine_plays(self, san: str, uci: str) -> None:
        if self.step == "blunder":
            self.note(f"Maia answers {san}: left off the board, for the tutor's Take back")
        elif self.step in ("castled", "after-hint", "gaia"):
            self.board(f"move {uci}")

    def engine_on_board(self) -> None:
        if self.step == "castled":
            self.later(3000, "Hint", lambda: self.tap(BAR_HINT, "Hint"))
            self.to("hinting")
        elif self.step == "after-hint":
            # The pieces at the start (a new game against Maia, from the board), then New game,
            # Strong and Start on the screen: a game against Gaia.
            self.board("start")
            self.position_at = time.monotonic()
            self.later(5000, "New game", lambda: self.tap(BAR_NEW_GAME, "New game"))
            self.later(7500, "Strong", lambda: self.tap(STRONG, "Strong"))
            self.later(10000, "Start", lambda: self.tap(START, "Start"))
            self.to("to-gaia")
        elif self.step == "gaia":
            if self.gaia_moves:
                self.waiting = self.gaia_moves.pop(0)
                self.since = self.position_at = time.monotonic()
            else:
                self.board(f"setup {DRAW_BY_KINGS}")
                self.to("kings")

    def tick(self) -> None:
        if time.monotonic() - self.polled < 1:
            return
        self.polled = time.monotonic()
        if self.pending:
            now = emulated_ms(self.ctrl)
            for due in [p for p in self.pending if p[0] <= now]:
                self.pending.remove(due)
                due[2]()
        waited = time.monotonic() - self.since
        seen = self.judged_at >= self.position_at
        if self.step == "ruy-judge" and (seen or waited > JUDGE_WAIT):
            if not seen:
                self.note(f"no judge's lines at depth 10 after {JUDGE_WAIT} s: Bb5 all the same")
            self.board(f"move {BLUNDER}")
            self.to("blunder")
        elif self.step == "gaia" and self.waiting:
            # The position may have been judged already, before the game (its lines kept). The
            # last move's share is the tutor's Maia's: it waits for it too (built while Gaia
            # thinks, some 11 to 38 s of emulated time).
            ready = seen and (self.maia_built or self.gaia_moves)
            if ready or waited > JUDGE_WAIT:
                if not ready:
                    self.note(
                        f"no new judge's lines at depth 10, or no tutor's Maia, after "
                        f"{JUDGE_WAIT} s: {self.waiting} all the same"
                    )
                self.board(f"move {self.waiting}")
                self.waiting = None
                self.since = time.monotonic()
        elif self.step not in ("boot", "network", "done") and not self.done and waited > STEP_WAIT:
            self.note(f"step {self.step}: nothing after {STEP_WAIT} s; the run gives up")
            self.to("done")
            self.done = True


def emulated_ms(port: int) -> int:
    """The emulated time, from the control channel."""
    answer = control(port, "part clock")
    return int(answer.split()[1]) if answer.startswith("ok ") else 0


def heard(sound: pathlib.Path, out: pathlib.Path) -> float:
    """The recorded I2S's non-silent stretches (20 ms blocks), as 16-bit mono: their seconds."""
    if not sound.exists() or sound.stat().st_size < 100:
        return 0.0
    kept = array.array("h")
    with wave.open(str(sound)) as w:
        rate, channels, width = w.getframerate(), w.getnchannels(), w.getsampwidth()
        if width not in (2, 4):
            return 0.0
        while frames := w.readframes(rate // 50):
            samples = array.array("i" if width == 4 else "h", frames)[0::channels]
            if width == 4:
                samples = array.array("h", (s >> 16 for s in samples))
            if max(map(abs, samples), default=0) > 64:
                kept.extend(samples)
    with wave.open(str(out), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(kept.tobytes())
    return len(kept) / rate


def pitch(path: pathlib.Path) -> str | None:
    """The pitch of the first 0.5 s heard, from its rising zero crossings."""
    if not path.exists():
        return None
    with wave.open(str(path)) as w:
        rate = w.getframerate()
        samples = array.array("h", w.readframes(rate // 2))
    if len(samples) < rate // 4:
        return None
    rises = [i for i in range(1, len(samples)) if samples[i - 1] < 0 <= samples[i]]
    if len(rises) < 2:
        return None
    hz = (len(rises) - 1) * rate / (rises[-1] - rises[0])
    return f"{hz:.1f} Hz over {len(samples) / rate:.2f} s"


STEP = re.compile(r"bring-up (\d+)/19 ([^:]+): (.*)")


def logged_at(log: str, index: int) -> int | None:
    """The emulated time (ms since the boot) of the firmware's log line holding `index`."""
    start = log.rfind("\n", 0, index) + 1
    m = re.match(r"[IWE] \((\d+)\)", log[start:])
    return int(m.group(1)) if m else None


HEAP = re.compile(
    r"\((\d+)\) femtochess::tasks: ([^:\n]+): (internal RAM|PSRAM) (\d+) KB free "
    r"\(lowest (\d+) KB, largest block (\d+) KB\)"
)


def heap_marks(log: str) -> list[tuple[str, str | None]]:
    """The heap's reports: for the internal RAM and the PSRAM, the lowest free since the boot,
    the smallest largest block, and the last report."""
    marks = []
    for kind in ("PSRAM", "internal RAM"):
        reports = [
            (int(t), when, int(free), int(lowest), int(largest))
            for t, when, k, free, lowest, largest in HEAP.findall(log)
            if k == kind
        ]
        if not reports:
            marks.append((f"heap: {kind}", None))
            continue
        lowest = min(reports, key=lambda r: r[3])
        block = min(reports, key=lambda r: r[4])
        last = reports[-1]
        marks.append(
            (
                f"heap: {kind}",
                f'lowest free since the boot {lowest[3]} KB (by "{lowest[1]}", '
                f'{lowest[0] / 1000:.0f} s); smallest largest block {block[4]} KB ("{block[1]}", '
                f'{block[0] / 1000:.0f} s); last report "{last[1]}" at {last[0] / 1000:.0f} s: '
                f"{last[2]} KB free, largest block {last[4]} KB",
            )
        )
    return marks


def frame_after(out: pathlib.Path, ms: int | None, name: str) -> str | None:
    """The first frame drawn after the log line at `ms` of emulated time (the screen is drawn in
    the same tick), copied as `tutor-frames/NAME.png`."""
    if ms is None:
        return None
    for frame in sorted((out / "frames").glob("frame-*ms.png")):
        m = re.search(r"-(\d+)ms\.png$", frame.name)
        if m and int(m.group(1)) > ms:
            (out / "tutor-frames").mkdir(exist_ok=True)
            shutil.copy(frame, out / "tutor-frames" / f"{name}.png")
            return f"tutor-frames/{name}.png ({frame.name})"
    return None


def summary(
    out: pathlib.Path,
    game: Game | TutorGame,
    radio: bool,
    ble: str | None,
    test_sound: bool,
    scenario: str,
    int8: bool,
    genius: pathlib.Path | None,
    vintage68k: pathlib.Path | None,
    zstd: bool = False,
) -> None:
    name = vintage68k.stem if vintage68k else None
    log = (out / "p4.log").read_text(errors="replace")
    lines = []
    steps = {}
    for m in STEP.finditer(log):
        n, what, rest = int(m.group(1)), m.group(2), m.group(3)
        status = (
            "FAILED"
            if rest.startswith("FAILED")
            else "skipped"
            if rest.startswith("skipped")
            else "passes"
        )
        steps[n] = (what, status, rest[:150])
    for n in range(1, 20):
        what, status, rest = steps.get(n, ("?", "not reached", ""))
        lines.append(f"{n:2}. {what}: {status} — {rest}")

    def found(pattern: str, after: int = 0) -> str | None:
        m = re.compile(pattern).search(log, after)
        return m.group(0)[:200] if m else None

    def at(pattern: str, after: int = 0) -> tuple[int | None, int | None]:
        m = re.compile(pattern).search(log, after)
        return (m.start(), logged_at(log, m.start())) if m else (None, None)

    codec = "Zstd" if zstd else "DEFLATE"
    checks = [
        ("resources restored and CRC verified", found(rf"{codec} assets: [^\n]*")),
        ("application started", found(r"the application started in [^\n]*")),
        ("PIE kernels installed", found(r"Maia's int8 kernels on the PIE installed[^\n]*")),
        (
            (f"Vintage {name}", found(rf"vintage programs: [^\n]*{name}"))
            if name
            else ("Genius 68030", found(r"vintage programs: [^\n]*gen32"))
            if genius
            else ("Maia in int8", found(r"Maia's network in int8[^\n]*"))
        ),
        ("the e-board on UART1", found(r"board: connected, [^\n]*")),
        # A tap's interrupt may come after the tick that read the panel first: the line that
        # it works, if it ever does.
        (
            "touch",
            found(r"its interrupt works[^\n]*")
            or found(r"a finger found without the interrupt[^\n]*"),
        ),
        ("PIE check", found(r"PIE check: (all equal|DIFFERENT)[^\n]*")),
        ("Gaia's PIE kernels installed", found(r"Gaia's P4-B kernels on the PIE installed[^\n]*")),
        ("PIE check: Gaia's kernels", found(r"PIE check: Gaia's kernels: all equal[^\n]*")),
        (
            "PIE check: Gaia's evaluations",
            found(r"PIE check: Gaia's evaluations: all \d+ equal[^\n]*"),
        ),
        (
            "PIE check: Gaia's searches",
            found(r"PIE check: Gaia's searches: [^\n]*")
            if not found(r"PIE check: Gaia to depth \d+ on [^\n]*DIFFERENT")
            else None,
        ),
        ("PIE check: Gaia passed", found(r"PIE check: passed: Gaia[^\n]*")),
    ]
    # Reference games from the interpreter. The last move replaces 2.d4
    # after takeback, with the machine's current transposition table.
    m68k_replies = {
        "feagv5": ["d7d5", "e7e6", "e7e6"],
        "feagv7": ["e7e6", "d7d5", "g8f6"],
        "feagv10": ["e7e6", "d7d5", "g8f6"],
        "feagv11": ["e7e6", "g8f6", "g8f6"],
        "lyon32t8": ["b8c6", "e7e5", "e7e5"],
        "berlinpl": ["g7g6", "f8g7", "f8g7"],
        "berl32t8p": ["b8c6", "e7e6", "e7e5"],
        "lond32t8": ["g7g6", "g8f6", "f8g7"],
        "fdes2325": ["e7e6", "f8b4", "f8a3"],
    }
    h8s_replies = {key: ["d7d5", "e7e6", "g8f6"] for key in ("sdiamond", "ssapphire")}
    osa_replies = {
        "osa_sparc": ["e7e5", "f8a3", "e5e4"],
        "osa_maestroa": ["e7e5", "f8a3", "f8a3"],
        "osa_maestro": ["e7e5", "e5d4", "f8a3"],
        "osa_analyst": ["e7e5", "e5d4", "f8a3"],
    }
    hmcs_replies = {
        "cpchess2": ["d7d5", "c8f5", "c8f5"],
        "pchess": ["e7e5", "b8c6", "e5e4"],
        "mk12": ["d7d5", "g8f6", "g8f6"],
        "electrio": ["d7d5", "g8f6", "b8c6"],
        "pmicrodx": ["d7d5", "e7e6", "b8c6"],
        "sjunior": ["d7d5", "c7c6", "e7e6"],
        "sroyal": ["d7d5", "b8c6", "b8c6"],
        "granada": ["e7e5", "e5d4", "e5e4"],
        "supra": ["e7e5", "e5d4", "e5e4"],
    }
    avr_replies = {
        "atm18mcc": ["b8c6", "e7e5", "d7d5"],
        "cc2schach": ["b8c6", "e7e5", "d7d5"],
    }
    h8_replies = {
        "osa_bforce": ["d7d5", "e7e6", "e7e6"],
        "diamond2": ["d7d5", "e7e6", "e7e6"],
        "sapphire2": ["e7e5", "f8b4", "f8a3"],
        "cougar": ["e7e6", "g8f6", "d7d5"],
        "gk2100": ["e7e6", "d7d5", "d7d5"],
        "mm6": ["e7e6", "d7d5", "d7d5"],
    }
    expected = None
    if genius:
        expected = ["e7e5", "e5d4", "b8c6"]
    elif name and isinstance(game, Game) and game.first == "b1a3":
        expected = (
            m68k_replies.get(name)
            or h8_replies.get(name)
            or avr_replies.get(name)
            or hmcs_replies.get(name)
            or h8s_replies.get(name)
            or osa_replies.get(name)
        )
    elif name == "feagv10":
        expected = ["e7e6", "d7d5", "d7d5"]
    if expected:
        replies = re.findall(r"game: the engine plays \S+ \((\w+)\)", log)
        checks.append(
            (f"{name or 'Genius'} replies", " ".join(replies) if replies == expected else None)
        )
    linked = name in m68k_replies and name != "feagv5"
    if name == "osa_sparc":
        checks.append(("SPARClite linked code", found(r"SPARClite JIT: linked [^\n]*")))
    if name in avr_replies:
        checks.append(("AVR8 linked code", found(r"AVR8 JIT: linked [^\n]*")))
    if name in h8s_replies:
        checks.append(("H8S linked code", found(r"H8S JIT: linked [^\n]*")))
    if name in h8_replies:
        checks.append(("H8 linked code", found(r"H8 JIT: linked [^\n]*")))
    # The Designer runs linked RAM code without installing an SRAM loop.
    if genius or (linked and name != "fdes2325"):
        checks.append(("68k JIT", found(r"68k JIT: \d+ bytes at SRAM offset \d+")))
    if linked:
        checks.append(("68k linked code", found(r"68k JIT: linked [^\n]*")))
    if not int8 and not genius and not name:
        checks.append(("Maia quantized while read", found(r"Maia: no int8 file[^\n]*")))
    if scenario == "game":
        checks += [
            ("game: new game", found(r"game: a new game")),
            ("game: engine's move", found(r"game: the engine plays [^\n]*")),
            ("game: takeback", found(r"game: \d+ move\(s\) taken back")),
            ("game: over", found(r"game: over[^\n]*")),
        ]
    else:
        gaia_at, _ = at(r"engine: Gaia, in ")
        maia_part = log[:gaia_at] if gaia_at is not None else log
        reread = re.findall(
            r"put away for the analysing Gaia|engine: Maia[^\n]* comes back", maia_part
        )
        maia_built = len(re.findall(r"Maia's network in int8", maia_part))
        _, blunder_ms = at(r"tutor: \d+\. Bb5 \?[^\n]*stops the game")
        _, castle_ms = at(r"tutor: \d+\. O-O: ")
        _, hint_ms = at(r"game: the hint, ")
        maia_share_at, maia_share_ms = at(
            r"tutor: \d+\.+ [^:\n]+: [^\n]*\(from Maia\)", gaia_at or 0
        )
        checks += [
            ("game from the Ruy Lopez", found(r"game: a new game")),
            ("Gaia built beside Maia", found(r"analysis: Gaia built in [^\n]*beside Maia[^\n]*")),
            ("the judge's lines", found(r"tutor: the judge's lines before \d+\.[^\n]*")),
            ("Bb5: its players' share", found(r"tutor: \d+\. Bb5: [^\n]*")),
            ("Bb5: its verdict", found(r"tutor: \d+\. Bb5 \?[^\n]*")),
            ("the tutor's screen, its frame", frame_after(out, blunder_ms, "blunder")),
            ("Take back", found(r"game: \d+ move\(s\) taken back")),
            ("O-O: its players' share", found(r"tutor: \d+\. O-O: [^\n]*")),
            (
                "the share in the game's news, its frame",
                frame_after(out, castle_ms, "players-share"),
            ),
            ("the hint", found(r"game: the hint, [^\n]*")),
            ("the hint, its frame", frame_after(out, hint_ms, "hint")),
            (
                "Maia read once, never put away against Maia",
                f"Maia built {maia_built} time(s), never put away"
                if maia_built == 1 and not reread
                else None,
            ),
            ("Gaia the opponent", found(r"engine: Gaia, in [^\n]*")),
            (
                "the tutor's Maia beside Gaia",
                found(r"tutor: its Maia built in [^\n]*beside Gaia[^\n]*"),
            ),
            (
                "a share from Maia against Gaia",
                found(r"tutor: \d+\.+ [^:\n]+: [^\n]*\(from Maia\)", gaia_at or 0),
            ),
            ("the share from Maia, its frame", frame_after(out, maia_share_ms, "maia-share")),
            (
                "a verdict against Gaia",
                (
                    found(r"tutor: \d+\.+ \S+ \?+: [^\n]*", gaia_at)
                    or found(r"tutor: \d+\.+ [^\n]* at depth [^\n]*", gaia_at)
                )
                if gaia_at is not None
                else None,
            ),
            ("game: over", found(r"game: over[^\n]*")),
        ]
    checks += heap_marks(log)
    checks.append(("Ethernet DHCP", found(r"ethernet: address 10\.0\.3\.2\b")))
    if radio:
        checks += [
            ("Wi-Fi joined", found(r"wifi: joined[^\n]*|joined \"[^\n]*")),
            ("SNTP", found(r"clock: set from the network's time[^\n]*")),
            ("HTTPS", found(r"emu: HTTPS GET[^\n]*")),
            ("mDNS query", found(r"emu: mDNS[^\n]*")),
            ("BLE: Pegasus advertising", found(r"advertising as \"PCS-REVII-081500\"")),
            ("BLE: phone connected", found(r"phone app connected|a phone connected[^\n]*")),
            ("BLE: phone's board dump", ble),
        ]
    frames = sorted((out / "frames").glob("*.png")) if (out / "frames").exists() else []
    seconds = heard(out / "sound.wav", out / "sound-heard.wav")
    checks += [
        ("frames", f"{len(frames)} PNG" if frames else None),
        ("sound", f"{seconds:.1f} s heard" if seconds > 0 else None),
    ]
    if test_sound:
        checks.append(("test sound's pitch", pitch(out / "sound-heard.wav")))
    pgn = read_games(out)
    checks.append(("game saved on the card", pgn))
    lines.append("")
    for what, result in checks:
        lines.append(f"{'ok ' if result else 'NO '} {what}: {result or '-'}")
    lines.append("")
    lines.append("events: " + "; ".join(game.events))
    text = "\n".join(lines)
    (out / "summary.txt").write_text(text + "\n")
    print(text)


def read_games(out: pathlib.Path) -> str | None:
    """The PGN files the firmware wrote to the card."""
    env = dict(os.environ, MTOOLS_SKIP_CHECK="1")
    listing = subprocess.run(
        ["mdir", "-b", "-i", str(out / "card.img"), "::/games"],
        capture_output=True,
        text=True,
        env=env,
        check=False,
    )
    files = [f for f in listing.stdout.split() if f.lower().endswith(".pgn")]
    if not files:
        return None
    (out / "games").mkdir(exist_ok=True)
    saved = []
    for f in files:
        subprocess.run(
            ["mcopy", "-o", "-i", str(out / "card.img"), f, str(out / "games")],
            env=env,
            check=False,
        )
        text = (out / "games" / pathlib.PurePosixPath(f).name).read_text(errors="replace")
        moves = " ".join(line for line in text.splitlines() if line and not line.startswith("["))
        saved.append(f"{pathlib.PurePosixPath(f).name}: {moves[:160]}")
    return " | ".join(saved)


# ------------------------------------------------------------------------------------------------
# The update's scenario (#58): the board installs its new firmware, the rescue, a power cut.

# The firmware's three versions, given at build time (`FEMTOCHESS_EMU_VERSION`,
# `boards/corep4x/src/update.rs`), older than the package's, v3 failing at every start
# (`FEMTOCHESS_EMU_PANIC`, `src/emu.rs`).
V1, V2, V3 = "0.1.0", "0.1.1", "0.1.2"
VERSIONS = [("v1", V1, None), ("v2", V2, None), ("v3", V3, "the rescue's test")]
# The releases' server on this PC, which the emulated network reaches at 10.0.2.1, its gateway
# (`src/emu.rs`'s `UPDATES`), and the test key that signs its releases.
RELEASES_PORT = 8649
RELEASES = f"http://10.0.2.1:{RELEASES_PORT}"
TEST_KEY = ROOT / "crates/sdpack/keys/test.key"
# The card's file that each release changes, and its item.
CARD_FILE = "books/emu-card.txt"
CARD_ITEM = "emu-card"
# Where the three builds are kept between runs (`--no-build` takes them from there).
UPDATE_BUILDS = BOARD / "target/esp-emu/update"
# The flash: the bootloader at 0x2000, the partition table at 0x9000, the NVS (0xA000), otadata,
# phy_init, nvs_keys, then the factory partition at 0x20000 (`partitions.csv`).
FACTORY = 0x20000
BELOW_FACTORY = [
    ("bootloader", 0x0, 0x9000),
    ("partition table", 0x9000, 0x1000),
    ("nvs", 0xA000, 0x6000),
    ("otadata", 0x10000, 0x2000),
    ("phy_init", 0x12000, 0x1000),
    ("nvs_keys", 0x13000, 0x1000),
    ("free, up to factory", 0x14000, 0xC000),
]
# The screens' places (the touch panel's coordinates, the window's pixel plus one): Home's
# Settings tile; a settings list scrolled to its end, its last row (the updates'); the updates'
# page, its one action across the bar, or the first of two.
HOME_SETTINGS = (357, 404)
LAST_SETTINGS_ROW = (241, 441)
ONE_ACTION = (241, 437)
FIRST_OF_TWO = (121, 437)
# How long (real seconds) a phase may wait for its next step.
UPDATE_STEP_WAIT = 1200


def build_update(args: argparse.Namespace, out: pathlib.Path) -> pathlib.Path:
    """The three firmwares (`emu` and `pie-check`: the station's DHCP needs the check's hold at the
    boot, "What esp-emu lacks for us"), each one's ELF and application image (`espflash save-image`,
    as a release has it), v1's merged image; the parts, the C6's firmware."""
    UPDATE_BUILDS.mkdir(parents=True, exist_ok=True)
    for name, version, fail in VERSIONS:
        env = {
            k: v
            for k, v in os.environ.items()
            if k not in ("FEMTOCHESS_EMU_VERSION", "FEMTOCHESS_EMU_PANIC")
        }
        env["FEMTOCHESS_EMU_VERSION"] = version
        if fail:
            env["FEMTOCHESS_EMU_PANIC"] = fail
        if not args.no_build:
            say(f"building {name} ({version}{', failing at every start' if fail else ''})")
            nice_cargo(["build", "--release", "--features", "emu,pie-check"], BOARD, env=env)
            shutil.copy(RELEASE / "femtochess", UPDATE_BUILDS / f"{name}.elf")
            shutil.copy(RELEASE / "bootloader.bin", UPDATE_BUILDS / "bootloader.bin")
        # The application image as the factory partition holds it: saved with our bootloader,
        # whose header gives the chip revisions it runs on (v3.0 to v3.99). Saved without it,
        # espflash takes its own bootloader's (up to v1.99): the image a careless release would
        # publish, which this chip's bootloader would not start (v2's, for the install mode to
        # refuse).
        save = ["espflash", "save-image", "--chip", "esp32p4", "--flash-size", "16mb"]
        subprocess.run(
            [
                *save,
                "--bootloader",
                str(UPDATE_BUILDS / "bootloader.bin"),
                str(UPDATE_BUILDS / f"{name}.elf"),
                str(out / f"{name}.bin"),
            ],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        if name == "v2":
            subprocess.run(
                [*save, str(UPDATE_BUILDS / f"{name}.elf"), str(out / "v2-unbootable.bin")],
                check=True,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        shutil.copy(UPDATE_BUILDS / f"{name}.elf", out / f"{name}.elf")
    if not args.no_build:
        say("building the parts, the release tool")
        nice_cargo(["build", "--release", "--target", "wasm32-unknown-unknown"], HERE / "parts")
        nice_cargo(["build", "--locked", "-p", "femtochess-release-tool"], ROOT)
        if not args.no_radio:
            subprocess.run(["nice", "-n", "19", str(HERE / "build-c6.sh")], check=True)
    image = out / "p4.bin"
    subprocess.run(
        [
            "espflash",
            "save-image",
            "--chip",
            "esp32p4",
            "--flash-size",
            "16mb",
            "--merge",
            "--bootloader",
            str(UPDATE_BUILDS / "bootloader.bin"),
            "--partition-table",
            str(BOARD / "partitions.csv"),
            "--partition-table-offset",
            "0x9000",
            str(out / "v1.elf"),
            str(image),
        ],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    for wasm in (HERE / "parts/target/wasm32-unknown-unknown/release").glob("*.wasm"):
        shutil.copy(wasm, out / wasm.name)
    return image


def card_item(version: str, folder: pathlib.Path) -> dict[str, Any]:
    """The card's file of release `version` (its text says which), and the item that holds it."""
    path = folder / f"emu-card-{version}.txt"
    path.write_text(f"FemtoChess's card file, release {version} (esp-emu's update scenario)\n")
    data = path.read_bytes()
    return {
        "id": CARD_ITEM,
        "title": "esp-emu's card file",
        "detail": "changed by each release",
        "default": True,
        "files": [
            {
                "path": CARD_FILE,
                "url": f"{RELEASES}/{path.name}",
                "size": len(data),
                "sha256": hashlib.sha256(data).hexdigest(),
                "source": str(path),
            }
        ],
    }


def publish(out: pathlib.Path, version: str, image: pathlib.Path) -> str:
    """Release `version` in the releases' folder: its firmware (`image`), its card file, its
    manifest `latest.json` made by `release-tool release` and signed with the test key."""
    folder = out / "releases"
    folder.mkdir(exist_ok=True)
    item = card_item(version, folder)
    item["files"][0].pop("source")
    pack = out / f"pack-{version}.json"
    pack.write_text(
        json.dumps({"version": 1, "comment": "esp-emu's release", "items": [item]}, indent=2) + "\n"
    )
    firmware = folder / f"femtochess-{version}.bin"
    shutil.copy(image, firmware)
    tool = str(ROOT / "target/debug/release-tool")
    staged = out / "latest.json"
    subprocess.run(
        [
            tool,
            "release",
            "--pack",
            str(pack),
            "--firmware",
            str(firmware),
            "--board",
            "corep4x",
            "--version",
            version,
            "--firmware-url",
            f"{RELEASES}/{firmware.name}",
            "--out",
            str(staged),
        ],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    subprocess.run(
        [tool, "sign", "--key", str(TEST_KEY), str(staged)], check=True, stdout=subprocess.DEVNULL
    )
    # The signature first, then the manifest: the server never pairs a manifest with another's.
    os.replace(out / "latest.json.sig", folder / "latest.json.sig")
    os.replace(staged, folder / "latest.json")
    return hashlib.sha256(firmware.read_bytes()).hexdigest()


class UpdateRun:
    """The user and the releases' publisher, driven by the firmware's log lines, over four
    sessions (`update_main`), each a power cycle:
    1. v1 finds release 0.1.1 by itself, its image saved without our bootloader; Settings ›
       Updates, Download, Restart to install: refused before anything is written, v1 says so;
    2. the right 0.1.1 published; v1, Check now, Download, Restart to install: the install mode,
       the flasher, v2 says it was updated and confirms;
    3. release 0.1.2 published (v3, which fails at every start); v2, Check now, Download, Restart
       to install: v3 fails three times, the rescue puts v2 back, which says so and confirms;
    4. v2 installs 0.1.2 once more, and the power is cut while the flasher writes it."""

    # How long (real seconds) a step may wait for the next.
    step_wait = UPDATE_STEP_WAIT
    # Those of the session, from `begin` on.
    p4: Process
    ctrl: int

    def __init__(self, out: pathlib.Path) -> None:
        self.out = out
        self.session = 0
        self.session_over = False
        self.step = "boot"
        self.since = time.monotonic()
        self.pending = []
        self.polled = 0.0
        self.done = False
        self.events = []
        self.joined = False  # Improv's network, remembered from then on
        self.started = 0  # the application's starts in this session
        self.on_page = False  # Settings › Updates shown, since this start
        self.reads = []  # (what, file) of the flash's regions read
        self.installs = 0  # the flasher's points of no return
        self.rescued = False
        self.cut = False
        self.unbootable = 0

    def begin(self, session: int, p4: Process, ctrl: int) -> None:
        self.session, self.p4, self.ctrl = session, p4, ctrl
        self.session_over = False
        self.started = 0
        self.pending = []
        self.to(f"session {session}")

    def note(self, what: str) -> None:
        self.events.append(what)
        say(what)

    def to(self, step: str) -> None:
        self.step = step
        self.since = time.monotonic()
        say(f"step: {step}")

    def later(self, ms: int, what: str, action: Callable[[], object]) -> None:
        self.pending.append((emulated_ms(self.ctrl) + ms, what, action))

    def over(self, ms: int, why: str) -> None:
        """The session ends `ms` of emulated time from now."""
        self.note(f"session {self.session}: {why}")
        self.later(ms, "the session's end", lambda: setattr(self, "session_over", True))

    def tap(self, xy: tuple[int, int], what: str) -> None:
        answer = control(self.ctrl, f"part touch input tap:{xy[0]},{xy[1]}")
        self.note(f"tapped {what} at {xy[0]},{xy[1]}: {answer}")

    def swipe_up(self) -> None:
        """A finger from the bottom to the top of the screen, in 240 ms."""
        control(self.ctrl, "part touch input down:241,460")
        for i, y in enumerate((380, 300, 220, 140, 60), start=1):
            control(self.ctrl, f"part touch input move:241,{y} after {40 * i}")
        control(self.ctrl, "part touch input up after 240")

    def to_updates_page(self, then_ms: int, what: str, xy: tuple[int, int]) -> None:
        """Home's Settings tile, the list swiped to its end, its last row (Settings › Updates);
        then `what` tapped at `xy`, `then_ms` after."""

        def shown() -> None:
            self.tap(LAST_SETTINGS_ROW, "Settings › Updates")
            self.on_page = True

        self.later(1500, "Settings", lambda: self.tap(HOME_SETTINGS, "Home's Settings tile"))
        for i in range(4):
            self.later(3500 + 900 * i, "a swipe", self.swipe_up)
        self.later(8000, "Updates", shown)
        self.later(8000 + then_ms, what, lambda: self.tap(xy, what))

    def read_flash(self, what: str) -> None:
        """The flash below the factory partition, now (`read-region` on the control channel)."""
        path = self.out / f"flash-below-factory-{len(self.reads):02d}.bin"
        answer = control(self.ctrl, f"read-region 0x0 0x{FACTORY:x} {path}")
        self.reads.append((what, path))
        self.note(f"read the flash below the factory partition ({what}): {answer}")

    def read_factory(self, what: str, length: int) -> pathlib.Path:
        path = self.out / f"factory-{what}.bin"
        answer = control(self.ctrl, f"read-region 0x{FACTORY:x} 0x{length:x} {path}")
        self.note(f"read the factory partition ({what}, {length} bytes): {answer}")
        return path

    def line(self, text: str) -> None:
        if m := re.search(r"FemtoChess (\S+) on the CoreP4X", text):
            self.on_page = False
            self.note(f"started: FemtoChess {m.group(1)}")
            if self.reads and self.reads[-1][0].startswith("point of no return"):
                # The first start after an install: the flash below the factory partition again,
                # and the factory partition, as long as the image that starts.
                self.read_flash(f"first line of {m.group(1)}")
                name = {V1: "v1", V2: "v2", V3: "v3"}.get(m.group(1))
                if name:
                    size = (self.out / f"{name}.bin").stat().st_size
                    self.read_factory(f"install-{self.installs}", size)
        if "femtochess: the application started" in text:
            self.started += 1
            if not self.joined:
                self.joined = True
                self.p4.send(improv_join(SSID, PASSWORD))
                self.note(f"Improv: asked the board to join {SSID!r}")
        if "wifi: address" in text and self.session > 1 and self.started == 1 and not self.on_page:
            # The day's check made already: Settings › Updates, Check now.
            self.to_updates_page(2500, "Check now", ONE_ACTION)
            self.to(f"session {self.session}: check")
        if "flasher: the point of no return" in text:
            self.installs += 1
            self.read_flash(f"point of no return {self.installs}")
            self.to(f"install {self.installs}")
        if (
            (m := re.search(r"flasher: (\d+) of (\d+) blocks written", text))
            and self.session == 4
            and not self.cut
            and int(m.group(1)) >= 16
        ):
            self.cut = True
            answer = control(self.ctrl, "reset")
            self.note(
                f"the power cut ('reset' on the control channel) with {m.group(1)} of "
                f"{m.group(2)} blocks written: {answer}"
            )
            self.to("after the cut")
        if self.cut and "No bootable app partitions" in text:
            # The bootloader, at each start after the cut (the emulated clock starts again with
            # each of them: no wait in emulated time here).
            self.unbootable += 1
            if self.unbootable == 3:
                self.note(
                    "session 4: the bootloader found no bootable application, 3 starts in a row"
                )
                self.session_over = True
        if m := re.search(r"updates: (\S+) available", text):
            self.note(f"found: {text.split('updates: ', 1)[-1]}")
            if self.on_page:
                self.later(2000, "Download", lambda: self.tap(FIRST_OF_TWO, "Download"))
            else:
                self.to_updates_page(2500, "Download", FIRST_OF_TWO)
            self.to(f"download {m.group(1)}")
        if "updates: downloaded and in place (firmware: true)" in text:
            self.note("downloaded and in place")
            self.later(
                2000, "Restart to install", lambda: self.tap(ONE_ACTION, "Restart to install")
            )
        if m := re.search(r"updates: updated from (\S+) to (\S+)", text):
            self.note(f"the application: updated from {m.group(1)} to {m.group(2)}")
        if m := re.search(r"updates: firmware (\S+) confirmed", text):
            self.note(f"confirmed: {m.group(1)}")
            if m.group(1) == V2 and self.session == 2:
                self.over(3000, "v2 confirmed")
        if "updates: the new firmware was not installed" in text:
            self.note(f"the application: {text.split('updates: ', 1)[-1]}")
            if self.session == 1:
                self.over(3000, "the image refused, and said")
            if self.session == 3 and self.installs >= 3:
                self.rescued = True
        if "update: this start runs" in text:
            self.note(text.split("update: ", 1)[-1])
        if "this start confirmed" in text and self.session == 3 and self.rescued:
            self.over(3000, "v2 back, and confirmed")

    def tick(self) -> None:
        if time.monotonic() - self.polled < 1:
            return
        self.polled = time.monotonic()
        if self.pending:
            now = emulated_ms(self.ctrl)
            for due in [p for p in self.pending if p[0] <= now]:
                self.pending.remove(due)
                due[2]()
        if not self.done and time.monotonic() - self.since > self.step_wait:
            self.note(f"step {self.step}: nothing after {self.step_wait} s; the run gives up")
            self.done = True


def card_files(out: pathlib.Path) -> dict[str, tuple[int, str, bytes]]:
    """The card's files of the update (its file, its record, `update/`): their sizes and SHA-256."""
    env = dict(os.environ, MTOOLS_SKIP_CHECK="1")
    found = {}
    for path in (
        CARD_FILE,
        "femtochess/pack.json",
        "update/latest.json",
        "update/femtochess.bin",
        "update/previous.bin",
        "update/previous.json",
    ):
        target = out / "card-files" / path
        target.parent.mkdir(parents=True, exist_ok=True)
        copied = subprocess.run(
            ["mcopy", "-o", "-i", str(out / "card.img"), f"::/{path}", str(target)],
            capture_output=True,
            env=env,
            check=False,
        )
        if copied.returncode == 0:
            data = target.read_bytes()
            found[path] = (len(data), hashlib.sha256(data).hexdigest(), data)
    return found


def update_stack(log: str) -> str | None:
    """The update thread's stack at its fullest, from the firmware's reports (bytes never used)."""
    marks = [int(n) for n in re.findall(r"stack of update: (\d+) bytes never used", log)]
    if not marks:
        return None
    return f"at most {32 * 1024 - min(marks)} bytes used ({min(marks)} never used), over HTTP"


def sha_checks(log: str) -> list[tuple[str, str | None]]:
    """The SHA accelerator's known answers and times (`src/sha.rs`, #203: built with `emu` or
    `pie-check`), each download's hashing and the signatures' checks. esp-emu 1.6.0 runs the
    accelerator's SHA-512 too, though its documentation lists SHA-1, SHA-224 and SHA-256 only."""

    def found(pattern: str) -> str | None:
        m = re.search(pattern, log)
        return m.group(0)[:300] if m else None

    answers = found(r"sha: the accelerator's known answers: [^\n]*")
    hashed = re.findall(
        r"updates: (\S+): (\d+) bytes, their SHA-256 the release's \(hashed in ([^)]*)\)", log
    )
    checked = re.findall(
        r"(?:updates: a release|install: the manifest) signed by the \S+ key "
        r"\(checked in ([^)]*)\)",
        log,
    )
    images = re.findall(
        r"install: (\S+) read into PSRAM, (\d+) bytes, in (\S+) \(its SHA-256 in ([^)]*)\)", log
    )
    checks = [
        (
            "the SHA accelerator's known answers (src/sha.rs)",
            answers if answers and "WRONG" not in answers else None,
        ),
        (
            "the updates' SHA-512",
            found(
                r"sha: (?:the updates' SHA-256 and SHA-512 on the accelerator|"
                r"the accelerator's SHA-512 gives wrong answers under this emulator[^\n]*)"
            ),
        ),
        (
            "SHA-256 timed, 64 KiB reads",
            found(r"sha: SHA-256 of 4 MiB in PSRAM as the install mode[^\n]*"),
        ),
        (
            "SHA-256 timed, 16 KiB reads",
            found(r"sha: SHA-256 of 4 MiB in PSRAM as a download[^\n]*"),
        ),
        ("Ed25519 timed", found(r"sha: one Ed25519 check[^\n]*")),
        (
            "the downloads hashed",
            "; ".join(f"{path}: {size} bytes in {took}" for path, size, took in hashed) or None,
        ),
        ("the signatures checked", ", ".join(checked) or None),
        (
            "the install mode's images read and hashed",
            "; ".join(
                f"{path}: {size} bytes read in {read}, hashed in {took}"
                for path, size, read, took in images
            )
            or None,
        ),
    ]
    seeded = found(r"updates: no record on the card; its files hold [^\n]*")
    if seeded:
        checks.append(("a card without a record, its files hashed", seeded))
    return checks


def update_summary(out: pathlib.Path, run: UpdateRun, original: pathlib.Path) -> None:
    log = (out / "p4.log").read_text(errors="replace")
    lines = []

    def found(pattern: str, after: int = 0) -> str | None:
        m = re.compile(pattern).search(log, after)
        return m.group(0)[:220] if m else None

    def all_of(pattern: str) -> list[str]:
        return [m.group(0)[:220] for m in re.finditer(pattern, log)]

    starts = all_of(r"FemtoChess \S+ on the CoreP4X")
    checks = [
        ("starts, in order", " → ".join(s.split()[1] for s in starts) or None),
        (
            "v1 refuses 0.1.1 saved without our bootloader",
            found(r"install: not installed: the bootloader would not start[^\n]*"),
        ),
        ("v1 says so", found(r"updates: the new firmware was not installed: the bootloader[^\n]*")),
        ("v1 finds 0.1.1", found(r"updates: 0\.1\.1 available[^\n]*")),
        ("v1 downloads it", found(r"updates: downloaded and in place \(firmware: true\)")),
        (
            "v1 asks for the install",
            found(r"update: update/femtochess\.bin installs at the next start"),
        ),
    ]
    # Each start's install mode: the failed starts it counted; where it had something to do (an
    # install asked for, or the rescue), each of its steps, up to the flasher's end, or to why it
    # stopped before the point of no return, or to the power cut.
    modes = [m.start() for m in re.finditer(r"install: last reset", log)]
    counted = []
    for n, at in enumerate(modes, start=1):
        part = log[at : modes[n] if n < len(modes) else len(log)]

        def step(pattern: str) -> str | None:
            m = re.search(pattern, part)
            return m.group(0)[:220] if m else None

        what = step(r"install: last reset [^\n]*") or ""
        counted.append(
            re.sub(r"install: last reset (\S+), (\d+) failed start\(s\).*", r"\1 \2", what)
        )
        failed = re.search(r"(\d+) failed start\(s\)", what)
        rescue = "install asked: None" in what and failed and int(failed.group(1)) >= 3
        if "install asked: Some(" not in what and not rescue:
            continue
        version = re.findall(r"FemtoChess (\S+) on the CoreP4X", log[:at])
        name = f"start {n} ({version[-1] if version else '?'}), {'the rescue' if rescue else 'the install'}"
        steps = [
            ("why", r"install: last reset [^\n]*"),
            (
                "the running image kept",
                r"install: (?:update/previous\.bin is already the running image|the running image \(\S+, \d+ bytes\) copied)[^\n]*"
                if not rescue
                else None,
            ),
            ("the image read", r"install: \S+ read into PSRAM[^\n]*"),
            (
                "its manifest" if not rescue else "its record",
                r"install: the manifest signed by[^\n]*"
                if not rescue
                else r"install: \S+ is the image \S+ records[^\n]*",
            ),
            (
                "an application image for this chip",
                r"install: \S+: an ESP32-P4 application image[^\n]*",
            ),
            ("the screen", r"install: the screen shown[^\n]*"),
            ("the PSRAM before the image", r"femtochess::tasks: install: PSRAM [^\n]*"),
            ("the PSRAM with the image", r"install: image read: PSRAM [^\n]*"),
            ("ready", r"install: \S+ ready to write[^\n]*"),
            ("the point of no return", r"flasher: the point of no return[^\n]*"),
            ("the flasher's passes", r"flasher: pass \d+: [^\n]*"),
            ("the flasher's end", r"flasher: (?:installed|NOT installed)[^\n]*"),
        ]
        refused = step(r"install: not installed: [^\n]*")
        written = "flasher: the point of no return" in part
        for label, pattern in steps:
            if pattern is None:
                continue
            text = (
                "; ".join(m[:220] for m in re.findall(pattern, part))
                if label == "the flasher's passes"
                else step(pattern)
            )
            if text:
                checks.append((f"{name}: {label}", text))
            elif refused and not written:
                checks.append((f"{name}: refused before the point of no return", refused))
                break
            elif written and run.cut and label.startswith("the flasher's"):
                checks.append((f"{name}: the power cut", "during the write, as planned (below)"))
                break
            else:
                checks.append((f"{name}: {label}", None))
    checks.append(
        ("each start's last reset and failed starts in a row", " → ".join(counted) or None)
    )
    checks += [
        ("v2 says it was updated", found(r"updates: updated from 0\.1\.0 to 0\.1\.1")),
        ("v2 confirms", found(r"updates: firmware 0\.1\.1 confirmed")),
        ("v2 finds 0.1.2", found(r"updates: 0\.1\.2 available[^\n]*")),
        (
            "v3 fails at its starts",
            f"{len(all_of(r'this firmware fails at every start on purpose'))} start(s) failed"
            if "fails at every start on purpose" in log
            else None,
        ),
        ("the rescue", found(r"install: last reset Crash, 3 failed start\(s\)[^\n]*")),
        (
            "v2 again, it says so",
            found(r"updates: the new firmware was not installed: \S+ failed to start[^\n]*"),
        ),
        (
            "v2's start confirmed after the rescue",
            found(r"firmware 0\.1\.1 ran a while: this start confirmed"),
        ),
        ("the update thread's stack (32 KB, src/tasks.rs)", update_stack(log)),
    ]
    checks += sha_checks(log)
    # The flash below the factory partition: the same at each point of no return and at the next
    # start's first line; the bootloader and the table as v1's merged image has them.
    merged = (out / "p4.bin").read_bytes()
    for i, (what, path) in enumerate(run.reads):
        if not path.exists():
            continue
        data = path.read_bytes()
        same_boot = all(data[o : o + n] == merged[o : o + n] for name, o, n in BELOW_FACTORY[:2])
        line = f"{what}: bootloader and table {'as flashed' if same_boot else 'CHANGED'}"
        if what.startswith("first line") and i > 0 and run.reads[i - 1][1].exists():
            before = run.reads[i - 1][1].read_bytes()
            diffs = [name for name, o, n in BELOW_FACTORY if data[o : o + n] != before[o : o + n]]
            line += f"; against the point of no return: {'all the same' if not diffs else 'changed: ' + ', '.join(diffs)}"
        checks.append((f"flash below 0x{FACTORY:X}", line))
    # The factory partition after each install, against the image installed.
    for path in sorted(out.glob("factory-install-*.bin")) + [out / "factory-after-cut.bin"]:
        name = path.stem.removeprefix("factory-")
        if path.exists():
            data = path.read_bytes()
            matches = [v for v, _, _ in VERSIONS if (out / f"{v}.bin").read_bytes() == data]
            line = f"{len(data)} bytes: " + (
                f"{matches[0]}'s image exactly" if matches else "no image's"
            )
            if not matches and name == "after-cut":
                # How far the new image got: its first bytes, then the old one's or erased flash.
                new_image, old_image = (out / "v3.bin").read_bytes(), (out / "v2.bin").read_bytes()
                same = next(
                    (i for i, (a, b) in enumerate(zip(data, new_image)) if a != b), len(data)
                )
                block = same // 0x10000
                rest = data[(block + 1) * 0x10000 :]
                old_rest = old_image[(block + 1) * 0x10000 : (block + 1) * 0x10000 + len(rest)]
                line += (
                    f"; v3's for its first {same} bytes (block {block} of 64 KB being written), "
                    f"then {'v2' if rest == old_rest else 'other'} bytes"
                )
            checks.append((f"factory partition {name}", line))
    files = card_files(out)
    if CARD_FILE in files:
        checks.append(("the card's file", files[CARD_FILE][2].decode(errors="replace").strip()))
    if "update/previous.json" in files:
        checks.append(
            ("update/previous.json", files["update/previous.json"][2].decode().replace("\n", " "))
        )
    if run.cut:
        tail = log[log.rfind("flasher: interrupts off") :]
        checks.append(
            (
                "after the power cut, on the console",
                "no start of a firmware"
                if not re.search(r"FemtoChess \S+ on the CoreP4X", tail)
                else None,
            )
        )
    boot = out / "boot-after-cut.log"
    if boot.exists():
        text = boot.read_text(errors="replace")
        errors = [
            line.strip()
            for line in text.splitlines()
            if re.search(r"^E \(|invalid|[Ff]ailed|not bootable|No bootable|abort", line.strip())
        ]
        started = re.search(r"FemtoChess \S+ on the CoreP4X", text)
        # Expected: the bootloader's errors, no firmware started.
        checks.append(
            (
                "powered again after the cut, no firmware (the bootloader on UART0)",
                None if started else " | ".join(list(dict.fromkeys(errors))[:6]) or None,
            )
        )
    checks += heap_marks(log)
    lines.append("")
    for what, result in checks:
        lines.append(f"{'ok ' if result else 'NO '} {what}: {result or '-'}")
    lines.append("")
    lines.append("events: " + "; ".join(run.events))
    text = "\n".join(lines)
    (out / "summary.txt").write_text(text + "\n")
    print(text)


def update_session(
    args: argparse.Namespace,
    out: pathlib.Path,
    emu: list[str],
    env: dict[str, str] | None,
    tools: pathlib.Path,
    images: dict[str, tuple[pathlib.Path, pathlib.Path]],
    run: UpdateRun,
    session: int,
    deadline: float,
    radio: bool,
) -> None:
    """One power-on of the board: the C6 module's emulator, the P4's on the flash the last session
    left (`--save-state`), the frames; until `run` says the session is over. Under esp-emu the C6
    module's slave keeps running when the P4 restarts (the reset pulse on GPIO 42 does not reach
    it) and the link then fails; and a C6 reset on its control channel brings the link back but
    never DHCP: so each session needs the network in its first start only."""
    ports = {name: free_port() for name in ("frames", "control")}
    lines = queue.Queue()
    procs = []
    for stale in ("hosted.sock",):
        (out / stale).unlink(missing_ok=True)
    say(f"session {session}: the board powered on")
    try:
        if radio:
            c6 = BOARD / "target/esp-emu/c6"
            procs.append(
                Process(
                    f"c6-s{session}",
                    [
                        *emu,
                        "--chip",
                        "esp32c6",
                        "--firmware",
                        str(c6 / "merged_flash.bin"),
                        "--elf",
                        str(c6 / "network_adapter.elf"),
                        "--hosted",
                        "bridge:slave:hosted.sock",
                        "--net",
                        "user,net=10.0.3.0/24",
                        "--wifi-ssid",
                        SSID,
                        "--wifi-password",
                        PASSWORD,
                        "--wifi-auth",
                        args.wifi_auth,
                        "--timeout",
                        f"{args.seconds}s",
                        "--log-file",
                        f"c6-emu-s{session}.log",
                    ],
                    out,
                    cwd=out,
                    env=env,
                )
            )
            for _ in range(100):
                if (out / "hosted.sock").exists():
                    break
                time.sleep(0.1)
        radio_args = (
            ["--hosted", "bridge:host:hosted.sock", "--hosted-reset-gpio", "42"] if radio else []
        )
        elfs = [str(elf) for elf, _ in images.values()]
        p4 = Process(
            f"p4-s{session}",
            [
                *emu,
                "--chip",
                "esp32p4",
                "--psram-size",
                "32M",
                # The preferred Ethernet route must reach UPDATES at 10.0.2.1.
                "--net",
                "user,net=10.0.2.0/24",
                "--firmware",
                "flash.bin",
                "--save-state",
                "--elf",
                *elfs,
                "--no-panic-intercept",
                "--console",
                "usb-jtag",
                "--sd",
                "card.img,cs=50",
                "--cosim-board",
                "board.json",
                "--cosim-tcp",
                f"127.0.0.1:{ports['frames']}",
                "--control-tcp",
                f"127.0.0.1:{ports['control']}",
                *radio_args,
                "--timeout",
                f"{args.seconds}s",
                "--log-file",
                f"p4-emu-s{session}.log",
            ],
            out,
            cwd=out,
            stdin=True,
            lines=lines,
            env=env,
        )
        procs.append(p4)
        time.sleep(1)
        procs.append(
            Process(
                f"frames-s{session}",
                [
                    sys.executable,
                    "-I",
                    str(HERE / "frames.py"),
                    str(ports["frames"]),
                    str(out / f"frames-s{session}"),
                    "--emu-tools",
                    str(tools),
                    "--max",
                    "3000",
                ],
                out,
            )
        )
        run.begin(session, p4, ports["control"])
        while time.monotonic() < deadline and not run.done and not run.session_over:
            try:
                name, text = lines.get(timeout=1)
            except queue.Empty:
                name, text = None, None
            if text is None and name is not None:
                break
            if text is not None:
                run.line(text)
            run.tick()
        if run.cut:
            run.read_factory("after-cut", (out / "v3.bin").stat().st_size)
            # The whole flash as the cut left it, for the board powered again (below).
            answer = control(
                ports["control"], f"read-region 0x0 0x1000000 {out / 'flash-after-cut.bin'}"
            )
            run.note(f"read the whole flash after the cut: {answer}")
    finally:
        emulators = [p for p in procs if p.name.startswith(("p4", "c6"))]
        for proc in emulators + [p for p in reversed(procs) if p not in emulators]:
            proc.stop(wait=60 if proc.name.startswith("frames") else 30, interrupt=True)


def update_main(args: argparse.Namespace, out: pathlib.Path) -> None:
    # A run stopped (SIGTERM) stops its emulators and its server too (the `finally` below).
    signal.signal(signal.SIGTERM, lambda *_: sys.exit("stopped"))
    with socket.socket() as probe:
        # As http.server binds: a port left in TIME_WAIT is free.
        probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        try:
            probe.bind(("127.0.0.1", RELEASES_PORT))
        except OSError as e:
            sys.exit(f"port {RELEASES_PORT}, the releases' server's, is taken: {e}")
    radio = not args.no_radio
    image = build_update(args, out)
    tools = emu_tools(args)
    images = {name: (out / f"{name}.elf", out / f"{name}.bin") for name, _, _ in VERSIONS}
    # The card: release 0.1.0's file and record (as the web installer leaves it); release 0.1.1
    # published (v2).
    (out / "releases").mkdir(exist_ok=True)
    item = card_item(V1, out / "releases")
    (out / "card-pack.json").write_text(
        json.dumps(
            {"version": 1, "comment": "esp-emu's card, release 0.1.0", "items": [item]}, indent=2
        )
        + "\n"
    )
    subprocess.run(
        [
            sys.executable,
            str(HERE / "make-card.py"),
            str(out / "card.img"),
            "--update",
            str(out / "card-pack.json"),
        ],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    # Release 0.1.1 first with its image saved without our bootloader: refused before anything is
    # written (UpdateRun publishes the right one then).
    publish(out, V2, out / "v2-unbootable.bin")
    configure_board(out)
    emu = ["nice", "-n", "19", args.esp_emu, "--config", "settings.json", "--log-color", "never"]
    # The board's flash, kept from one session to the next (`--save-state`), as a board's is from
    # one power-on to the next.
    shutil.copy(image, out / "flash.bin")
    env = dict(os.environ, RUST_LOG=args.emu_log) if args.emu_log else None
    run = UpdateRun(out)
    releases = None
    deadline = time.monotonic() + args.seconds
    try:
        releases = Process(
            "releases",
            [
                sys.executable,
                "-I",
                "-m",
                "http.server",
                str(RELEASES_PORT),
                "--bind",
                "127.0.0.1",
                "--directory",
                str(out / "releases"),
            ],
            out,
        )
        for session in range(1, 5):
            if run.done or time.monotonic() >= deadline:
                break
            if session == 2:
                publish(out, V2, out / "v2.bin")
                run.note("release 0.1.1 published again, its image saved with our bootloader")
            if session == 3:
                publish(out, V3, out / "v3.bin")
                run.note("release 0.1.2 published (v3, which fails at every start)")
            update_session(args, out, emu, env, tools, images, run, session, deadline, radio)
    finally:
        if releases is not None:
            releases.stop(interrupt=True)
    if run.cut and (out / "flash-after-cut.bin").exists():
        # The board powered again after the cut: the same flash in a new emulator, its console on
        # UART0 for the ROM's and the bootloader's lines, 20 s.
        say("the board powered again after the cut: its ROM and bootloader on UART0, 20 s")
        with open(out / "boot-after-cut.log", "wb") as log:
            subprocess.run(
                [
                    "nice",
                    "-n",
                    "19",
                    args.esp_emu,
                    "--config",
                    "settings.json",
                    "--log-color",
                    "never",
                    "--chip",
                    "esp32p4",
                    "--psram-size",
                    "32M",
                    "--firmware",
                    "flash-after-cut.bin",
                    "--console",
                    "uart0",
                    "--timeout",
                    "20s",
                    "--log-file",
                    "boot-after-cut-emu.log",
                ],
                cwd=out,
                stdin=subprocess.DEVNULL,
                stdout=log,
                stderr=subprocess.STDOUT,
                check=False,
            )
    # The sessions' consoles, one after the other, for the summary.
    with open(out / "p4.log", "wb") as whole:
        for session in range(1, 5):
            part = out / f"p4-s{session}.log"
            if part.exists():
                whole.write(f"=== session {session}: the board powered on ===\n".encode())
                whole.write(part.read_bytes())
    update_summary(out, run, image)


# ------------------------------------------------------------------------------------------------
# A real release's scenario (#58): the release `tools/release.sh` made, signed by the release key,
# installed by a 0.1.0 board before it is published.

RELEASE_FROM = "0.1.0"
RELEASE_BUILDS = BOARD / "target/esp-emu/release"
# The card's files the release brings again, from Hugging Face over HTTPS: Gaia's network through
# Hugging Face's CDN (a 302 to a signed URL), the French voice's index through its own cache (a 307
# to a path), the voice's pack through the CDN (a file the card's record lacks).
RELEASE_ITEMS = {
    "gaia": ["engines/gaia/gaianet-p4b-n3200.bin"],
    "voice-fr": ["voices/fr-christina.json"],
}
GAIA_SHA256 = "5c13640f769767f837f4dd9f7fb8f968a0b62693a6021d6abbc5f5dfbc1996a7"


def build_release_board(args: argparse.Namespace, out: pathlib.Path) -> pathlib.Path:
    """v1 (`emu` and `pie-check`, 0.1.0), its merged image; the parts, the release tool, the C6's
    firmware."""
    RELEASE_BUILDS.mkdir(parents=True, exist_ok=True)
    env = {k: v for k, v in os.environ.items() if k != "FEMTOCHESS_EMU_PANIC"}
    env["FEMTOCHESS_EMU_VERSION"] = RELEASE_FROM
    if not args.no_build:
        say(f"building v1 ({RELEASE_FROM}, emu and pie-check)")
        nice_cargo(["build", "--release", "--features", "emu,pie-check"], BOARD, env=env)
        shutil.copy(RELEASE / "femtochess", RELEASE_BUILDS / "v1.elf")
        shutil.copy(RELEASE / "bootloader.bin", RELEASE_BUILDS / "bootloader.bin")
        say("building the parts, the release tool")
        nice_cargo(["build", "--release", "--target", "wasm32-unknown-unknown"], HERE / "parts")
        nice_cargo(["build", "--locked", "-p", "femtochess-release-tool"], ROOT)
        if not args.no_radio:
            subprocess.run(["nice", "-n", "19", str(HERE / "build-c6.sh")], check=True)
    shutil.copy(RELEASE_BUILDS / "v1.elf", out / "v1.elf")
    image = out / "p4.bin"
    subprocess.run(
        [
            "espflash",
            "save-image",
            "--chip",
            "esp32p4",
            "--flash-size",
            "16mb",
            "--merge",
            "--bootloader",
            str(RELEASE_BUILDS / "bootloader.bin"),
            "--partition-table",
            str(BOARD / "partitions.csv"),
            "--partition-table-offset",
            "0x9000",
            str(out / "v1.elf"),
            str(image),
        ],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    for wasm in (HERE / "parts/target/wasm32-unknown-unknown/release").glob("*.wasm"):
        shutil.copy(wasm, out / wasm.name)
    return image


def release_card(out: pathlib.Path, manifest: dict[str, Any]) -> None:
    """The card: RELEASE_ITEMS' files as an older release had them (other bytes, so other SHA-256),
    in a record of release 0.1.0 (`make-card.py --update`)."""
    folder = out / "card-files-before"
    folder.mkdir(exist_ok=True)
    items = []
    for item in manifest["items"]:
        if item["id"] not in RELEASE_ITEMS:
            continue
        files = []
        for f in item["files"]:
            if f["path"] not in RELEASE_ITEMS[item["id"]]:
                continue
            source = folder / pathlib.Path(f["path"]).name
            source.write_text(
                f"{f['path']}, as release {RELEASE_FROM} had it (esp-emu's release scenario)\n"
            )
            data = source.read_bytes()
            files.append(
                dict(f, size=len(data), sha256=hashlib.sha256(data).hexdigest(), source=str(source))
            )
        items.append(dict(item, files=files))
    pack = out / "card-pack.json"
    pack.write_text(
        json.dumps(
            {"version": 1, "comment": f"esp-emu's card, release {RELEASE_FROM}", "items": items},
            indent=2,
        )
        + "\n"
    )
    subprocess.run(
        [sys.executable, str(HERE / "make-card.py"), str(out / "card.img"), "--update", str(pack)],
        check=True,
        stdout=subprocess.DEVNULL,
    )


class ReleaseRun(UpdateRun):
    """The user, driven by the firmware's log lines, in one session: v1 finds the release by
    itself; Settings › Updates, Download, Restart to install; the release's firmware starts,
    says it was updated and confirms."""

    # The release's files from Hugging Face over HTTPS, in emulated time, besides the firmware.
    step_wait = 2 * UPDATE_STEP_WAIT

    def __init__(self, out: pathlib.Path, version: str, image: pathlib.Path) -> None:
        super().__init__(out)
        self.version, self.image = version, image

    def line(self, text: str) -> None:
        if m := re.search(r"FemtoChess (\S+) on the CoreP4X", text):
            self.note(f"started: FemtoChess {m.group(1)}")
            if self.reads and self.reads[-1][0].startswith("point of no return"):
                self.read_flash(f"first line of {m.group(1)}")
                self.read_factory("install", self.image.stat().st_size)
        if "femtochess: the application started" in text:
            self.started += 1
            if not self.joined:
                self.joined = True
                self.p4.send(improv_join(SSID, PASSWORD))
                self.note(f"Improv: asked the board to join {SSID!r}")
        if m := re.search(r"updates: (\S+) available", text):
            self.note(f"found: {text.split('updates: ', 1)[-1]}")
            self.to_updates_page(2500, "Download", FIRST_OF_TWO)
            self.to(f"download {m.group(1)}")
        if "updates: downloaded and in place (firmware: true)" in text:
            self.note("downloaded and in place")
            self.later(
                2000, "Restart to install", lambda: self.tap(ONE_ACTION, "Restart to install")
            )
        if "flasher: the point of no return" in text:
            self.installs += 1
            self.read_flash(f"point of no return {self.installs}")
            self.to("install")
        if m := re.search(r"updates: updated from (\S+) to (\S+)", text):
            self.note(f"the application: updated from {m.group(1)} to {m.group(2)}")
        if m := re.search(r"updates: firmware (\S+) confirmed", text):
            self.note(f"confirmed: {m.group(1)}")
            if m.group(1) == self.version:
                self.over(3000, f"{self.version} confirmed")
        for failure in (
            "updates: the release refused",
            "updates: the download failed",
            "updates: the new firmware was not installed",
            "install: not installed",
        ):
            if failure in text and not self.session_over:
                self.note(f"FAILED: {text.strip()[:200]}")
                self.over(3000, "a failure")


def release_summary(
    out: pathlib.Path,
    run: ReleaseRun,
    folder: pathlib.Path,
    manifest: dict[str, Any],
    verified: str,
) -> None:
    log = (out / "p4.log").read_text(errors="replace")
    image = run.image
    lines = []

    def found(pattern: str, after: int = 0) -> str | None:
        m = re.compile(pattern).search(log, after)
        return m.group(0)[:220] if m else None

    def all_of(pattern: str) -> list[str]:
        return [m.group(0)[:220] for m in re.finditer(pattern, log)]

    new_start = log.find(f"FemtoChess {run.version} on the CoreP4X")
    before, after = (log[:new_start], log[new_start:]) if new_start >= 0 else (log, "")
    starts = all_of(r"FemtoChess \S+ on the CoreP4X")
    hops = sorted(set(re.sub(r"^.*https: ", "", h) for h in all_of(r"https: \d+ from [^\n]*")))
    marks = [int(n) for n in re.findall(r"stack of update: (\d+) bytes never used", before)]
    checks = [
        (
            "the release",
            f"{manifest['release']}, firmware {manifest['firmware']['version']} "
            f"({manifest['firmware']['size']} bytes) at {manifest['firmware']['url']}",
        ),
        (
            "signed by the release key (release-tool verify)",
            verified.split(": ", 1)[-1] if "by the release key" in verified else None,
        ),
        ("starts, in order", " → ".join(s.split()[1] for s in starts) or None),
        ("v1 checks the release's signature", found(r"updates: a release signed by the \S+ key")),
        ("v1 finds it", found(r"updates: \S+ available[^\n]*")),
        (
            "the firmware from the test server (the emu build's mirror)",
            found(r"emu: the releases' \S+ from the test server[^\n]*"),
        ),
        ("Hugging Face's redirects followed (Https)", "; ".join(hops) or None),
        ("v1 downloads it", found(r"updates: downloaded and in place \(firmware: true\)")),
        (
            "v1 asks for the install",
            found(r"update: update/femtochess\.bin installs at the next start"),
        ),
        ("the install mode: the manifest", found(r"install: the manifest signed by[^\n]*")),
        (
            "the install mode: the image",
            found(r"install: \S+: an ESP32-P4 application image[^\n]*"),
        ),
        ("the install mode: ready", found(r"install: \S+ ready to write[^\n]*")),
        ("the flasher", "; ".join(m[:160] for m in all_of(r"flasher: pass \d+: [^\n]*")) or None),
        ("the flasher's end", found(r"flasher: (?:installed|NOT installed)[^\n]*")),
        (f"{run.version} starts", found(rf"FemtoChess {re.escape(run.version)} on the CoreP4X")),
        (
            f"{run.version} says it was updated",
            found(rf"updates: updated from {RELEASE_FROM} to {re.escape(run.version)}"),
        ),
        (
            f"{run.version} confirms",
            found(rf"updates: firmware {re.escape(run.version)} confirmed"),
        ),
        (
            f"{run.version} is the plain build: no emu line after its start",
            "none" if new_start >= 0 and "emu:" not in after else None,
        ),
        (
            f"{run.version}: the e-board's USB host (step 16)",
            found(r"bring-up 16/19 [^\n]*", max(new_start, 0)),
        ),
        (
            "the update thread's stack over HTTPS (32 KB, src/tasks.rs)",
            f"at most {32 * 1024 - min(marks)} bytes used ({min(marks)} never used)"
            if marks
            else None,
        ),
    ]
    checks += sha_checks(before)
    for what, path in run.reads:
        if path.exists():
            data = path.read_bytes()
            merged = (out / "p4.bin").read_bytes()
            same = all(data[o : o + n] == merged[o : o + n] for _, o, n in BELOW_FACTORY[:2])
            checks.append(
                (
                    f"flash below 0x{FACTORY:X}, {what}",
                    "bootloader and table as flashed" if same else "CHANGED",
                )
            )
    factory = out / "factory-install.bin"
    if factory.exists():
        checks.append(
            (
                "the factory partition after the install",
                "the release's image exactly"
                if factory.read_bytes() == image.read_bytes()
                else "NOT the release's image",
            )
        )
    files = {f["path"]: f for item in manifest["items"] for f in item["files"]}
    env = dict(os.environ, MTOOLS_SKIP_CHECK="1")
    wanted = [path for paths in RELEASE_ITEMS.values() for path in paths] + [
        "voices/fr-christina.opus"
    ]
    for path in wanted + ["femtochess/pack.json"]:
        target = out / "card-files" / path
        target.parent.mkdir(parents=True, exist_ok=True)
        copied = subprocess.run(
            ["mcopy", "-o", "-i", str(out / "card.img"), f"::/{path}", str(target)],
            capture_output=True,
            env=env,
            check=False,
        )
        if copied.returncode != 0:
            checks.append((f"the card's {path}", None))
            continue
        data = target.read_bytes()
        if path == "femtochess/pack.json":
            record = json.loads(data)
            release = record.get("release") or (record.get("manifest") or {}).get("release")
            checks.append(
                (
                    "the card's record",
                    f"release {release}, installed {', '.join(record.get('installed', []))}",
                )
            )
            continue
        digest = hashlib.sha256(data).hexdigest()
        good = digest == files[path]["sha256"] and (
            path != RELEASE_ITEMS["gaia"][0] or digest == GAIA_SHA256
        )
        checks.append(
            (
                f"the card's {path}",
                f"{len(data)} bytes, SHA-256 {digest[:16]}…, "
                f"{'the release' if good else 'NOT the release'}'s"
                if good
                else None,
            )
        )
    checks += heap_marks(log)
    for what, result in checks:
        lines.append(f"{'ok ' if result else 'NO '} {what}: {result or '-'}")
    lines.append("")
    lines.append("events: " + "; ".join(run.events))
    text = "\n".join(lines)
    (out / "summary.txt").write_text(text + "\n")
    print(text)


def release_main(args: argparse.Namespace, out: pathlib.Path) -> None:
    signal.signal(signal.SIGTERM, lambda *_: sys.exit("stopped"))
    if not args.release:
        sys.exit("--scenario release needs --release DIR (tools/release.sh's folder)")
    folder = pathlib.Path(args.release).resolve()
    manifest = json.loads((folder / "latest.json").read_text())
    image = folder / pathlib.Path(manifest["firmware"]["url"]).name
    if not image.exists() or not (folder / "latest.json.sig").exists():
        sys.exit(f"{folder}: no {image.name} or no latest.json.sig")
    with socket.socket() as probe:
        probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        try:
            probe.bind(("127.0.0.1", RELEASES_PORT))
        except OSError as e:
            sys.exit(f"port {RELEASES_PORT}, the releases' server's, is taken: {e}")
    radio = not args.no_radio
    build_release_board(args, out)
    # The release's signature, checked first: the emu build trusts the test key too (for a dry
    # run); the summary says which key signed it, and only the release key's is a release.
    verified = subprocess.run(
        [
            str(ROOT / "target/debug/release-tool"),
            "verify",
            "--test-key",
            str(folder / "latest.json"),
        ],
        check=True,
        capture_output=True,
        text=True,
    ).stdout.strip()
    say(verified)
    tools = emu_tools(args)
    release_card(out, manifest)
    configure_board(out)
    emu = ["nice", "-n", "19", args.esp_emu, "--config", "settings.json", "--log-color", "never"]
    shutil.copy(out / "p4.bin", out / "flash.bin")
    env = dict(os.environ, RUST_LOG=args.emu_log) if args.emu_log else None
    run = ReleaseRun(out, manifest["firmware"]["version"], image)
    releases = None
    deadline = time.monotonic() + args.seconds
    try:
        releases = Process(
            "releases",
            [
                sys.executable,
                "-I",
                "-m",
                "http.server",
                str(RELEASES_PORT),
                "--bind",
                "127.0.0.1",
                "--directory",
                str(folder),
            ],
            out,
        )
        update_session(
            args,
            out,
            emu,
            env,
            tools,
            {"v1": (out / "v1.elf", out / "p4.bin")},
            run,
            1,
            deadline,
            radio,
        )
    finally:
        if releases is not None:
            releases.stop(interrupt=True)
    shutil.copy(out / "p4-s1.log", out / "p4.log")
    release_summary(out, run, folder, manifest, verified)


def ethernet(
    args: argparse.Namespace, out: pathlib.Path, image: pathlib.Path, elf: pathlib.Path
) -> None:
    """Boot without a card. Distinct subnets catch station joins completed by wired DHCP."""
    configure_board(out)
    emu = [
        args.esp_emu,
        "--config",
        "settings.json",
        "--log-color",
        "never",
        "--timeout",
        f"{args.seconds}s",
    ]
    lines = queue.Queue()
    procs = []
    hosted = []
    pending = {
        "ethernet: address 10.0.3.2",
        "emu: Ethernet's address 10.0.3.2",
        "emu: HTTPS GET https://example.com/: 200",
        "clock: set from the network",
        "emu: mDNS:",
        "the first screen drawn",
    }
    try:
        if not args.no_radio:
            c6 = BOARD / "target/esp-emu/c6"
            procs.append(
                Process(
                    "c6",
                    [
                        *emu,
                        "--chip",
                        "esp32c6",
                        "--firmware",
                        str(c6 / "merged_flash.bin"),
                        "--elf",
                        str(c6 / "network_adapter.elf"),
                        "--hosted",
                        "bridge:slave:hosted.sock",
                        "--net",
                        "user,net=10.0.2.0/24",
                        "--wifi-ssid",
                        SSID,
                        "--wifi-password",
                        PASSWORD,
                        "--wifi-auth",
                        args.wifi_auth,
                        "--log-file",
                        "c6-emu.log",
                    ],
                    out,
                    cwd=out,
                )
            )
            for _ in range(100):
                if (out / "hosted.sock").exists():
                    break
                time.sleep(0.1)
            hosted = ["--hosted", "bridge:host:hosted.sock", "--hosted-reset-gpio", "42"]
            pending.update(["wifi: address 10.0.2.2", "emu: Ethernet failover passed"])
        p4 = Process(
            "p4",
            [
                *emu,
                "--chip",
                "esp32p4",
                "--psram-size",
                "32M",
                "--firmware",
                str(image),
                "--elf",
                str(elf),
                "--console",
                "usb-jtag",
                "--cosim-board",
                "board.json",
                "--net",
                "user,net=10.0.3.0/24",
                "--log-file",
                "p4-emu.log",
                *hosted,
            ],
            out,
            cwd=out,
            stdin=True,
            lines=lines,
        )
        procs.append(p4)
        while pending:
            _, line = lines.get()
            if line is None or "panic'ed" in line or "emu: no network address" in line:
                break
            if "emu: failover failed" in line or "emu: route source" in line:
                say(line)
                if "failed" in line:
                    break
            if hosted and "the application started" in line:
                p4.send(improv_join(SSID, PASSWORD))
            if "wifi: address 10.0.3.2" in line:
                sys.exit("Ethernet lease reported as a station address")
            for check in pending.copy():
                if check in line:
                    say(line)
                    pending.remove(check)
    finally:
        for proc in reversed(procs):
            proc.stop()
    if pending:
        sys.exit("Missing in p4.log: " + ", ".join(sorted(pending)))


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--out", type=pathlib.Path, default=ROOT / "target/esp-emu/run")
    ap.add_argument(
        "--seconds",
        type=int,
        help="the emulators' wall-clock limit (default 3600 for the tutor, 900 for the game)",
    )
    ap.add_argument(
        "--scenario",
        choices=("tutor", "game", "ethernet", "update", "release"),
        default="tutor",
        help="the tutor's run (Maia and Gaia together), a plain game, Ethernet, the board's "
        "updates, rescue and power cut, or a real release installed (the module's "
        "notes)",
    )
    ap.add_argument(
        "--release", help="the release's folder, as tools/release.sh leaves it (--scenario release)"
    )
    ap.add_argument(
        "--no-int8",
        action="store_true",
        help="Maia's f32 file only on the card, quantized by the firmware while it reads it",
    )
    ap.add_argument("--esp-emu", default=os.environ.get("ESP_EMU") or shutil.which("esp-emu"))
    ap.add_argument("--emu-tools", help="the esp-emulator repository's tools/ (default: cloned)")
    ap.add_argument("--no-radio", action="store_true", help="the P4 alone, without the C6 module")
    vintage = ap.add_mutually_exclusive_group()
    vintage.add_argument(
        "--vintage68k",
        "--vintage",
        "--feagv10",
        type=pathlib.Path,
        metavar="SET.ZIP",
        help="run the game with a local vintage ROM",
    )
    ap.add_argument(
        "--na3", action="store_true", help="start the vintage game with 1.Na3 to exercise search"
    )
    vintage.add_argument(
        "--genius",
        type=pathlib.Path,
        metavar="GEN32.ZIP",
        help="run the game with the user's Genius 68030 ROM",
    )
    ap.add_argument("--pie-check", action="store_true", help="with the pie-check feature")
    ap.add_argument(
        "--assets-zstd",
        action="store_true",
        help="use Zstandard for the firmware resources (default DEFLATE)",
    )
    ap.add_argument(
        "--test-sound",
        action="store_true",
        help="with the test-sound feature (an A, 440 Hz, at the boot), its pitch measured",
    )
    ap.add_argument("--no-build", action="store_true", help="what was built last")
    ap.add_argument("--emu-log", help="the emulators' RUST_LOG (their own log files), e.g. debug")
    ap.add_argument(
        "--wifi-auth",
        default="wpa2-wpa3",
        help="the emulator's access point: wpa2-wpa3 (default), wpa2-psk, wpa3-sae",
    )
    args = ap.parse_args()
    if args.assets_zstd and args.scenario not in ("game", "tutor"):
        ap.error("--assets-zstd needs --scenario game or tutor")
    if args.na3 and not args.vintage68k:
        ap.error("--na3 needs --vintage")
    if args.vintage68k and (args.scenario != "game" or not args.vintage68k.is_file()):
        ap.error("--vintage needs --scenario game and a local set ZIP")
    if args.genius and (args.scenario != "game" or not args.genius.is_file()):
        ap.error("--genius needs --scenario game and a local gen32.zip")
    if args.seconds is None:
        args.seconds = {
            "tutor": 3600,
            "game": 900,
            "ethernet": 240,
            "update": 10800,
            "release": 5400,
        }[args.scenario]
    if not args.esp_emu:
        sys.exit("no esp-emu: --esp-emu PATH, $ESP_EMU, or tools/esp-emu/install-esp-emu.sh")
    out = args.out.resolve()
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    if args.scenario == "update":
        update_main(args, out)
        return
    if args.scenario == "release":
        release_main(args, out)
        return
    radio = not args.no_radio
    image, elf = build(args, out)
    if args.scenario == "ethernet":
        ethernet(args, out, image, elf)
        return
    tools = emu_tools(args)
    card = [sys.executable, str(HERE / "make-card.py"), str(out / "card.img")]
    card += ["--vintage68k", str(args.vintage68k)] if args.vintage68k else []
    card += ["--genius", str(args.genius)] if args.genius else []
    card += ["--tutor"] if args.scenario == "tutor" else []
    card += ["--no-int8"] if args.no_int8 else []
    subprocess.run(card, check=True, stdout=subprocess.DEVNULL)
    configure_board(out)
    emu = ["nice", "-n", "19", args.esp_emu, "--config", "settings.json", "--log-color", "never"]
    ports = {name: free_port() for name in ("frames", "control", "eboard", "ble")}
    lines = queue.Queue()
    procs = []
    env = dict(os.environ, RUST_LOG=args.emu_log) if args.emu_log else None
    ble_result = None
    try:
        if radio:
            c6 = BOARD / "target/esp-emu/c6"
            # The phone looks for the board once told: after Wi-Fi's checks and the game (a phone on
            # the Pegasus emulation takes the board over; and under esp-emu a phone scanning or
            # connected keeps the module's Wi-Fi from working).
            ble = Process(
                "ble",
                [
                    "uv",
                    "run",
                    "-q",
                    "--locked",
                    "--script",
                    str(HERE / "pegasus_central.py"),
                    str(ports["ble"]),
                    "--go",
                    "--wait",
                    str(args.seconds // 3),
                ],
                out,
                stdin=True,
                lines=lines,
            )
            procs.append(ble)
            time.sleep(3)
            procs.append(
                Process(
                    "c6",
                    [
                        *emu,
                        "--chip",
                        "esp32c6",
                        "--firmware",
                        str(c6 / "merged_flash.bin"),
                        "--elf",
                        str(c6 / "network_adapter.elf"),
                        "--hosted",
                        "bridge:slave:hosted.sock",
                        "--net",
                        "user,net=10.0.2.0/24",
                        "--wifi-ssid",
                        SSID,
                        "--wifi-password",
                        PASSWORD,
                        "--wifi-auth",
                        args.wifi_auth,
                        "--ble-hci",
                        f"tcp:127.0.0.1:{ports['ble']}",
                        "--timeout",
                        f"{args.seconds}s",
                        "--log-file",
                        "c6-emu.log",
                    ],
                    out,
                    cwd=out,
                    env=env,
                )
            )
            for _ in range(100):
                if (out / "hosted.sock").exists():
                    break
                time.sleep(0.1)
        radio_args = (
            ["--hosted", "bridge:host:hosted.sock", "--hosted-reset-gpio", "42"] if radio else []
        )
        p4 = Process(
            "p4",
            [
                *emu,
                "--chip",
                "esp32p4",
                "--psram-size",
                "32M",
                "--firmware",
                str(image),
                "--net",
                "user,net=10.0.3.0/24",
                "--elf",
                str(elf),
                "--console",
                "usb-jtag",
                "--sd",
                "card.img,cs=50",
                "--cosim-board",
                "board.json",
                "--cosim-tcp",
                f"127.0.0.1:{ports['frames']}",
                "--control-tcp",
                f"127.0.0.1:{ports['control']}",
                "--uart1-tcp",
                f"127.0.0.1:{ports['eboard']}",
                "--i2s-wav",
                "sound.wav",
                *radio_args,
                "--timeout",
                f"{args.seconds}s",
                "--log-file",
                "p4-emu.log",
            ],
            out,
            cwd=out,
            stdin=True,
            lines=lines,
            env=env,
        )
        procs.append(p4)
        time.sleep(1)
        procs.append(
            Process(
                "frames",
                [
                    sys.executable,
                    "-I",
                    str(HERE / "frames.py"),
                    str(ports["frames"]),
                    str(out / "frames"),
                    "--emu-tools",
                    str(tools),
                    "--max",
                    "4000" if args.scenario == "tutor" else "400",
                ],
                out,
            )
        )
        eboard = Process(
            "eboard",
            [str(ROOT / "target/debug/femtochess-eboard"), f"127.0.0.1:{ports['eboard']}"],
            out,
            stdin=True,
        )
        procs.append(eboard)
        if args.scenario == "tutor":
            game = TutorGame(p4, eboard, ports["control"], radio)
        else:
            game = Game(p4, eboard, ports["control"], radio, args.na3)
        deadline = time.monotonic() + args.seconds
        network_done = not radio
        ble_done = not radio
        ble_told = False
        settle = None
        while time.monotonic() < deadline:
            try:
                name, text = lines.get(timeout=1)
            except queue.Empty:
                name, text = None, None
            except KeyboardInterrupt:
                say("interrupted")
                break
            if text is not None and name == "p4":
                game.line(text)
                if "emu: mDNS" in text or "emu: no network address" in text:
                    network_done = True
            game.tick()
            if text is not None and name == "ble" and "pegasus-central: board dump" in text:
                ble_result = "board dump received"
            if text is not None and name == "ble" and ("done" in text or "FAILED" in text):
                ble_done = True
                say(text)
            if name == "p4" and text is None:
                break
            if radio and game.done and network_done and not ble_told:
                ble_told = True
                ble.send("go\n")
                game.note("the phone told to look for the board")
            if game.done and network_done and ble_done:
                settle = settle or time.monotonic() + 15
                if time.monotonic() > settle:
                    break
    finally:
        # The emulators first: the frames' device and the e-board end when their sockets close.
        emulators = [p for p in procs if p.name in ("p4", "c6")]
        for proc in emulators + [p for p in reversed(procs) if p not in emulators]:
            proc.stop(
                wait=60 if proc.name == "frames" else 15,
                interrupt=proc in emulators or proc.name == "ble",
            )
    summary(
        out,
        game,
        radio,
        ble_result,
        args.test_sound,
        args.scenario,
        not args.no_int8,
        args.genius,
        args.vintage68k,
        args.assets_zstd,
    )


if __name__ == "__main__":
    main()
