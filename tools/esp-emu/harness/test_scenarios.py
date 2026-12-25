"""The scenarios' users, driven by log lines, with a clock and a control channel of the tests'."""

from collections.abc import Iterator
from typing import cast

import pytest

from harness import user
from harness.checks import Log
from harness.game import Game, Player
from harness.network import WIRED, network_checks
from harness.play import Radio
from harness.processes import Process, improv_join
from harness.tutor import TutorGame


class Wire:
    """A process that keeps what it is sent."""

    def __init__(self) -> None:
        self.sent: list[str | bytes] = []

    def send(self, data: str | bytes) -> None:
        self.sent.append(data)


class Clock:
    """The PC's time, and the emulated time that follows it."""

    def __init__(self) -> None:
        self.now = 1000.0

    def monotonic(self) -> float:
        return self.now


@pytest.fixture
def clock(monkeypatch: pytest.MonkeyPatch) -> Iterator[Clock]:
    clock = Clock()
    monkeypatch.setattr(user, "time", clock)
    monkeypatch.setattr(user, "emulated_ms", lambda _: int(clock.now * 1000))
    monkeypatch.setattr(user, "control", lambda _, command: f"ok {command}")
    yield clock


def wait(player: Player, clock: Clock, seconds: float) -> None:
    clock.now += seconds
    player.tick()


def play(kind: type[Player]) -> tuple[Player, Wire]:
    board = Wire()
    player = kind(cast(Process, Wire()), cast(Process, board), 0, False)
    return player, board


MOVE = "game: the engine plays {} ({}), to be played on the board"


def test_the_game_takes_its_second_move_back_then_ends(clock: Clock) -> None:
    player, board = play(Game)
    by_engine = "game: e5 (e7e5) on the board, by the engine"
    for line in (
        MOVE.format("e5", "e7e5"),
        by_engine,
        MOVE.format("d5", "d7d5"),
        "game: 1 move(s) taken back",
        MOVE.format("Nc6", "b8c6"),
        by_engine,
        "game: over, Draw",
    ):
        player.line(line)
    moves = ["move e7e5\n", "move d2d4\n", "back\n", "move g1f3\n", "move b8c6\n"]
    assert board.sent[:5] == moves
    assert str(board.sent[5]).startswith("setup ")
    assert player.finished().passed


def test_a_step_that_never_comes_ends_the_run_as_failed(clock: Clock) -> None:
    player, _ = play(TutorGame)
    wait(player, clock, 5000)
    assert not player.done, "the boot is bounded by the run's own limit"
    player.line("femtochess: the first screen drawn in 5ms")
    wait(player, clock, 10)
    wait(player, clock, user.STEP_WAIT)
    assert player.done
    assert not player.finished().passed
    assert player.finished().detail == "step ruy: nothing after 900 s"


def test_a_run_stopped_on_its_way_is_not_finished(clock: Clock) -> None:
    player, _ = play(TutorGame)
    assert not player.finished().passed
    assert player.finished().detail == "stopped at step boot"


def test_the_phone_waits_for_the_game_and_for_wifi(clock: Clock) -> None:
    player, _ = play(Game)
    phone = Wire()
    radio = Radio(cast(Process, phone))
    player.line("game: over, Draw")
    radio.tick(player)
    assert phone.sent == [], "Wi-Fi's checks first"
    radio.line("p4", "emu: mDNS: asked")
    radio.tick(player)
    radio.tick(player)
    assert phone.sent == ["go\n"]
    radio.line("ble", "pegasus-central: board dump of 64 squares")
    assert not radio.done()
    radio.line("ble", "pegasus-central: done")
    assert radio.done()
    assert radio.dump
    assert Radio(None).done(), "a run without the radio waits for nothing"


def test_the_network_shows_each_of_its_lines() -> None:
    log = "\n".join(WIRED)
    assert all(check.passed for check in network_checks(Log(log), radio=False))
    without_time = Log(log.replace("clock: set", "clock: not set"))
    failed = [check.name for check in network_checks(without_time, radio=False) if not check.passed]
    assert failed == ["clock: set from the network"]
    wired_station = Log(log + "\nwifi: address 10.0.3.2\n")
    names = [c.name for c in network_checks(wired_station, radio=True) if not c.passed]
    assert "no wired lease on the station" in names


def test_improvs_packet_has_its_length_and_its_sum() -> None:
    packet = improv_join("Net", "secret12").strip(b"\n")
    assert packet.startswith(b"IMPROV\x01\x03")
    assert packet[8] == len(packet) - 10
    assert packet[-1] == sum(packet[:-1]) & 0xFF
