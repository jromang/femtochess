"""A real release's scenario (#58): the user, in one session."""

import pathlib
import re

from harness.builds import BOARD
from harness.processes import PASSWORD, SSID, improv_join
from harness.update_run import FIRST_OF_TWO, ONE_ACTION, UPDATE_STEP_WAIT, UpdateRun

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
