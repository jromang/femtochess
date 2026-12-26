"""What the updates' run has to show."""

import json
import pathlib
import re

from harness.checks import Check, Log, seen
from harness.firmware_checks import heap_marks, sha_checks, update_stack
from harness.measures import card_file
from harness.update_run import (
    BELOW_FACTORY,
    CARD_FILE,
    FACTORY,
    V1,
    V2,
    VERSIONS,
    FlashRead,
    UpdateRun,
)

# The installs that must be refused, by their order: an image that the bootloader would not start,
# another release than the one asked for.
REFUSED = (1, 5)
STARTED = r"FemtoChess \S+ on the CoreP4X"
BLOCK = 0x10000
# The steps of an install mode that has something to do, in order: what the log says of each. The
# install's own, and the rescue's.
KEPT = (
    r"install: (?:update/previous\.bin is already the running image|"
    r"the running image \(\S+, \d+ bytes\) copied)[^\n]*"
)
MANIFEST = r"install: the manifest signed by[^\n]*"
RECORD = r"install: \S+ is the image kept of firmware[^\n]*"


def install_steps(rescue: bool) -> list[tuple[str, str]]:
    return [
        ("why", r"install: last reset [^\n]*"),
        *([] if rescue else [("the running image kept", KEPT)]),
        ("the image read", r"install: \S+ read into PSRAM[^\n]*"),
        ("its record", RECORD) if rescue else ("its manifest", MANIFEST),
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
        ("the flasher's end", r"flasher: installed[^\n]*"),
    ]


def install_mode(name: str, part: Log, rescue: bool, may_refuse: bool, cut: bool) -> list[Check]:
    """The checks of one install mode, whose lines are `part`: each of its steps, up to the
    flasher's end; or to why it stopped before the point of no return, which is right only for the
    image that must be refused; or to the power cut."""
    refused = part.found(r"install: not installed: [^\n]*")
    written = part.index(r"flasher: the point of no return") is not None
    checks = []
    for label, pattern in install_steps(rescue):
        text = "; ".join(part.all(pattern)[:2])
        if text:
            checks.append(Check(f"{name}: {label}", True, text))
        elif refused and not written:
            why = f"{name}: refused before the point of no return"
            return [*checks, Check(why, may_refuse, refused)]
        elif written and cut and label.startswith("the flasher's"):
            during = "during the write, as planned (below)"
            return [*checks, Check(f"{name}: the power cut", True, during)]
        else:
            end = part.found(r"flasher: NOT installed[^\n]*") if "end" in label else None
            checks.append(Check(f"{name}: {label}", False, end or ""))
    return checks


def install_modes(log: Log, cut: bool) -> list[Check]:
    """Each start's install mode: the failed starts it counted; and, where it had something to do
    (an install asked for, or the rescue), its steps. Release 0.1.1's first image is refused, and the
    release put on the card in the place of another; the last install is the one cut."""
    starts = [m.start() for m in re.finditer(r"install: last reset", log.text)]
    counted, checks, installs = [], [], 0
    last_asked = log.text.rfind("install asked: Some(")
    for n, at in enumerate(starts, start=1):
        end = starts[n] if n < len(starts) else len(log.text)
        part = Log(log.text[at:end])
        what = part.found(r"install: last reset [^\n]*") or ""
        counted.append(
            re.sub(r"install: last reset (\S+), (\d+) failed start\(s\).*", r"\1 \2", what)
        )
        failed = re.search(r"(\d+) failed start\(s\)", what)
        rescue = "install asked: None" in what and failed is not None and int(failed.group(1)) >= 3
        if "install asked: Some(" not in what and not rescue:
            continue
        installs += 1
        version = re.findall(r"FemtoChess (\S+) on the CoreP4X", log.text[:at])
        name = f"start {n} ({version[-1] if version else '?'}), "
        name += "the rescue" if rescue else "the install"
        is_cut = cut and at <= last_asked < end
        checks += install_mode(name, part, rescue, may_refuse=installs in REFUSED, cut=is_cut)
    order = seen("each start's last reset and failed starts in a row", " → ".join(counted) or None)
    return [*checks, order]


def log_checks(log: Log, cut: bool) -> list[Check]:
    """What the sessions' consoles say."""
    starts = [start.split()[1] for start in log.all(STARTED)]
    failed = len(log.all(r"this firmware fails at every start on purpose"))
    return [
        seen("starts, in order", " → ".join(starts) or None),
        log.says(
            "v1 refuses 0.1.1 saved without our bootloader",
            r"install: not installed: the bootloader would not start[^\n]*",
        ),
        log.says(
            "v1 says so", r"updates: the new firmware was not installed: the bootloader[^\n]*"
        ),
        log.says("v1 finds 0.1.1", r"updates: 0\.1\.1 available[^\n]*"),
        log.says("v1 downloads it", r"updates: downloaded and in place \(firmware: true\)"),
        log.says(
            "v1 asks for the install", r"update: update/femtochess\.bin installs at the next start"
        ),
        *install_modes(log, cut),
        log.says("v2 says it was updated", r"updates: updated from 0\.1\.0 to 0\.1\.1"),
        log.says("v2 confirms", r"updates: firmware 0\.1\.1 confirmed"),
        log.says("v2 finds 0.1.2", r"updates: 0\.1\.2 available[^\n]*"),
        Check("v3 fails at its starts", failed >= 3, f"{failed} start(s) failed"),
        log.says("the rescue", r"install: last reset Crash\(\w+\), 3 failed start\(s\)[^\n]*"),
        log.says(
            "v2 again, it says so",
            r"updates: the new firmware was not installed: \S+ failed to start[^\n]*",
        ),
        log.says(
            "v2's start confirmed after the rescue",
            r"firmware 0\.1\.1 ran a while: this start confirmed",
        ),
        log.says(
            "v2 refuses the older signed release found on the card",
            r"install: not installed: the card has firmware 0\.1\.0 [^\n]*",
        ),
        update_stack(log),
        *sha_checks(log),
    ]


def flash_read(what: str, data: bytes, merged: bytes, before: bytes | None) -> Check:
    """The flash below the factory partition: its bootloader and its table those of the `merged`
    image flashed, and nothing changed since `before`, the read at the point of no return."""
    as_flashed = all(data[o : o + n] == merged[o : o + n] for _, o, n in BELOW_FACTORY[:2])
    line = f"{what}: bootloader and table {'as flashed' if as_flashed else 'CHANGED'}"
    changed = []
    if before is not None:
        changed = [name for name, o, n in BELOW_FACTORY if data[o : o + n] != before[o : o + n]]
        line += f"; against the point of no return: {'all the same' if not changed else 'changed: ' + ', '.join(changed)}"
    return Check(f"flash below 0x{FACTORY:X}", as_flashed and not changed, line)


def flash_reads(reads: list[FlashRead], merged: bytes) -> list[Check]:
    """Each read of the flash below the factory partition; a new firmware's first line's against
    the point of no return before it."""
    checks = []
    before = None
    for read in reads:
        if not read.path.exists():
            checks.append(Check(f"flash below 0x{FACTORY:X}", False, f"{read.what}: not read"))
            before = None
            continue
        data = read.path.read_bytes()
        first = read.what.startswith("first line")
        checks.append(flash_read(read.what, data, merged, before if first else None))
        before = data
    if not checks:
        checks.append(Check(f"flash below 0x{FACTORY:X}", False, "never read"))
    return checks


def installed(name: str, data: bytes, images: dict[str, bytes]) -> Check:
    """The factory partition after an install: one of the images, byte for byte."""
    whose = next((version for version, image in images.items() if image == data), None)
    detail = f"{whose}'s image exactly" if whose else "no image's"
    return Check(f"factory partition {name}", whose is not None, f"{len(data)} bytes: {detail}")


def cut_short(data: bytes, new: bytes, old: bytes) -> Check:
    """The factory partition as the power cut left it: the new image up to the block being written,
    then the old one."""
    same = next((i for i, (a, b) in enumerate(zip(data, new)) if a != b), len(data))
    block = same // BLOCK
    rest = (block + 1) * BLOCK
    # The new image may be the longer: past the old one's end, the partition held anything.
    end = min(len(data), len(old))
    kept = 0 < same < len(data) and rest < end and data[rest:end] == old[rest:end]
    return Check(
        "factory partition after-cut",
        kept,
        f"{len(data)} bytes: v3's for its first {same} bytes (block {block} of 64 KB being "
        f"written), then {'v2' if kept else 'other'} bytes",
    )


def factory_partition(out: pathlib.Path, cut: bool) -> list[Check]:
    """The factory partition after each install, and after the power cut."""
    images = {v.name: (out / f"{v.name}.bin").read_bytes() for v in VERSIONS}
    installs = sorted(out.glob("factory-install-*.bin"))
    checks = [
        installed(path.stem.removeprefix("factory-"), path.read_bytes(), images)
        for path in installs
    ] or [Check("factory partition", False, "no install")]
    after = out / "factory-after-cut.bin"
    if cut and after.exists():
        checks.append(cut_short(after.read_bytes(), images["v3"], images["v2"]))
    return checks


def powered_after_cut(boot: str | None) -> Check:
    """The board powered again after the cut: the bootloader's errors, no firmware started."""
    name = "powered again after the cut, no firmware (the bootloader on UART0)"
    if boot is None:
        return Check(name, False, "not powered again")
    if re.search(STARTED, boot):
        return Check(name, False, "a firmware started")
    telling = r"^E \(|invalid|[Ff]ailed|not bootable|No bootable|abort"
    errors = [line.strip() for line in boot.splitlines() if re.search(telling, line.strip())]
    return seen(name, " | ".join(list(dict.fromkeys(errors))[:6]) or None)


def cut_checks(out: pathlib.Path, log: Log, cut: bool) -> list[Check]:
    """The power cut: made, nothing starts after it."""
    if not cut:
        return [Check("the power cut", False, "not made")]
    tail = log.text[log.text.rfind("flasher: interrupts off") :]
    boot = out / "boot-after-cut.log"
    return [
        Log(tail).never("after the power cut, no start on the console", STARTED),
        powered_after_cut(boot.read_text(errors="replace") if boot.exists() else None),
    ]


def card_checks(card: bytes | None, record: bytes | None) -> list[Check]:
    """The card's file, a new release's; the record of the image kept, the one that ran before the
    last install."""
    text = (card or b"").decode(errors="replace").strip()
    try:
        kept = json.loads(record or b"")["version"]
    except (ValueError, KeyError, TypeError):
        kept = None
    detail = (record or b"").decode(errors="replace").replace("\n", " ")
    return [
        Check("the card's file", bool(text) and f"release {V1} " not in text, text),
        Check("update/previous.json", kept == V2, detail),
    ]


def update_checks(out: pathlib.Path, run: UpdateRun) -> list[Check]:
    """The run's checks, from what it left in `out`."""
    log = Log((out / "p4.log").read_text(errors="replace"))
    return [
        run.finished(),
        *log_checks(log, run.cut),
        *flash_reads(run.reads, (out / "p4.bin").read_bytes()),
        *factory_partition(out, run.cut),
        *card_checks(card_file(out, CARD_FILE), card_file(out, "update/previous.json")),
        *cut_checks(out, log, run.cut),
        *heap_marks(log),
    ]
