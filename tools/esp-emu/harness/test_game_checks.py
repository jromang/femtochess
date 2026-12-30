"""The checks of the runs with an e-board, on logs written by hand."""

import pathlib

import pytest

from harness.checks import Check, Log
from harness.game_checks import (
    Played,
    game_checks,
    maia_kept,
    opponent_checks,
    pie_checks,
    radio_checks,
    short_checks,
    start_checks,
    tutor_checks,
)
from harness.vintage import AFTER_E4


def failed(checks: list[Check]) -> list[str]:
    return [check.name for check in checks if not check.passed]


START = """\
I (90) femtochess::emu: threads: 40 ended (true), 0 bytes of internal RAM not given back
I (1188) femtochess::assets: Zstd assets: 1 -> 5 bytes in 417 ms
I (1198) femtochess: Maia's int8 kernels on the PIE installed (#155)
I (1198) femtochess: Gaia's P4-B kernels on the PIE installed (#83)
I (8000) femtochess::start: the application started in 8.0s, its engine built in 4.9s
I (8020) usb: attached: address 1, full speed, 04d8:000a
I (8070) femtochess::usb: e-board: USB e-board opened: 04d8:000a at address 1; CDC-ACM: line 9600 8N1 done, DTR on, RTS on done, read back 9600 8N1
I (8100) femtochess_app: board: connected, "FemtoChess emulated board"
I (9000) femtochess::touch: touch: its interrupt works (GPIO 1)
"""


def test_the_start_needs_each_of_its_lines() -> None:
    assert failed(start_checks(Log(START))) == []
    assert failed(start_checks(Log(START.replace("04d8:000a", "303a:4001")))) == [
        "USB enumeration",
        "CDC-ACM serial port",
    ]
    assert failed(start_checks(Log(START.replace("8N1 done", "8N1 FAILED")))) == [
        "CDC-ACM serial port"
    ]
    no_board = START.replace("board: connected", "board: searched")
    assert failed(start_checks(Log(no_board))) == ["the e-board on USB"]
    assert failed(start_checks(Log(START.replace("read back 9600", "read back 4800")))) == [
        "CDC-ACM serial port"
    ]
    assert failed(start_checks(Log(START + "e-board: CDC-ACM: a USB transfer failed"))) == [
        "USB transfers"
    ]
    assert failed(start_checks(Log(START.replace("Zstd", "DEFLATE")))) == [
        "resources restored and CRC verified"
    ]


SHORT = """\
I (11000) femtochess_app: game: a new game
I (12000) femtochess_app: game: e4 (e2e4) on the board, by the player
I (12500) femtochess_app: game: the engine plays e5 (e7e5), to be played on the board
"""


def test_the_game_needs_the_draw_declared_on_the_board() -> None:
    game = SHORT + "game: 1 move(s) taken back\ngame: over, "
    assert failed(game_checks(Log(game + "Draw"))) == []
    assert failed(game_checks(Log(game + "WhiteWins"))) == ["game: over"]


def frames(out: pathlib.Path, *times: int) -> None:
    (out / "frames").mkdir()
    for n, ms in enumerate(times):
        (out / "frames" / f"frame-{n:04d}-{ms:08d}ms.png").write_bytes(b"png")


def test_the_short_run_shows_a_move_and_its_screen(tmp_path: pathlib.Path) -> None:
    frames(tmp_path, 11990, 12040, 13000)
    checks = short_checks(tmp_path, Log(SHORT))
    assert failed(checks) == []
    assert checks[-1].detail == "tutor-frames/move.png (frame-0001-00012040ms.png)"


def test_the_short_run_fails_without_the_move_or_its_screen(tmp_path: pathlib.Path) -> None:
    frames(tmp_path, 11990)
    screen = "the move on the screen, its frame"
    assert failed(short_checks(tmp_path, Log(SHORT))) == [screen]
    unmoved = SHORT.replace("by the player", "by the engine")
    assert failed(short_checks(tmp_path, Log(unmoved))) == ["game: the player's move", screen]


PIE = """\
PIE check: all equal (1123 cases, 347926 values, in 3s)
PIE check: Maia on rnbqkbnr/8 w: all 4355 logits equal; Rust 3467 ms, board 291 ms
PIE check: passed: Maia in int8 runs the board's kernels (installed)
PIE check: Gaia's kernels: all equal (1570 cases, 95920 values, in 1s)
PIE check: Gaia's evaluations: all 9928 equal (within two moves of 4 positions); 5801 cycles
PIE check: Gaia to depth 8 on 8/8 w: e2e4, 100 nodes, both
PIE check: Gaia's searches: 56829 nodes; cycles a node: Rust 32911, board 6825
PIE check: passed: Gaia's P4-B runs the board's kernels (installed)
"""


def test_a_different_kernel_fails_the_pie_check() -> None:
    assert failed(pie_checks(Log(PIE), Played("game"))) == []
    kernels = PIE.replace("all equal (1123", "DIFFERENT, first in gemm (1123")
    assert failed(pie_checks(Log(kernels), Played("game"))) == [
        "PIE check: no difference",
        "PIE check",
    ]
    search = PIE.replace("e2e4, 100 nodes, both", "DIFFERENT: Rust e2e4, board d2d4")
    assert failed(pie_checks(Log(search), Played("game"))) == ["PIE check: no difference"]


def replies(*moves: str) -> str:
    return "".join(
        f"game: the engine plays x ({move}), to be played on the board\n" for move in moves
    )


def test_a_vintage_machine_plays_its_reference_game() -> None:
    log = "vintage programs: none, mm6\nH8 JIT: linked 100 bytes in PSRAM\n"
    played = Played("game", vintage="mm6", na3=True)
    good = Log(log + replies("e7e6", "d7d5", "d7d5"))
    assert failed(opponent_checks(good, played)) == []
    other = opponent_checks(Log(log + replies("e7e6", "d7d5", "a7a6")), played)
    assert [c for c in other if not c.passed] == [
        Check("mm6 replies", False, "e7e6 d7d5 a7a6, expected e7e6 d7d5 d7d5")
    ]
    # Another first move has no reference game, but for one machine.
    assert "mm6 replies" not in [
        c.name for c in opponent_checks(good, Played("game", vintage="mm6"))
    ]


def test_the_vintage_machines_that_install_an_sram_loop() -> None:
    def names(machine: str) -> list[str]:
        return [c.name for c in opponent_checks(Log(""), Played("game", vintage=machine))]

    assert names("feagv7") == ["Vintage feagv7", "68k JIT", "68k linked code"]
    assert names("fdes2325") == ["Vintage fdes2325", "68k linked code"]
    assert names("feagv5") == ["Vintage feagv5"]


def test_dos_requires_native_code_only_on_the_386() -> None:
    def missing(machine: str, publication: str = "") -> int:
        log = Log(f"vintage programs: none, {machine}\n{publication}" + replies(*AFTER_E4[machine]))
        return len(failed(opponent_checks(log, Played("game", vintage=machine))))

    for machine in ("genius1", "comet"):
        assert missing(machine) == 1
        assert missing(machine, "386 JIT: linked 1024 bytes in PSRAM\n") == 0
    assert missing("psion213") == 0


def test_the_opponent_is_maia_unless_said_otherwise() -> None:
    log = Log("Maia's network in int8 (blocks)\n")
    assert failed(opponent_checks(log, Played("game"))) == []
    assert failed(opponent_checks(log, Played("game", int8=False))) == ["Maia quantized while read"]


MAIA = "Maia's network in int8 (blocks)\n"
GAIA = "engine: Gaia, in 16.1ms\n"


@pytest.mark.parametrize(
    ("log", "kept"),
    [
        (MAIA + GAIA, True),
        # The tutor's own Maia, beside Gaia, is another reading.
        (MAIA + GAIA + MAIA, True),
        (MAIA + MAIA + GAIA, False),
        (MAIA + "engine: Maia 1500 put away for the analysing Gaia\n" + GAIA, False),
        (GAIA, False),
        # A run that never reached Gaia.
        (MAIA, True),
    ],
)
def test_maia_is_read_once(log: str, kept: bool) -> None:
    assert maia_kept(Log(log)).passed == kept


def test_a_share_counts_against_gaia_only_after_gaia(tmp_path: pathlib.Path) -> None:
    share = "I (5) tutor: 1. Bb5: 1% of players at 1500 play it (from Maia)\n"
    name = "a share from Maia against Gaia"
    assert name in failed(tutor_checks(tmp_path, Log(share + GAIA)))
    assert name not in failed(tutor_checks(tmp_path, Log(GAIA + share)))
    assert name in failed(tutor_checks(tmp_path, Log(share))), "no Gaia at all"


RADIO = """\
wifi: joined "FemtoEmu" on channel 1
clock: set from the network's time, 2026-12-25
emu: FemtoChess Web, its page: HTTP/1.1 200 OK
emu: FemtoChess Web, a pairing: HTTP/1.1 200 OK
emu: Web access, Wi-Fi setup and sign-in passed on 10.0.2.2
emu: HTTPS GET https://example.com/: 200 in 1.2s, 1256 bytes (whole), title "Example Domain"
emu: mDNS: _femtochess-uci._tcp asked for 3s: 0 found
advertising as "PCS-REVII-081500" (the Pegasus emulation)
a phone connected (1)
"""


def test_the_network_must_answer_well() -> None:
    assert failed(radio_checks(Log(RADIO), "board dump received")) == []
    incomplete = RADIO.replace("sign-in passed", "sign-in failed")
    assert failed(radio_checks(Log(incomplete), "read")) == ["Local pages"]
    refused = RADIO.replace(": 200 in", ": 503 in")
    assert failed(radio_checks(Log(refused), None)) == ["HTTPS", "BLE: phone's board dump"]
    broken = RADIO.replace(": 200 in 1.2s", " FAILED: no route")
    assert failed(radio_checks(Log(broken), "read")) == ["HTTPS"]
