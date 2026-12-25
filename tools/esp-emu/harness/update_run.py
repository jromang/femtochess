"""The updates' scenario (#58): the user, over four sessions."""

import pathlib
import re
import time
from collections.abc import Callable

from harness.builds import BOARD, ROOT
from harness.processes import PASSWORD, SSID, Process, control, emulated_ms, improv_join, say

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
