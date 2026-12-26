"""The verdict of a run and the command's status."""

import pathlib

import pytest

from harness import command
from harness.checks import Check, Log, conclude, passed, summary

LOG = Log("""\
rst:0x1 (POWERON)
I (768) femtochess: FemtoChess 0.2.3 on the CoreP4X
I (8000) femtochess_app: game: a new game
W (9000) femtochess_app: game: a new game
""")

GOOD, BAD = Check("a", True, "seen"), Check("b", False)


def test_the_log_gives_a_line_and_its_emulated_time() -> None:
    assert LOG.found(r"game: [^\n]*") == "game: a new game"
    assert LOG.time(r"game: a new game") == 8000
    assert LOG.time(r"game: a new game", LOG.text.index("W (")) == 9000
    assert LOG.time("POWERON") is None, "the ROM's lines have no time"
    assert LOG.found("game: over") is None
    assert LOG.time("game: over") is None


def test_a_check_passes_on_what_the_log_says_or_never_says() -> None:
    assert LOG.says("started", r"FemtoChess \S+") == Check("started", True, "FemtoChess 0.2.3")
    assert not LOG.says("over", "game: over").passed
    assert LOG.never("over", "game: over").passed
    assert LOG.never("new", "game: a new game") == Check("new", False, "game: a new game")


def test_one_failed_check_fails_the_run() -> None:
    assert passed([GOOD])
    assert not passed([GOOD, BAD])
    assert not passed([]), "nothing checked is nothing passed"


def test_the_summary_is_written_from_the_checks(tmp_path: pathlib.Path) -> None:
    assert summary([GOOD, BAD], ["tapped Play"]) == (
        "ok  a: seen\nNO  b: -\n\nevents: tapped Play\n\nFAILED: 1 of 2 checks: b\n"
    )
    assert summary([], []).endswith("FAILED: nothing was checked\n")
    assert conclude(tmp_path, [GOOD], [])
    assert (tmp_path / "summary.txt").read_text().endswith("passed: 1 checks\n")
    assert not conclude(tmp_path, [GOOD, BAD], [])


@pytest.mark.parametrize("scenario", command.SECONDS)
@pytest.mark.parametrize("passes", [True, False])
def test_the_commands_status_is_the_runs(
    scenario: str, passes: bool, tmp_path: pathlib.Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    for run in ("play", "crash_main", "ethernet", "update_main", "release_main"):
        monkeypatch.setattr(command, run, lambda *_: passes)
    out = str(tmp_path / "run")
    options = ["run.py", "--esp-emu", "/bin/sh", "--scenario", scenario, "--out", out]
    monkeypatch.setattr("sys.argv", options)
    monkeypatch.setattr("signal.signal", lambda *_: None)
    assert command.main(None) == (0 if passes else 1)
