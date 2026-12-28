"""What every scenario checks in the firmware's log: the bring-up, a crash, the heap, the SHA
accelerator, the update thread's stack."""

import re

from harness.checks import Check, Log, seen

STEPS = 19
STEP = re.compile(r"bring-up (\d+)/19 ([^:]+): (.*)")
# The C6 module and Wi-Fi, Bluetooth LE: the steps that a run without the radio cannot make.
RADIO_STEPS = (18, 19)
LOCAL_PAGES = "emu: Web access, Wi-Fi setup and sign-in passed on"

HEAP = re.compile(
    r"\((\d+)\) femtochess::tasks: ([^:\n]+): (internal RAM|PSRAM) (\d+) KB free "
    r"\(lowest (\d+) KB, largest block (\d+) KB\)"
)

# A fault of the processor's, a panic of Rust's, an abort of C's.
CRASH = r"Guru Meditation|panicked at|abort\(\) was called|Stack protection fault"

# The stack `src/tasks.rs` gives the updates' thread.
UPDATE_STACK = 32 * 1024


def bring_up(log: Log, radio: bool) -> list[Check]:
    """The bring-up's checklist. A step made more than once (a restart) counts as it went last; one
    that was skipped was not made."""
    steps = {int(m.group(1)): (m.group(2), m.group(3)) for m in STEP.finditer(log.text)}
    checks = []
    for n in range(1, STEPS + 1):
        what, rest = steps.get(n, ("?", "not reached"))
        name, made = f"bring-up {n:2}, {what}", not rest.startswith(("FAILED", "skipped"))
        if not radio and n in RADIO_STEPS:
            checks.append(Check(name, True, f"not checked without the radio: {rest[:150]}"))
        else:
            checks.append(Check(name, n in steps and made, rest[:150]))
    return checks


def crash(log: Log) -> Check:
    return log.never("no crash", rf"[^\n]*(?:{CRASH})[^\n]*")


def threads(log: Log) -> Check:
    """Threads that end give their memory back: each kept 184 bytes of the internal RAM, some 7 KB
    for the 40 of the check. The others at work take and give back a little meanwhile."""
    name = "ended threads give their memory back"
    found = re.search(r"threads: \d+ ended \((\w+)\), (\d+) bytes[^\n]*", log.text)
    if not found:
        return seen(name, None)
    return Check(name, found.group(1) == "true" and int(found.group(2)) < 2000, found.group(0))


def heap_marks(log: Log) -> list[Check]:
    """The heap's reports: for the internal RAM and the PSRAM, the lowest free since the boot,
    the smallest largest block, and the last report."""
    marks = []
    for kind in ("PSRAM", "internal RAM"):
        reports = [
            (int(t), when, int(free), int(lowest), int(largest))
            for t, when, k, free, lowest, largest in HEAP.findall(log.text)
            if k == kind
        ]
        if not reports:
            marks.append(seen(f"heap: {kind}", None))
            continue
        lowest = min(reports, key=lambda r: r[3])
        block = min(reports, key=lambda r: r[4])
        last = reports[-1]
        marks.append(
            seen(
                f"heap: {kind}",
                f'lowest free since the boot {lowest[3]} KB (by "{lowest[1]}", '
                f'{lowest[0] / 1000:.0f} s); smallest largest block {block[4]} KB ("{block[1]}", '
                f'{block[0] / 1000:.0f} s); last report "{last[1]}" at {last[0] / 1000:.0f} s: '
                f"{last[2]} KB free, largest block {last[4]} KB",
            )
        )
    return marks


def update_stack(log: Log) -> Check:
    """The update thread's stack at its fullest, from the firmware's reports (bytes never used)."""
    marks = [int(n) for n in re.findall(r"stack of update: (\d+) bytes never used", log.text)]
    return seen(
        "the update thread's stack (32 KB, src/tasks.rs)",
        f"at most {UPDATE_STACK - min(marks)} bytes used ({min(marks)} never used)"
        if marks
        else None,
    )


def sha_checks(log: Log) -> list[Check]:
    """The SHA accelerator's known answers and times (`src/sha.rs`, #203: built with `emu` or
    `pie-check`), each download's hashing and the signatures' checks. esp-emu 1.6.0 runs the
    accelerator's SHA-512 too, though its documentation lists SHA-1, SHA-224 and SHA-256 only."""
    answers = log.found(r"sha: the accelerator's known answers: [^\n]*")
    hashed = re.findall(
        r"updates: (\S+): (\d+) bytes, their SHA-256 the release's \(hashed in ([^)]*)\)", log.text
    )
    checked = re.findall(
        r"(?:updates: a release|install: the manifest) signed by the \S+ key "
        r"\(checked in ([^)]*)\)",
        log.text,
    )
    images = re.findall(
        r"install: (\S+) read into PSRAM, (\d+) bytes, in (\S+) \(its SHA-256 in ([^)]*)\)",
        log.text,
    )
    checks = [
        Check(
            "the SHA accelerator's known answers (src/sha.rs)",
            answers is not None and "WRONG" not in answers,
            answers or "",
        ),
        log.says(
            "the updates' SHA-512",
            r"sha: (?:the updates' SHA-256 and SHA-512 on the accelerator|"
            r"the accelerator's SHA-512 gives wrong answers under this emulator[^\n]*)",
        ),
        log.says(
            "SHA-256 timed, 64 KiB reads",
            r"sha: SHA-256 of 4 MiB in PSRAM as the install mode[^\n]*the same digest[^\n]*",
        ),
        log.says(
            "SHA-256 timed, 16 KiB reads",
            r"sha: SHA-256 of 4 MiB in PSRAM as a download[^\n]*the same digest[^\n]*",
        ),
        log.says("Ed25519 timed", r"sha: one Ed25519 check[^\n]*"),
        seen(
            "the downloads hashed",
            "; ".join(f"{path}: {size} bytes in {took}" for path, size, took in hashed) or None,
        ),
        seen("the signatures checked", ", ".join(checked) or None),
        seen(
            "the install mode's images read and hashed",
            "; ".join(
                f"{path}: {size} bytes read in {read}, hashed in {took}"
                for path, size, read, took in images
            )
            or None,
        ),
    ]
    seeded = log.found(r"updates: no record on the card; its files hold [^\n]*")
    if seeded:
        checks.append(seen("a card without a record, its files hashed", seeded))
    return checks
