"""No PC firmware or DOS binaries required."""

import csv
import io
from pathlib import Path

import pytest
from vintage.pcbench import detect, pc, profiles, report


def board(*names: str) -> bytes:
    data = bytearray(96 * 96 * 4)
    for square in names:
        for index in detect.INDICES[square]:
            data[4 * index] = 255
    return bytes(data)


def test_openings() -> None:
    for move in profiles.MOVES:
        for response in detect.REPLIES:
            frame = board(move[:2], move[2:], response[:2], response[2:])
            assert detect.reply(board(), frame, move, "comet") == response


@pytest.mark.parametrize(
    "squares",
    [
        (),
        ("b1", "a3"),
        ("b1", "a3", "d7", "e5"),
        ("b1", "a3", "g8", "h5"),
        ("b1", "a3", "d7", "d5", "f7"),
        ("a3", "d7", "d5"),
        ("e2", "e4", "d7", "d5"),
    ],
)
def test_incomplete_or_ambiguous_frames(squares: tuple[str, ...]) -> None:
    assert detect.reply(board(), board(*squares), "b1a3", "comet") is None


def test_colossus_cursor() -> None:
    frame = board("b1", "a3", "d7", "d5", "e4")
    assert detect.reply(board(), frame, "b1a3", "colossus") == "d7d5"
    assert detect.reply(board(), frame, "b1a3", "comet") is None


def test_profiles() -> None:
    assert set(profiles.controls()) <= profiles.BOARDS.keys()
    assert len(set(detect.REPLIES)) == 20
    for game, (x, y, w, h) in profiles.BOARDS.items():
        assert 0 <= x < x + w <= 800
        assert 0 <= y < y + h <= 600
        for move in profiles.MOVES:
            keys = profiles.START.get(game, "") + " " + profiles.move_keys(game, move)
            assert isinstance(list(profiles.codes(keys))[-1], list)
    assert list(profiles.codes("e2e4")) == [[18], [3], [18], [5]]


def test_repeat_summary() -> None:
    rows = [
        dict(
            game="comet",
            trial=str(i),
            status="observed",
            reply="g8f6",
            response_ms=str(t),
            indicator_to_reply_ms=str(t - 10),
        )
        for i, t in enumerate([20, 110, 30], 1)
    ]
    assert report.summarise(rows) == dict(
        trials=3, status="observed", reply="g8f6", response_ms=30, indicator_to_reply_ms=20
    )
    rows[0]["reply"] = "e7e5"
    assert report.summarise(rows)["status"] == "varied"
    rows[0]["status"] = "unresolved"
    assert report.summarise(rows) == {"status": "partial", "trials": 3}
    with pytest.raises(ValueError):
        report.summarise(rows[1:])


def test_mixed_archives() -> None:
    raw = io.StringIO("game,move,cpu,sha256\ncomet,e2e4,386,a\ncomet,e2e4,486,b\n")
    with pytest.raises(ValueError):
        report.report(raw, io.StringIO())


def test_reference_matrix() -> None:
    with Path(__file__).with_name("results.csv").open(newline="") as src:
        rows = list(csv.DictReader(src))
    expected = {(g, m, c) for g in profiles.BOARDS for m in profiles.MOVES for c in pc.CPUS}
    assert {(r["game"], r["move"], r["cpu"]) for r in rows} == expected
    assert len(rows) == len(expected)
    for row in rows:
        assert row["group"] == ("control" if row["game"] in profiles.controls() else "candidate")
        if row["status"] == "observed":
            assert row["reply"] in detect.REPLIES
            assert int(row["response_ms"]) > 0
            if row["game"] in detect.MARKERS:
                assert int(row["trials"]) >= 3
                assert 0 < int(row["indicator_to_reply_ms"]) < int(row["response_ms"])
        else:
            assert not row["response_ms"] and not row["indicator_to_reply_ms"]
