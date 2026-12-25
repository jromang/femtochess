"""What the release's run has to show."""

import hashlib
import json
import pathlib
import re
from collections.abc import Mapping
from typing import Any

from harness.checks import Check, Log, seen
from harness.firmware_checks import heap_marks, sha_checks, update_stack
from harness.measures import card_file
from harness.release_run import GAIA_SHA256, RELEASE_FROM, RELEASE_ITEMS, ReleaseRun
from harness.update_checks import STARTED, flash_reads

RECORD = "femtochess/pack.json"
# The French voice's sounds, a file the card's record lacks.
VOICE_PACK = "voices/fr-christina.opus"


def signed(verified: str) -> Check:
    """Only the release key's signature makes a release: a dry run's, by the test key, fails here."""
    detail = verified.split(": ", 1)[-1]
    name = "signed by the release key (release-tool verify)"
    return Check(name, "by the release key" in verified, detail)


def before_checks(log: Log) -> list[Check]:
    """The board on v1, up to the flasher."""
    hops = {re.sub(r"^.*https: ", "", hop) for hop in log.all(r"https: \d+ from [^\n]*")}
    return [
        log.says("v1 checks the release's signature", r"updates: a release signed by the \S+ key"),
        log.says("v1 finds it", r"updates: \S+ available[^\n]*"),
        log.says(
            "the firmware from the test server (the emu build's mirror)",
            r"emu: the releases' \S+ from the test server[^\n]*",
        ),
        seen("Hugging Face's redirects followed (Https)", "; ".join(sorted(hops)) or None),
        log.says("v1 downloads it", r"updates: downloaded and in place \(firmware: true\)"),
        log.says(
            "v1 asks for the install", r"update: update/femtochess\.bin installs at the next start"
        ),
        log.says("the install mode: the manifest", r"install: the manifest signed by[^\n]*"),
        log.says(
            "the install mode: the image", r"install: \S+: an ESP32-P4 application image[^\n]*"
        ),
        log.says("the install mode: ready", r"install: \S+ ready to write[^\n]*"),
        seen("the flasher", "; ".join(log.all(r"flasher: pass \d+: [^\n]*")) or None),
        log.says("the flasher's end", r"flasher: installed[^\n]*"),
        update_stack(log),
        *sha_checks(log),
    ]


def after_checks(log: Log, version: str) -> list[Check]:
    """The release's own firmware, from its first line on: it is the plain build, and confirms."""
    said = re.escape(version)
    plain = f"{version} is the plain build: no emu line after its start"
    return [
        log.says(f"{version} starts", rf"FemtoChess {said} on the CoreP4X"),
        log.says(
            f"{version} says it was updated", rf"updates: updated from {RELEASE_FROM} to {said}"
        ),
        log.says(f"{version} confirms", rf"updates: firmware {said} confirmed"),
        log.never(plain, r"emu: [^\n]*") if log.text else Check(plain, False, "not started"),
        log.says(
            f"{version}: the e-board's USB host (step 16)",
            r"bring-up 16/19 [^:\n]+: (?!FAILED|skipped)[^\n]*",
        ),
    ]


def card_record(data: bytes | None, release: str) -> Check:
    """The card's record is the release's."""
    try:
        record = json.loads(data or b"")
        recorded = record.get("release") or (record.get("manifest") or {}).get("release")
        items = ", ".join(record.get("installed", []))
    except (ValueError, AttributeError, TypeError):
        return Check("the card's record", False, "not read")
    detail = f"release {recorded}, installed {items}"
    return Check("the card's record", recorded == release, detail)


def card_item(path: str, data: bytes | None, expected: str) -> Check:
    """A file of the card has the SHA-256 the manifest gives it."""
    if data is None:
        return Check(f"the card's {path}", False, "not on the card")
    digest = hashlib.sha256(data).hexdigest()
    whose = "the release's" if digest == expected else "NOT the release's"
    detail = f"{len(data)} bytes, SHA-256 {digest[:16]}…, {whose}"
    return Check(f"the card's {path}", digest == expected, detail)


def card_checks(out: pathlib.Path, manifest: Mapping[str, Any]) -> list[Check]:
    sums = {f["path"]: f["sha256"] for item in manifest["items"] for f in item["files"]}
    gaia = RELEASE_ITEMS["gaia"][0]
    paths = [path for paths in RELEASE_ITEMS.values() for path in paths] + [VOICE_PACK]
    return [
        Check("the manifest's Gaia is the one known", sums.get(gaia) == GAIA_SHA256),
        *(card_item(path, card_file(out, path), sums.get(path, "")) for path in paths),
        card_record(card_file(out, RECORD), manifest["release"]),
    ]


def factory_partition(read: bytes | None, image: bytes) -> Check:
    name = "the factory partition after the install"
    if read is None:
        return Check(name, False, "not read")
    whose = "the release's image exactly" if read == image else "NOT the release's image"
    return Check(name, read == image, whose)


def release_checks(
    out: pathlib.Path, run: ReleaseRun, manifest: Mapping[str, Any], verified: str
) -> list[Check]:
    """The run's checks, from what it left in `out`."""
    log = Log((out / "p4.log").read_text(errors="replace"))
    start = log.index(rf"FemtoChess {re.escape(run.version)} on the CoreP4X")
    firmware = manifest["firmware"]
    named = (
        f"{manifest['release']}, firmware {firmware['version']} ({firmware['size']} bytes) at "
        f"{firmware['url']}"
    )
    starts = [line.split()[1] for line in log.all(STARTED)]
    factory = out / "factory-install.bin"
    return [
        run.finished(),
        Check("the release", True, named),
        signed(verified),
        Check("starts, in order", starts[-1:] == [run.version], " → ".join(starts) or "no start"),
        *before_checks(Log(log.text[:start])),
        *after_checks(Log(log.text[start:] if start is not None else ""), run.version),
        *flash_reads(run.reads, (out / "p4.bin").read_bytes()),
        factory_partition(
            factory.read_bytes() if factory.exists() else None, run.image.read_bytes()
        ),
        *card_checks(out, manifest),
        *heap_marks(log),
    ]
