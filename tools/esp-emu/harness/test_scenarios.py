"""The scenarios' users, driven by log lines, with a clock and a control channel of the tests'."""

import queue
from collections.abc import Iterator
from pathlib import Path
from typing import cast
from unittest.mock import patch

import pytest

from harness import play as run
from harness import user
from harness.checks import Log
from harness.command import options
from harness.game import Game, Player, ShortGame
from harness.game_checks import USB_ID, replug_check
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


@pytest.mark.parametrize("pie", [False, True])
def test_short_card_includes_models_only_for_pie_checks(tmp_path: Path, pie: bool) -> None:
    flags = ["--scenario", "short", "--chessnut"]
    if pie:
        flags.append("--pie-check")
    with patch("harness.play.subprocess.run") as prepare:
        run.make_card(options(None).parse_args(flags), tmp_path)
    assert ("--bare" in prepare.call_args.args[0]) is not pie


def test_the_short_run_ends_with_the_engines_answer(clock: Clock) -> None:
    player, board = play(ShortGame)
    player.line("femtochess::start: the first screen drawn in 5ms")
    wait(player, clock, 2)
    assert board.sent == ["start\n"], "the game's screen is not there yet"
    wait(player, clock, 2)
    assert board.sent == ["start\n", "move e2e4\n"]
    assert not player.finished().passed
    player.line(MOVE.format("e5", "e7e5"))
    assert player.finished().passed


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
    moves = ["start\n", "move e7e5\n", "move d2d4\n", "back\n", "move g1f3\n", "move b8c6\n"]
    assert board.sent[:6] == moves
    assert str(board.sent[6]).startswith("setup ")
    assert player.finished().passed


def test_replug_waits_for_the_restored_link(clock: Clock) -> None:
    player, board = play(Game)
    assert isinstance(player, Game)
    port = Wire()
    player.port = cast(Process, port)
    player.line(MOVE.format("e5", "e7e5"))
    events = [
        "game: e5 (e7e5) on the board, by the engine",
        "USB e-board unplugged",
        "board lost: board disconnected",
        f"attached: address 2, full speed, {USB_ID}",
        f"USB e-board opened: {USB_ID}",
        "board: connected,",
        "board: its pieces rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR",
        "game: the board's link back",
        "game: d4 (d2d4) on the board, by the player",
        "game: over, Draw",
    ]
    for line in events[:7]:
        player.line(line)
    assert port.sent == ["unplug\n", "plug\n"]
    assert board.sent[-1] == "move e7e5\n"
    player.line(events[7])
    assert board.sent[-1] == "move d2d4\n"
    assert replug_check(Log("\n".join(events))).passed
    teardown = "usb_host_device_free_all returned ESP_ERR_INVALID_STATE"
    assert not replug_check(Log("\n".join([*events[:2], teardown, *events[2:]]))).passed
    for i in range(len(events)):
        assert not replug_check(Log("\n".join(events[:i] + events[i + 1 :]))).passed


def test_tutor_selects_the_second_opponent_and_plays_white(
    clock: Clock, monkeypatch: pytest.MonkeyPatch
) -> None:
    taps: list[tuple[int, int]] = []
    player, _ = play(TutorGame)
    monkeypatch.setattr(player, "tap", lambda xy, what: taps.append(xy))
    player.to("after-hint")
    player.line("game: d6 (d7d6) on the board, by the engine")
    wait(player, clock, 13)
    # Hit regions in the reference image screens/en/new-game-gaia.png.
    _, opponent, colour, start = taps
    assert 124 < opponent[0] < 222 and 80 < opponent[1] < 160
    assert 16 < colour[0] < 96 and 300 < colour[1] < 380
    assert start[1] > 392


def test_a_step_that_never_comes_ends_the_run_as_failed(clock: Clock) -> None:
    player, _ = play(TutorGame)
    wait(player, clock, 5000)
    assert not player.done, "the boot is bounded by the run's own limit"
    player.line("femtochess::start: the first screen drawn in 5ms")
    wait(player, clock, 10)
    wait(player, clock, user.STEP_WAIT)
    assert player.done
    assert not player.finished().passed
    assert player.finished().detail == "step ruy: nothing after 900 s"


def test_the_networks_checks_may_end_before_the_first_screen(clock: Clock) -> None:
    checked = "emu: mDNS: _femtochess-uci._tcp asked for 3s: 0 found"
    drawn = "femtochess::start: the first screen drawn in 5ms"
    for lines in ((checked, drawn), (drawn, checked)):
        player = TutorGame(cast(Process, Wire()), cast(Process, Wire()), 0, True)
        for line in lines:
            assert player.step != "ruy"
            player.line(line)
        assert player.step == "ruy"


def test_a_run_stopped_on_its_way_is_not_finished(clock: Clock) -> None:
    player, _ = play(TutorGame)
    assert not player.finished().passed
    assert player.finished().detail == "stopped at step boot"


def test_the_phone_waits_for_the_game_and_for_wifi(clock: Clock) -> None:
    player, _ = play(ShortGame)
    phone = Wire()
    radio = Radio(cast(Process, phone))
    player.line(MOVE.format("e5", "e7e5"))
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


class Ticking(Clock):
    """A clock on which each look takes a second."""

    def monotonic(self) -> float:
        self.now += 1
        return self.now


@pytest.fixture
def ticking(clock: Clock, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(run, "time", Ticking())
    monkeypatch.setattr(run, "next_line", lambda lines: lines.pop(0) if lines else (None, None))


def test_a_crash_ends_the_run_as_failed(ticking: None) -> None:
    player, _ = play(ShortGame)
    lines = [("p4", "Guru Meditation Error: Core  0 panic'ed"), ("p4", MOVE.format("e5", "e7e5"))]
    run.follow(cast(queue.Queue, lines), player, Radio(None), 5000)
    assert not player.finished().passed
    assert player.finished().detail.startswith("the firmware crashed: Guru")


def test_an_emulator_that_ends_leaves_the_run_unfinished(ticking: None) -> None:
    player, _ = play(ShortGame)
    run.follow(cast(queue.Queue, [("p4", "boot"), ("p4", None)]), player, Radio(None), 5000)
    assert player.finished().detail == "stopped at step boot"


def test_a_run_past_its_time_is_not_finished(ticking: None) -> None:
    player, _ = play(ShortGame)
    run.follow(cast(queue.Queue, []), player, Radio(None), 1100)
    assert not player.finished().passed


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


def test_air_requires_lights_after_e4() -> None:
    from harness.checks import passed
    from harness.game_checks import air_checks

    start = "output 0221 210100\nposition start\n"
    off = "output 020a 0a080000000000000000\n"
    reply = "output 020a 0a080010100000000000\n"
    move = "position e4\n"
    assert passed(air_checks(Log(start + off + move + reply)))
    assert not passed(air_checks(Log(start + reply + move + off)))
    assert not passed(air_checks(Log(start + move + off)))
