"""The checks of the updates' and of the release's runs, on short logs and small images."""

import hashlib
import json
import pathlib

from harness.checks import Check, Log
from harness.release_checks import after_checks, card_item, card_record, factory_partition, signed
from harness.update_checks import (
    BLOCK,
    card_checks,
    cut_short,
    flash_read,
    flash_reads,
    install_modes,
    installed,
    powered_after_cut,
)
from harness.update_run import FACTORY, FlashRead


def failed(checks: list[Check]) -> list[str]:
    return [check.name for check in checks if not check.passed]


def start(version: str, reset: str, failed_starts: int, asked: str) -> str:
    return (
        f"FemtoChess {version} on the CoreP4X\n"
        f"install: last reset {reset}, {failed_starts} failed start(s) in a row, install asked: "
        f"{asked}\n"
    )


READ = """\
install: the running image (0.1.0, 14 bytes) copied to update/previous.bin
install: update/femtochess.bin read into PSRAM, 14 bytes, in 10s (its SHA-256 in 21ms); SHA-256 ab
install: the manifest signed by the Test key (checked in 8ms): firmware 0.1.1
"""
REFUSED = "install: not installed: the bootloader would not start this image on this chip\n"
TAKEN = """\
install: 0.1.1: an ESP32-P4 application image, 14 bytes, which this chip's bootloader takes
install: the screen shown (480×480), its progress bar at columns 1..2, rows 3..4 of the frame
femtochess::tasks: install: PSRAM 31000 KB free (lowest 31000 KB, largest block 30000 KB)
femtochess::tasks: install: image read: PSRAM 17000 KB free (lowest 1 KB, largest block 1 KB)
install: 0.1.1 ready to write, 14s after the install mode's start
flasher: the point of no return
"""
WRITTEN = """\
flasher: pass 1: written in 1700 ms, read back and checked in 2200 ms: SHA-256 equal
flasher: installed in 3900 ms (245 frames sent to the panel); restarting
"""
ASKED = start("0.1.0", "Restart", 0, "Some(Update)")
RESCUE = start("0.1.2", "Crash(Error)", 3, "None")


def test_an_install_and_each_of_its_steps() -> None:
    checks = install_modes(Log(ASKED + READ + TAKEN + WRITTEN), cut=False)
    assert failed(checks) == []
    assert "start 1 (0.1.0), the install: the flasher's end" in [c.name for c in checks]


def test_a_start_with_nothing_to_install_has_no_steps() -> None:
    checks = install_modes(Log(start("0.1.0", "Other", 0, "None")), cut=False)
    assert [c.detail for c in checks] == ["Other 0"]


def test_another_release_on_the_card_may_be_refused() -> None:
    whole = ASKED + READ + TAKEN + WRITTEN
    other = "install: not installed: the card has firmware 0.1.0 aa, not 0.1.2 bb\n"
    swapped = ASKED + "".join(READ.splitlines(keepends=True)[:2]) + other
    assert failed(install_modes(Log(whole * 4 + swapped), cut=False)) == []
    assert failed(install_modes(Log(whole * 3 + swapped), cut=False)) == [
        "start 4 (0.1.0), the install: refused before the point of no return"
    ]


def test_the_first_image_may_be_refused() -> None:
    refused = ASKED + READ + REFUSED
    assert failed(install_modes(Log(refused), cut=False)) == []
    assert failed(install_modes(Log(refused + refused), cut=False)) == [
        "start 2 (0.1.0), the install: refused before the point of no return"
    ]


def test_an_install_that_the_flasher_did_not_end_fails() -> None:
    bad = WRITTEN.replace("flasher: installed in", "flasher: NOT installed after a second pass,")
    checks = install_modes(Log(ASKED + READ + TAKEN + bad), cut=False)
    assert failed(checks) == ["start 1 (0.1.0), the install: the flasher's end"]
    assert "NOT installed" in next(c.detail for c in checks if not c.passed)


def test_only_the_last_install_may_be_cut() -> None:
    whole, cut = ASKED + READ + TAKEN + WRITTEN, ASKED + READ + TAKEN
    assert failed(install_modes(Log(whole + cut), cut=True)) == []
    assert failed(install_modes(Log(whole + cut), cut=False)) == [
        "start 2 (0.1.0), the install: the flasher's passes",
        "start 2 (0.1.0), the install: the flasher's end",
    ]
    assert len(failed(install_modes(Log(cut + whole), cut=True))) == 2


def test_the_rescue_checks_the_record() -> None:
    kept = "install: update/previous.bin is the image kept of firmware 0.1.1 (SHA-256 equal)\n"
    read = READ.splitlines(keepends=True)[1]
    checks = install_modes(Log(RESCUE + read + kept + TAKEN + WRITTEN), cut=False)
    assert failed(checks) == []
    assert failed(install_modes(Log(RESCUE + read + TAKEN + WRITTEN), cut=False)) == [
        "start 1 (0.1.2), the rescue: its record"
    ]


def test_the_flash_below_the_firmware_stays_as_it_was(tmp_path: pathlib.Path) -> None:
    merged = bytes(FACTORY)
    nvs = bytearray(merged)
    nvs[0xA000] = 1
    assert flash_read("point of no return 1", bytes(nvs), merged, None).passed
    assert flash_read("first line of 0.1.1", bytes(nvs), merged, bytes(nvs)).passed
    changed = flash_read("first line of 0.1.1", bytes(nvs), merged, merged)
    assert not changed.passed
    assert changed.detail.endswith("changed: nvs")
    table = bytearray(merged)
    table[0x9000] = 1
    assert not flash_read("point of no return 1", bytes(table), merged, None).passed

    assert failed(flash_reads([], merged)), "a flash never read shows nothing"
    missing = [FlashRead("point of no return 1", tmp_path / "none.bin")]
    assert failed(flash_reads(missing, merged))


def test_the_factory_partition_holds_an_image_whole() -> None:
    images = {"v1": b"one", "v2": b"two"}
    assert installed("install-1", b"two", images).detail == "3 bytes: v2's image exactly"
    assert not installed("install-1", b"tw", images).passed


def test_a_power_cut_leaves_the_new_image_then_the_old_one() -> None:
    new, old = b"n" * 4 * BLOCK, b"o" * 4 * BLOCK
    cut = new[: 2 * BLOCK] + b"\xff" * BLOCK + old[3 * BLOCK :]
    assert cut_short(cut, new, old).passed
    assert "first 131072 bytes (block 2" in cut_short(cut, new, old).detail
    assert cut_short(cut, new, old[:-32]).passed, "a shorter old image"
    assert not cut_short(new, new, old).passed, "written whole"
    assert not cut_short(old, new, old).passed, "not written at all"
    assert not cut_short(cut[:-1] + b"x", new, old).passed


def test_after_the_cut_the_bootloader_finds_nothing() -> None:
    boot = "ESP-ROM:esp32p4\nE (90) boot: Factory app partition is not bootable\n"
    assert powered_after_cut(boot).passed
    assert not powered_after_cut(boot + "FemtoChess 0.1.1 on the CoreP4X\n").passed
    assert not powered_after_cut("ESP-ROM:esp32p4\n").passed
    assert not powered_after_cut(None).passed


def test_the_card_has_the_releases_file_and_the_kept_images_record() -> None:
    new = b"FemtoChess's card file, release 0.1.2 (esp-emu's update scenario)\n"
    old = new.replace(b"0.1.2", b"0.1.0")
    record = b'{\n  "version": "0.1.1"\n}\n'
    assert failed(card_checks(new, record)) == []
    assert failed(card_checks(old, record)) == ["the card's file"]
    assert failed(card_checks(None, None)) == ["the card's file", "update/previous.json"]
    assert failed(card_checks(new, b"[]")) == ["update/previous.json"]


def test_only_the_release_key_signs_a_release() -> None:
    assert signed("latest.json: good signature, by the release key; release 0.2.0").passed
    assert not signed("latest.json: good signature, by the test key; release 0.2.0").passed


RELEASED = """\
FemtoChess 0.2.0 on the CoreP4X
femtochess::board: bring-up 16/19 USB host (USB-A port): the high-speed controller
updates: updated from 0.1.0 to 0.2.0
updates: firmware 0.2.0 confirmed
"""


def test_the_releases_firmware_is_the_plain_build() -> None:
    assert failed(after_checks(Log(RELEASED), "0.2.0")) == []
    emu = after_checks(Log(RELEASED + "emu: the e-board on UART1\n"), "0.2.0")
    assert failed(emu) == ["0.2.0 is the plain build: no emu line after its start"]
    usb = after_checks(Log(RELEASED.replace(": the high-speed", ": FAILED: no")), "0.2.0")
    assert failed(usb) == ["0.2.0: the e-board's USB host (step 16)"]
    assert len(failed(after_checks(Log(""), "0.2.0"))) == 5


def test_the_cards_files_are_the_releases() -> None:
    digest = hashlib.sha256(b"voice").hexdigest()
    assert card_item("voices/a", b"voice", digest).passed
    assert not card_item("voices/a", b"other", digest).passed
    assert not card_item("voices/a", None, digest).passed

    assert card_record(
        json.dumps({"release": "0.2.0", "installed": ["a"]}).encode(), "0.2.0"
    ).passed
    assert not card_record(json.dumps({"release": "0.1.0"}).encode(), "0.2.0").passed
    assert not card_record(None, "0.2.0").passed
    assert not card_record(b"[]", "0.2.0").passed


def test_the_factory_partition_is_the_releases_image() -> None:
    assert factory_partition(b"image", b"image").passed
    assert not factory_partition(b"imagf", b"image").passed
    assert not factory_partition(None, b"image").passed
