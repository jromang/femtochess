"""The updates' summary."""

import hashlib
import os
import pathlib
import re
import subprocess

from harness.measures import heap_marks
from harness.update_run import BELOW_FACTORY, CARD_FILE, FACTORY, VERSIONS, UpdateRun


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
