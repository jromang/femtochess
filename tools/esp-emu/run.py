#!/usr/bin/env python3
"""FemtoChess's CoreP4X firmware in Espressif's emulator, esp-emu, headless, from boot to a game
(#190): the bring-up checklist of `boards/corep4x/README.md` as far as the emulator allows.

  tools/esp-emu/run.py [--esp-emu PATH] [--out DIR] [--seconds N] [--no-radio] [--pie-check]
                       [--test-sound] [--no-build] [--emu-log LEVEL] [--wifi-auth MODE]
                       [--scenario tutor|game] [--no-int8]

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
  (`boards/corep4x/README.md`, "What esp-emu lacks for us").
- `game`: Play then Start, a game against Maia in int8 (a takeback by hand, the result declared
  with the two kings in the centre).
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

ROOT = pathlib.Path(__file__).resolve().parents[2]
HERE = ROOT / "tools/esp-emu"
BOARD = ROOT / "boards/corep4x"
RELEASE = BOARD / "target/riscv32imafc-esp-espidf/release"
EMU_VERSION = "v1.6.0"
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
HOME_SET_UP = (241, 171)      # Home: the Play card's lower part, "or set up the pieces"
SET_UP_POSITION = (241, 341)  # Set up the pieces: "Set up a position"
SETUP_START = (366, 426)      # Set up a position: Start
BAR_HINT = (54, 438)          # a game's bar: Hint, its first button
BAR_NEW_GAME = (291, 438)     # and New game, its third
STRONG = (266, 122)           # New game: Strong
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


def say(text):
    print(f"[run] {text}", flush=True)


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def nice_cargo(args, cwd):
    subprocess.run(["nice", "-n", "19", "cargo", *args, "-j", "2"], cwd=cwd, check=True)


def build(args, out):
    """The firmware (emu, and pie-check if asked), its merged image, the parts, the e-board, the
    C6's firmware."""
    features = ",".join(["emu"] + (["pie-check"] if args.pie_check else [])
                        + (["test-sound"] if args.test_sound else []))
    if not args.no_build:
        say(f"building the firmware with {features}")
        nice_cargo(["build", "--release", "--features", features], BOARD)
        say("building the parts")
        nice_cargo(["build", "--release", "--target", "wasm32-unknown-unknown"], HERE / "parts")
        say("building the e-board")
        nice_cargo(["build", "-p", "femtochess-sim", "--bin", "femtochess-eboard"], ROOT)
        if not args.no_radio:
            subprocess.run(["nice", "-n", "19", str(HERE / "build-c6.sh")], check=True)
    image, elf = out / "p4.bin", out / "p4.elf"
    shutil.copy(RELEASE / "femtochess", elf)
    subprocess.run(
        ["espflash", "save-image", "--chip", "esp32p4", "--flash-size", "16mb", "--merge",
         "--bootloader", str(RELEASE / "bootloader.bin"), "--partition-table",
         str(BOARD / "partitions.csv"), "--partition-table-offset", "0x9000", str(elf), str(image)],
        check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for wasm in (HERE / "parts/target/wasm32-unknown-unknown/release").glob("*.wasm"):
        shutil.copy(wasm, out / wasm.name)
    return image, elf


def emu_tools(args):
    """Espressif's tools/ folder (cosim_tcp), cloned at the release into the cache."""
    if args.emu_tools:
        return pathlib.Path(args.emu_tools)
    repo = CACHE / f"esp-emulator-{EMU_VERSION}"
    if not repo.exists():
        subprocess.run(["git", "clone", "-q", "--depth", "1", "--branch", EMU_VERSION,
                        "https://github.com/espressif/esp-emulator.git", str(repo)], check=True)
    return repo / "tools"


def improv_join(ssid, password):
    """Improv Serial's request to join a network, as the installer's page sends it."""
    args = bytes([len(ssid)]) + ssid.encode() + bytes([len(password)]) + password.encode()
    data = bytes([0x01, len(args)]) + args
    body = b"IMPROV" + bytes([1, 0x03, len(data)]) + data
    packet = body + bytes([sum(body) & 0xFF])
    assert b"\n" not in packet, "the emulator's console forwards lines: no newline in the packet"
    return b"\n" + packet + b"\n"


class Process:
    """A process whose output goes to a log, line by line, and to `lines` if given."""

    def __init__(self, name, cmd, out, cwd=None, stdin=False, lines=None, env=None):
        self.name = name
        self.log = open(out / f"{name}.log", "wb")
        self.proc = subprocess.Popen(
            cmd, cwd=cwd, env=env, stdin=subprocess.PIPE if stdin else subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, start_new_session=True)
        self.lines = lines
        threading.Thread(target=self.pump, daemon=True).start()

    def pump(self):
        for raw in self.proc.stdout:
            self.log.write(raw)
            self.log.flush()
            if self.lines is not None:
                self.lines.put((self.name, raw.decode(errors="replace").rstrip()))
        if self.lines is not None:
            self.lines.put((self.name, None))

    def send(self, data):
        try:
            self.proc.stdin.write(data if isinstance(data, bytes) else data.encode())
            self.proc.stdin.flush()
        except (BrokenPipeError, OSError):
            pass

    def stop(self, wait=15, interrupt=True):
        """Interrupts the process (or waits for it to end by itself), killing it after `wait`."""
        if self.proc.poll() is None:
            try:
                if interrupt:
                    os.killpg(self.proc.pid, signal.SIGINT)
                self.proc.wait(wait)
            except (subprocess.TimeoutExpired, ProcessLookupError):
                os.killpg(self.proc.pid, signal.SIGKILL)
                self.proc.wait()


def control(port, command):
    """One command on the emulator's control channel, its answer."""
    with socket.create_connection(("127.0.0.1", port), timeout=5) as s:
        s.sendall(command.encode() + b"\n")
        s.shutdown(socket.SHUT_WR)
        return s.makefile().readline().strip()


class Game:
    """The user: Wi-Fi from Improv, a tap on Play, the game on the e-board; driven by the
    firmware's log lines."""

    def __init__(self, p4, eboard, ctrl, radio):
        self.p4, self.eboard, self.ctrl, self.radio = p4, eboard, ctrl, radio
        self.engine_moves = 0
        # The emulated time (ms) once Start has been tapped and its game is on the screen.
        self.play_from = None
        self.moved = False
        self.polled = 0.0
        self.took_back = False
        self.done = False
        self.events = []

    def note(self, what):
        self.events.append(what)
        say(what)

    def board(self, command):
        self.eboard.send(command + "\n")

    def tap(self, x, y, after_ms=0):
        when = f" after {after_ms}" if after_ms else ""
        answer = control(self.ctrl, f"part touch input tap:{x},{y}{when}")
        self.note(f"tapped the touch panel at {x},{y}{when}: {answer}")

    def line(self, text):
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

    def tick(self):
        """The first move, once the game started from the screen is shown."""
        if self.play_from is None or self.moved or time.monotonic() - self.polled < 1:
            return
        self.polled = time.monotonic()
        if emulated_ms(self.ctrl) >= self.play_from:
            self.moved = True
            self.board(f"move {FIRST}")


class TutorGame:
    """The tutor's run (the module's notes): a step at a time, driven by the firmware's log lines
    (the `game:` lines, and the tutor's: its judge's lines, its verdicts and shares, the hint),
    the taps and the board's moves scheduled in emulated time."""

    def __init__(self, p4, eboard, ctrl, radio):
        self.p4, self.eboard, self.ctrl, self.radio = p4, eboard, ctrl, radio
        self.step = "boot"
        self.since = time.monotonic()
        self.pending = []           # (emulated ms, what, action), in order
        self.polled = 0.0
        # When the judge last saw a position to depth 10, and when the board's position the
        # player moves from came (a position set up from the screen counts its moves from 1).
        self.judged_at = 0.0
        self.position_at = 0.0
        self.waiting = None         # the player's next move against Gaia, until the judge sees
        self.gaia_moves = list(GAIA_MOVES)
        self.maia_built = False     # the tutor's Maia beside Gaia, for the last move's share
        self.done = False
        self.events = []

    def note(self, what):
        self.events.append(what)
        say(what)

    def to(self, step):
        self.step = step
        self.since = time.monotonic()
        say(f"step: {step}")

    def board(self, command):
        self.eboard.send(command + "\n")
        say(f"e-board: {command}")

    def tap(self, xy, what):
        answer = control(self.ctrl, f"part touch input tap:{xy[0]},{xy[1]}")
        self.note(f"tapped {what} at {xy[0]},{xy[1]}: {answer}")

    def later(self, ms, what, action):
        """`action` once `ms` more of emulated time have passed."""
        self.pending.append((emulated_ms(self.ctrl) + ms, what, action))

    def line(self, text):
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
        elif ("emu: mDNS" in text or "emu: no Wi-Fi address" in text) and self.step == "network":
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

    def join(self):
        self.p4.send(improv_join(SSID, PASSWORD))
        self.note(f"Improv: asked the board to join {SSID!r}")

    def set_up(self):
        """Home's "or set up the pieces", "Set up a position", Start: a game from the Ruy Lopez
        already on the board."""
        self.later(3000, "Home's set-up", lambda: self.tap(HOME_SET_UP, "Home's set-up"))
        self.later(5500, "Set up a position",
                   lambda: self.tap(SET_UP_POSITION, "Set up a position"))
        self.later(8000, "Start", lambda: self.tap(SETUP_START, "the set-up's Start"))
        self.to("ruy")

    def engine_plays(self, san, uci):
        if self.step == "blunder":
            self.note(f"Maia answers {san}: left off the board, for the tutor's Take back")
        elif self.step in ("castled", "after-hint", "gaia"):
            self.board(f"move {uci}")

    def engine_on_board(self):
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

    def tick(self):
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
                    self.note(f"no new judge's lines at depth 10, or no tutor's Maia, after "
                              f"{JUDGE_WAIT} s: {self.waiting} all the same")
                self.board(f"move {self.waiting}")
                self.waiting = None
                self.since = time.monotonic()
        elif self.step not in ("boot", "network", "done") and not self.done and waited > STEP_WAIT:
            self.note(f"step {self.step}: nothing after {STEP_WAIT} s; the run gives up")
            self.to("done")
            self.done = True


def emulated_ms(port):
    """The emulated time, from the control channel."""
    answer = control(port, "part clock")
    return int(answer.split()[1]) if answer.startswith("ok ") else 0


def heard(sound, out):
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


def pitch(path):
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


def logged_at(log, index):
    """The emulated time (ms since the boot) of the firmware's log line holding `index`."""
    start = log.rfind("\n", 0, index) + 1
    m = re.match(r"[IWE] \((\d+)\)", log[start:])
    return int(m.group(1)) if m else None


HEAP = re.compile(r"\((\d+)\) femtochess::tasks: ([^:\n]+): (internal RAM|PSRAM) (\d+) KB free "
                  r"\(lowest (\d+) KB, largest block (\d+) KB\)")


def heap_marks(log):
    """The heap's reports: for the internal RAM and the PSRAM, the lowest free since the boot,
    the smallest largest block, and the last report."""
    marks = []
    for kind in ("PSRAM", "internal RAM"):
        reports = [(int(t), when, int(free), int(lowest), int(largest))
                   for t, when, k, free, lowest, largest in HEAP.findall(log) if k == kind]
        if not reports:
            marks.append((f"heap: {kind}", None))
            continue
        lowest = min(reports, key=lambda r: r[3])
        block = min(reports, key=lambda r: r[4])
        last = reports[-1]
        marks.append((f"heap: {kind}", f"lowest free since the boot {lowest[3]} KB (by \"{lowest[1]}\", "
                      f"{lowest[0] / 1000:.0f} s); smallest largest block {block[4]} KB (\"{block[1]}\", "
                      f"{block[0] / 1000:.0f} s); last report \"{last[1]}\" at {last[0] / 1000:.0f} s: "
                      f"{last[2]} KB free, largest block {last[4]} KB"))
    return marks


def frame_after(out, ms, name):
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


def summary(out, game, radio, ble, test_sound, scenario, int8):
    log = (out / "p4.log").read_text(errors="replace")
    lines = []
    steps = {}
    for m in STEP.finditer(log):
        n, what, rest = int(m.group(1)), m.group(2), m.group(3)
        status = "FAILED" if rest.startswith("FAILED") else "skipped" if rest.startswith("skipped") else "passes"
        steps[n] = (what, status, rest[:150])
    for n in range(1, 20):
        what, status, rest = steps.get(n, ("?", "not reached", ""))
        lines.append(f"{n:2}. {what}: {status} — {rest}")

    def found(pattern, after=0):
        m = re.compile(pattern).search(log, after)
        return m.group(0)[:200] if m else None

    def at(pattern, after=0):
        m = re.compile(pattern).search(log, after)
        return (m.start(), logged_at(log, m.start())) if m else (None, None)

    checks = [
        ("application started", found(r"the application started in [^\n]*")),
        ("PIE kernels installed", found(r"Maia's int8 kernels on the PIE installed[^\n]*")),
        ("Maia in int8", found(r"Maia's network in int8[^\n]*")),
        ("the e-board on UART1", found(r"board: connected, [^\n]*")),
        # A tap's interrupt may come after the tick that read the panel first: the line that
        # it works, if it ever does.
        ("touch", found(r"its interrupt works[^\n]*")
         or found(r"a finger found without the interrupt[^\n]*")),
        ("PIE check", found(r"PIE check: (all equal|DIFFERENT)[^\n]*")),
        ("Gaia's PIE kernels installed", found(r"Gaia's P4-B kernels on the PIE installed[^\n]*")),
        ("PIE check: Gaia's kernels", found(r"PIE check: Gaia's kernels: all equal[^\n]*")),
        ("PIE check: Gaia's evaluations", found(r"PIE check: Gaia's evaluations: all \d+ equal[^\n]*")),
        ("PIE check: Gaia's searches", found(r"PIE check: Gaia's searches: [^\n]*")
         if not found(r"PIE check: Gaia to depth \d+ on [^\n]*DIFFERENT") else None),
        ("PIE check: Gaia passed", found(r"PIE check: passed: Gaia[^\n]*")),
    ]
    if not int8:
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
        reread = re.findall(r"put away for the analysing Gaia|engine: Maia[^\n]* comes back", maia_part)
        maia_built = len(re.findall(r"Maia's network in int8", maia_part))
        _, blunder_ms = at(r"tutor: \d+\. Bb5 \?[^\n]*stops the game")
        _, castle_ms = at(r"tutor: \d+\. O-O: ")
        _, hint_ms = at(r"game: the hint, ")
        maia_share_at, maia_share_ms = at(r"tutor: \d+\.+ [^:\n]+: [^\n]*\(from Maia\)", gaia_at or 0)
        checks += [
            ("game from the Ruy Lopez", found(r"game: a new game")),
            ("Gaia built beside Maia", found(r"analysis: Gaia built in [^\n]*beside Maia[^\n]*")),
            ("the judge's lines", found(r"tutor: the judge's lines before \d+\.[^\n]*")),
            ("Bb5: its players' share", found(r"tutor: \d+\. Bb5: [^\n]*")),
            ("Bb5: its verdict", found(r"tutor: \d+\. Bb5 \?[^\n]*")),
            ("the tutor's screen, its frame", frame_after(out, blunder_ms, "blunder")),
            ("Take back", found(r"game: \d+ move\(s\) taken back")),
            ("O-O: its players' share", found(r"tutor: \d+\. O-O: [^\n]*")),
            ("the share in the game's news, its frame", frame_after(out, castle_ms, "players-share")),
            ("the hint", found(r"game: the hint, [^\n]*")),
            ("the hint, its frame", frame_after(out, hint_ms, "hint")),
            ("Maia read once, never put away against Maia",
             f"Maia built {maia_built} time(s), never put away" if maia_built == 1 and not reread
             else None),
            ("Gaia the opponent", found(r"engine: Gaia, in [^\n]*")),
            ("the tutor's Maia beside Gaia", found(r"tutor: its Maia built in [^\n]*beside Gaia[^\n]*")),
            ("a share from Maia against Gaia", found(r"tutor: \d+\.+ [^:\n]+: [^\n]*\(from Maia\)",
                                                    gaia_at or 0)),
            ("the share from Maia, its frame", frame_after(out, maia_share_ms, "maia-share")),
            ("a verdict against Gaia", (found(r"tutor: \d+\.+ \S+ \?+: [^\n]*", gaia_at)
                                        or found(r"tutor: \d+\.+ [^\n]* at depth [^\n]*", gaia_at))
             if gaia_at is not None else None),
            ("game: over", found(r"game: over[^\n]*")),
        ]
    checks += heap_marks(log)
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
    checks += [("frames", f"{len(frames)} PNG" if frames else None),
               ("sound", f"{seconds:.1f} s heard" if seconds > 0 else None)]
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


def read_games(out):
    """The PGN files the firmware wrote to the card."""
    env = dict(os.environ, MTOOLS_SKIP_CHECK="1")
    listing = subprocess.run(["mdir", "-b", "-i", str(out / "card.img"), "::/games"],
                             capture_output=True, text=True, env=env)
    files = [f for f in listing.stdout.split() if f.lower().endswith(".pgn")]
    if not files:
        return None
    (out / "games").mkdir(exist_ok=True)
    saved = []
    for f in files:
        subprocess.run(["mcopy", "-o", "-i", str(out / "card.img"), f, str(out / "games")], env=env)
        text = (out / "games" / pathlib.PurePosixPath(f).name).read_text(errors="replace")
        moves = " ".join(l for l in text.splitlines() if l and not l.startswith("["))
        saved.append(f"{pathlib.PurePosixPath(f).name}: {moves[:160]}")
    return " | ".join(saved)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--out", type=pathlib.Path, default=ROOT / "target/esp-emu/run")
    ap.add_argument("--seconds", type=int,
                    help="the emulators' wall-clock limit (default 3600 for the tutor, 900 for the game)")
    ap.add_argument("--scenario", choices=("tutor", "game"), default="tutor",
                    help="the tutor's run (Maia and Gaia together) or a plain game (the module's notes)")
    ap.add_argument("--no-int8", action="store_true",
                    help="Maia's f32 file only on the card, quantized by the firmware while it reads it")
    ap.add_argument("--esp-emu", default=os.environ.get("ESP_EMU") or shutil.which("esp-emu"))
    ap.add_argument("--emu-tools", help="the esp-emulator repository's tools/ (default: cloned)")
    ap.add_argument("--no-radio", action="store_true", help="the P4 alone, without the C6 module")
    ap.add_argument("--pie-check", action="store_true", help="with the pie-check feature")
    ap.add_argument("--test-sound", action="store_true",
                    help="with the test-sound feature (an A, 440 Hz, at the boot), its pitch measured")
    ap.add_argument("--no-build", action="store_true", help="what was built last")
    ap.add_argument("--emu-log", help="the emulators' RUST_LOG (their own log files), e.g. debug")
    ap.add_argument("--wifi-auth", default="wpa2-wpa3",
                    help="the emulator's access point: wpa2-wpa3 (default), wpa2-psk, wpa3-sae")
    args = ap.parse_args()
    if args.seconds is None:
        args.seconds = 3600 if args.scenario == "tutor" else 900
    if not args.esp_emu:
        sys.exit("no esp-emu: --esp-emu PATH, $ESP_EMU, or tools/esp-emu/install-esp-emu.sh")
    out = args.out.resolve()
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    radio = not args.no_radio
    image, elf = build(args, out)
    tools = emu_tools(args)
    card = [sys.executable, str(HERE / "make-card.py"), str(out / "card.img")]
    card += ["--tutor"] if args.scenario == "tutor" else []
    card += ["--no-int8"] if args.no_int8 else []
    subprocess.run(card, check=True, stdout=subprocess.DEVNULL)
    (out / "board.json").write_text(
        '{ "parts": {\n'
        f'    "chips": {{ "module": "corep4x_chips.wasm", "pins": {{ "SCL": 9, "SDA": 11, "EPOCH": {int(time.time())} }} }},\n'
        '    "touch": { "module": "cst3530.wasm", "pins": { "SCL": 9, "SDA": 11, "INT": 1 } }\n'
        "} }\n")
    (out / "settings.json").write_text('{"autoupdate": false}\n')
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
            ble = Process("ble", ["uv", "run", "-q", "--with", "bumble>=0.0.220,<0.1", "python",
                                  str(HERE / "pegasus_central.py"), str(ports["ble"]), "--go",
                                  "--wait", str(args.seconds // 3)],
                          out, stdin=True, lines=lines)
            procs.append(ble)
            time.sleep(3)
            procs.append(Process("c6", [*emu, "--chip", "esp32c6", "--firmware", str(c6 / "merged_flash.bin"),
                                        "--elf", str(c6 / "network_adapter.elf"),
                                        "--hosted", "bridge:slave:hosted.sock",
                                        "--net", "user,net=10.0.2.0/24", "--wifi-ssid", SSID,
                                        "--wifi-password", PASSWORD, "--wifi-auth", args.wifi_auth,
                                        "--ble-hci", f"tcp:127.0.0.1:{ports['ble']}",
                                        "--timeout", f"{args.seconds}s", "--log-file", "c6-emu.log"],
                                 out, cwd=out, env=env))
            for _ in range(100):
                if (out / "hosted.sock").exists():
                    break
                time.sleep(0.1)
        radio_args = ["--hosted", "bridge:host:hosted.sock", "--hosted-reset-gpio", "42"] if radio else []
        p4 = Process("p4", [*emu, "--chip", "esp32p4", "--psram-size", "32M", "--firmware", str(image),
                            "--elf", str(elf), "--console", "usb-jtag", "--sd", "card.img,cs=50",
                            "--cosim-board", "board.json", "--cosim-tcp", f"127.0.0.1:{ports['frames']}",
                            "--control-tcp", f"127.0.0.1:{ports['control']}",
                            "--uart1-tcp", f"127.0.0.1:{ports['eboard']}", "--i2s-wav", "sound.wav",
                            *radio_args, "--timeout", f"{args.seconds}s", "--log-file", "p4-emu.log"],
                     out, cwd=out, stdin=True, lines=lines, env=env)
        procs.append(p4)
        time.sleep(1)
        procs.append(Process("frames", [sys.executable, "-I", str(HERE / "frames.py"), str(ports["frames"]),
                                        str(out / "frames"), "--emu-tools", str(tools),
                                        "--max", "4000" if args.scenario == "tutor" else "400"], out))
        eboard = Process("eboard", [str(ROOT / "target/debug/femtochess-eboard"),
                                    f"127.0.0.1:{ports['eboard']}"], out, stdin=True)
        procs.append(eboard)
        kind = TutorGame if args.scenario == "tutor" else Game
        game = kind(p4, eboard, ports["control"], radio)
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
                if "emu: mDNS" in text or "emu: no Wi-Fi address" in text:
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
            proc.stop(wait=60 if proc.name == "frames" else 15, interrupt=proc in emulators or proc.name == "ble")
    summary(out, game, radio, ble_result, args.test_sound, args.scenario, not args.no_int8)


if __name__ == "__main__":
    main()
