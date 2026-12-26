"""The updates' scenario (#58): the user, over four sessions."""

import pathlib
import re
from dataclasses import dataclass

from harness.builds import BOARD, ROOT
from harness.emulators import RELEASES_PORT
from harness.processes import Process, control
from harness.user import User

# The firmware's three versions, given at build time (`FEMTOCHESS_EMU_VERSION`,
# `boards/corep4x/src/update.rs`), older than the package's, v3 failing at every start
# (`FEMTOCHESS_EMU_PANIC`, `src/emu.rs`).
V1, V2, V3 = "0.1.0", "0.1.1", "0.1.2"


@dataclass(frozen=True)
class Version:
    """A build of the firmware: its files' name, what it says it is, why it fails if it does."""

    name: str
    number: str
    panic: str | None = None


VERSIONS = [Version("v1", V1), Version("v2", V2), Version("v3", V3, "the rescue's test")]
# The releases' server on this PC, which the emulated network reaches at its gateway, and the test
# key that signs its releases.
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
# The session that starts with another release on the card than the one asked for.
SWAPPED = 5
# How long (real seconds) a phase may wait for its next step.
UPDATE_STEP_WAIT = 1200


@dataclass(frozen=True)
class FlashRead:
    """The flash below the factory partition, read into a file."""

    what: str
    path: pathlib.Path


class UpdateRun(User):
    """The user and the releases' publisher, driven by the firmware's log lines, over six
    sessions (`update_main`), each a power cycle:
    1. v1 finds release 0.1.1 by itself, its image saved without our bootloader; Settings ›
       Updates, Download, Restart to install: refused before anything is written, v1 says so;
    2. the right 0.1.1 published; v1, Check now, Download, Restart to install: the install mode,
       the flasher, v2 says it was updated and confirms;
    3. release 0.1.2 published (v3, which fails at every start); v2, Check now, Download, Restart
       to install: v3 fails three times, the rescue puts v2 back, which says so and confirms;
    4. v2 downloads 0.1.2 once more; the power goes as it is about to restart;
    5. the card, meanwhile, was given release 0.1.0, signed too: v2 refuses it and says so;
    6. v2 installs 0.1.2, and the power is cut while the flasher writes it."""

    # How long (real seconds) a step may wait for the next.
    step_wait = UPDATE_STEP_WAIT
    sessions = 6

    def __init__(self, out: pathlib.Path) -> None:
        super().__init__()
        self.out = out
        self.session = 0
        self.session_over = False
        self.joined = False  # Improv's network, remembered from then on
        self.started = 0  # the application's starts in this session
        self.on_page = False  # Settings › Updates shown, since this start
        self.reads: list[FlashRead] = []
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

    def over(self, ms: int, why: str) -> None:
        """The session ends `ms` of emulated time from now."""
        self.note(f"session {self.session}: {why}")
        self.later(ms, "the session's end", self.end_session)

    def end_session(self) -> None:
        self.session_over = True
        self.done = self.session == self.sessions

    def swipe_up(self, after_ms: int) -> None:
        """A finger from the bottom to the top of the screen, in 240 ms, `after_ms` from now."""
        control(self.ctrl, f"part touch input down:241,460 after {after_ms}")
        for i, y in enumerate((380, 300, 220, 140, 60), start=1):
            control(self.ctrl, f"part touch input move:241,{y} after {after_ms + 40 * i}")
        control(self.ctrl, f"part touch input up after {after_ms + 240}")

    def to_updates_page(self, then_ms: int, what: str, xy: tuple[int, int]) -> None:
        """Home's Settings tile, the list swiped to its end, its last row (Settings › Updates);
        then `what` tapped at `xy`, `then_ms` after. All given to the emulator at once, by its own
        clock: on a busy PC the script's turns are too far apart for swipes that follow each
        other."""

        def touches() -> None:
            self.tap(HOME_SETTINGS, "Home's Settings tile")
            for i in range(4):
                self.swipe_up(2000 + 900 * i)
            self.tap(LAST_SETTINGS_ROW, "Settings › Updates", after_ms=6500)
            self.tap(xy, what, after_ms=6500 + then_ms)
            self.on_page = True

        self.later(1500, "Settings", touches)

    def read_flash(self, what: str) -> None:
        """The flash below the factory partition, now (`read-region` on the control channel)."""
        path = self.out / f"flash-below-factory-{len(self.reads):02d}.bin"
        answer = control(self.ctrl, f"read-region 0x0 0x{FACTORY:x} {path}")
        self.reads.append(FlashRead(what, path))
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
            if self.reads and self.reads[-1].what.startswith("point of no return"):
                # The first start after an install: the flash below the factory partition again,
                # and the factory partition, as long as the image that starts.
                self.read_flash(f"first line of {m.group(1)}")
                for version in VERSIONS:
                    if version.number == m.group(1):
                        size = (self.out / f"{version.name}.bin").stat().st_size
                        self.read_factory(f"install-{self.installs}", size)
        if "femtochess: the application started" in text:
            self.started += 1
            if not self.joined:
                self.joined = True
                self.join()
            if self.started == 1 and self.session not in (1, SWAPPED):
                # The day's check made already: Settings › Updates, Check now. Ethernet, which the
                # releases' server is on, had its address before the application started.
                self.to_updates_page(2500, "Check now", ONE_ACTION)
                self.to(f"session {self.session}: check")
        if "flasher: the point of no return" in text:
            self.installs += 1
            self.read_flash(f"point of no return {self.installs}")
            self.to(f"install {self.installs}")
        if (
            (m := re.search(r"flasher: (\d+) of (\d+) blocks written", text))
            and self.session == self.sessions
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
                self.note("the bootloader found no bootable application, 3 starts in a row")
                self.end_session()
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
        if "installs at the next start" in text and self.session == SWAPPED - 1:
            self.note(f"session {self.session}: switched off with the install asked for")
            self.end_session()
        if m := re.search(r"updates: updated from (\S+) to (\S+)", text):
            self.note(f"the application: updated from {m.group(1)} to {m.group(2)}")
        if m := re.search(r"updates: firmware (\S+) confirmed", text):
            self.note(f"confirmed: {m.group(1)}")
            if m.group(1) == V2 and self.session == 2:
                self.over(3000, "v2 confirmed")
        if "updates: the new firmware was not installed" in text:
            self.note(f"the application: {text.split('updates: ', 1)[-1]}")
            if self.session in (1, SWAPPED):
                self.over(3000, "the image refused, and said")
            if self.session == 3 and self.installs >= 3:
                self.rescued = True
        if "update: this start runs" in text:
            self.note(text.split("update: ", 1)[-1])
        if "this start confirmed" in text and self.session == 3 and self.rescued:
            self.over(3000, "v2 back, and confirmed")
