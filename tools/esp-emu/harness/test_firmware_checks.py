"""The checks that every scenario makes of the firmware's log."""

import pytest

from harness.checks import Check, Log
from harness.firmware_checks import (
    bring_up,
    crash,
    heap_marks,
    sha_checks,
    threads,
    update_stack,
)


def steps(**changed: str) -> Log:
    """The bring-up's 19 steps, some `changed` (`s18="FAILED: …"`; an empty one is not reached)."""
    found = {n: changed.get(f"s{n}", "fine") for n in range(1, 20)}
    return Log(
        "\n".join(f"I ({n}) board: bring-up {n}/19 part {n}: {t}" for n, t in found.items() if t)
    )


def failed(checks: list[Check]) -> list[str]:
    return [check.name for check in checks if not check.passed]


def test_every_step_of_the_bring_up_must_pass() -> None:
    assert failed(bring_up(steps(), radio=True)) == []
    broken = steps(s4="FAILED: no answer", s6="skipped (no power management chip)", s19="")
    assert failed(bring_up(broken, radio=True)) == [
        "bring-up  4, part 4",
        "bring-up  6, part 6",
        "bring-up 19, ?",
    ]


def test_the_radios_steps_are_not_asked_of_a_run_without_it() -> None:
    log = steps(s18="FAILED: no answer from the module", s19="skipped (no link)")
    assert failed(bring_up(log, radio=False)) == []
    assert len(failed(bring_up(log, radio=True))) == 2


def test_a_restarted_board_counts_as_it_went_last() -> None:
    log = Log(steps(s11="FAILED: no card").text + "\n" + steps().text)
    assert failed(bring_up(log, radio=True)) == []


@pytest.mark.parametrize(
    "line",
    [
        "Guru Meditation Error: Core  0 panic'ed (Load access fault).",
        "thread 'app' panicked at src/main.rs:1:1:",
        "abort() was called at PC 0x4ff0 on core 0",
    ],
)
def test_a_crash_is_told_from_a_quiet_log(line: str) -> None:
    assert crash(Log("I (1) boot: fine")).passed
    assert crash(Log(f"I (1) boot: fine\n{line}\n")) == Check("no crash", False, line)


def test_threads_that_keep_their_memory() -> None:
    line = "threads: 40 ended ({}), {} bytes of internal RAM not given back"
    assert threads(Log(line.format("true", 0))).passed
    assert not threads(Log(line.format("true", 7360))).passed
    assert not threads(Log(line.format("false", 0))).passed
    assert not threads(Log("")).passed


def test_the_heaps_lowest_marks() -> None:
    log = Log("""\
I (800) femtochess::tasks: boot: PSRAM 25381 KB free (lowest 25381 KB, largest block 25088 KB)
I (39000) femtochess::tasks: running: PSRAM 3174 KB free (lowest 2419 KB, largest block 2944 KB)
I (79000) femtochess::tasks: end: PSRAM 3201 KB free (lowest 2419 KB, largest block 1952 KB)
""")
    psram, internal = heap_marks(log)
    assert psram.passed
    assert 'lowest free since the boot 2419 KB (by "running", 39 s)' in psram.detail
    assert 'smallest largest block 1952 KB ("end", 79 s)' in psram.detail
    assert not internal.passed, "never reported"


def test_the_update_threads_stack_at_its_fullest() -> None:
    line = "I (1) femtochess::tasks: x: stack of update: {} bytes never used\n"
    check = update_stack(Log(line.format(26316) + line.format(20000)))
    assert check.passed
    assert check.detail == "at most 12768 bytes used (20000 never used)"
    assert not update_stack(Log("")).passed


SHA = """\
sha: the accelerator's known answers: 12 of 12 right (SHA-256: ok, SHA-512 and Ed25519: ok), in 43ms
sha: the updates' SHA-256 and SHA-512 on the accelerator
sha: SHA-256 of 4 MiB in PSRAM as the install mode reads it: sha2 412ms, the same digest
sha: SHA-256 of 4 MiB in PSRAM as a download comes: sha2 412ms, the same digest
sha: one Ed25519 check of 62 bytes: 8ms
updates: a release signed by the Test key (checked in 8ms)
updates: update/femtochess.bin: 14 bytes, their SHA-256 the release's (hashed in 50ms)
install: update/femtochess.bin read into PSRAM, 14 bytes, in 10s (its SHA-256 in 21ms); SHA-256 ab
"""


def test_the_accelerators_hashes() -> None:
    assert failed(sha_checks(Log(SHA))) == []
    wrong = SHA.replace("SHA-256: ok", "SHA-256: WRONG")
    assert failed(sha_checks(Log(wrong))) == ["the SHA accelerator's known answers (src/sha.rs)"]
    differ = SHA.replace("the same digest", "DIGESTS DIFFER", 1)
    assert failed(sha_checks(Log(differ))) == ["SHA-256 timed, 64 KiB reads"]
