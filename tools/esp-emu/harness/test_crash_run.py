"""The checks of the crashes' run, on short logs."""

from harness.checks import Check, Log
from harness.crash_run import content_checks, freeze_checks, panic_checks

START = "I (100) femtochess: FemtoChess 0.3.0 on the CoreP4X\n"
WRITTEN = "I (3000) femtochess::crash: crash: written to logs/crash.txt\n"
CONFIRMED = "I (40000) femtochess_app: updates: firmware 0.3.0 confirmed\n"


def failed(checks: list[Check]) -> list[str]:
    return [check.name for check in checks if not check.passed]


def test_a_panic_told_at_the_next_start() -> None:
    message = "message: on purpose: a panic asked for"
    told = f"W (2900) crash: {message}\nW (2900) crash: place: src/fault.rs:9:5\n"
    log = START + START + told + WRITTEN + CONFIRMED
    assert failed(panic_checks(Log(log), f"{message}\n".encode())) == []
    assert "a panic: logs/crash.txt" in failed(panic_checks(Log(log), None))
    assert "a panic: the next start holds" in failed(panic_checks(Log(START + log), b""))


def test_a_card_left_out_at_the_third_start() -> None:
    message = "message: on purpose: this card's content crashes the application"
    told = f"W (2900) crash: {message}\n" + WRITTEN
    left_out = "W (3100) femtochess_app: the card's content left out: the starts crashed\n"
    log = START + START + told + START + told + left_out + CONFIRMED
    assert failed(content_checks(Log(log), message.encode())) == []
    rescued = log.replace(left_out, "I (9000) flasher: the point of no return\n")
    assert failed(content_checks(Log(rescued), message.encode())) == [
        "a card that crashes: no rescue",
        "a card that crashes: the starts",
    ]


def test_a_frozen_interface_reset_in_time() -> None:
    kind = "kind: a watchdog's reset: nothing answered any more"
    told = f"W (2900) crash: {kind}\n" + WRITTEN + CONFIRMED

    def log(barked: int) -> Log:
        bark = f"E ({barked}) task_wdt: Task watchdog got triggered.\n"
        stop = "I (20000) femtochess::fault: fault: the interface's thread stops here\n"
        return Log(START + stop + bark + START + told)

    assert failed(freeze_checks(log(65000), kind.encode())) == []
    assert failed(freeze_checks(log(95000), kind.encode())) == [
        "a frozen interface: a reset within 45 s"
    ]
