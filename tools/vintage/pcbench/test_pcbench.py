"""No PC firmware or DOS binaries required."""

import csv
import io
from pathlib import Path

import pytest
from vintage.pcbench import bench, corep4x, detect, pc, profiles, report


def physical_run(wall: int, guest: int = 800) -> str:
    return f"""BOARDTEST BEGIN comet b1a3
BOARDTEST PHASE boot 100 200
BOARDTEST PHASE input 0 170
BOARDTEST PHASE search {guest} {wall}
BOARDTEST END comet b1a3 g8f6 {370 + wall}
"""


def test_board_report_separates_startup_and_retains_unmeasured_cases() -> None:
    source = io.StringIO(
        "game,move,cpu,status,reply,response_ms,indicator_to_reply_ms\n"
        "comet,b1a3,386,observed,g8f6,500,250\n"
        "mcp8,e2e4,386,unresolved,,,\n"
    )
    replay = "BOARDTEST LINE comet 1 a2a3\nBOARDTEST PHASE search 8 7\nBOARDTEST REPLY d7d5\n"
    log = replay.join(physical_run(wall) for wall in (300, 500, 301))
    out = io.StringIO()
    corep4x.report(source, corep4x.runs(io.StringIO(log)), out)
    measured, missing = csv.DictReader(out.getvalue().splitlines())
    assert measured["search_us"] == "301" and measured["386_ms"] == "250"
    assert measured["boot_us"] == "200" and measured["input_us"] == "170"
    assert measured["trials"] == "3" and measured["dx2_status"] == "missing"
    assert missing["status"] == "missing" and missing["386_status"] == "unresolved"
    assert not missing["search_us"]


def test_board_work_must_be_stable_even_with_the_same_reply() -> None:
    log = physical_run(301) + physical_run(300, guest=790)
    result = corep4x.summarise(list(corep4x.runs(io.StringIO(log))))
    assert result["status"] == "varied" and "search_us" not in result


def test_only_no_book_logs_supply_fixed_depth_references(tmp_path: Path) -> None:
    path = tmp_path / "usb.log"
    path.write_text(physical_run(99) + physical_run(291).replace("comet", "genius3"))
    assert [r.search.wall for r in corep4x.read_logs([path], fixed=True)] == [99]
    assert [r.search.wall for r in corep4x.read_logs([path], fixed=False)] == [291]


@pytest.mark.parametrize(
    "line", ["", "BOARDTEST PHASE boot 01 10", "BOARDTEST END comet e2e4 g8f6 44"]
)
def test_board_report_rejects_incomplete_or_mixed_runs(line: str) -> None:
    with pytest.raises(ValueError):
        list(corep4x.runs(["BOARDTEST BEGIN comet b1a3", "BOARDTEST PHASE boot 1 1", line]))


def board(*names: str) -> bytes:
    data = bytearray(96 * 96 * 4)
    for square in names:
        for index in detect.INDICES[square]:
            data[4 * index] = 255
    return bytes(data)


def test_comet_control_cannot_contaminate_the_main_comparison() -> None:
    search = "BOARDTEST PHASE search"
    log = physical_run(700).replace(search, "COMET LABEL 3200 605\n" + search)
    samples = list(corep4x.runs(log.splitlines()))
    with pytest.raises(ValueError):
        corep4x.summarise(samples)
    output = io.StringIO()
    corep4x.comet_trials(samples, output)
    output.seek(0)
    assert next(csv.DictReader(output))["label_us"] == "605"
    with pytest.raises(ValueError):
        list(corep4x.runs(log.replace("605", "701").splitlines()))
    with pytest.raises(ValueError):
        corep4x.comet_trials(corep4x.runs(physical_run(700).splitlines()), output)


def test_comet_label_clock() -> None:
    line = b"1000 33334333 93 71\n"
    assert bench.CometSearch.parse(line, "386") == bench.CometSearch(1_000_000, 93, 71)
    assert bench.CometSearch.parse(line, "dx2").label_us == 500_000
    for bad in [b"0 1 2 3", b"2 1 2 3", b"1 2 0 3", b"1 2 3 0", b"1 2 3", b""]:
        with pytest.raises(ValueError):
            bench.CometSearch.parse(bad, "386")


def test_fixed_depth_controls() -> None:
    control = bench.Control.COMET_RESTART
    with pytest.raises(ValueError):
        control.startup("rex230")
    with pytest.raises(ValueError):
        bench.Control.REX_CGA.startup("comet")
    keys = list(profiles.codes(control.startup("comet")))
    default = list(profiles.codes(bench.Control.STANDARD.startup("comet")))
    assert keys == default[:2] + list(profiles.codes("an enter 4000 hash enter 3000")) + default[2:]
    assert control.adapter is pc.Adapter.VGA
    assert bench.Control.REX_CGA.adapter is pc.Adapter.CGA


def test_cga_equipment_preserves_disk_settings() -> None:
    image = bytearray(128)
    image[0x14] = 15
    image[0x19] = 47
    image[46:48] = (62).to_bytes(2, "big")
    original = bytes(image)
    assert pc.equipment(original, pc.Adapter.VGA) == original
    cga = pc.equipment(original, pc.Adapter.CGA)
    assert cga[0x14] == 47 and cga[0x19] == 47
    assert int.from_bytes(cga[46:48], "big") == 94
    assert pc.equipment(cga, pc.Adapter.CGA) == cga
    with pytest.raises(ValueError):
        pc.equipment(cga[:47], pc.Adapter.CGA)
    with pytest.raises(ValueError):
        pc.equipment(b"\x01" * 128, pc.Adapter.CGA)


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


def test_mcp8_launch_and_move(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    writes: list[tuple[str, list[bytes]]] = []

    def capture(command: list[str], *, input: bytes, **kwargs: object) -> None:
        writes.append((command[-1], input.splitlines()))

    monkeypatch.setattr(pc.subprocess, "run", capture)
    pc.configure(tmp_path, "mcp8", tmp_path / "MOUSE.COM")
    assert writes == [("::FDAUTO.BAT", [b"@echo off", b"C.BAT"])]
    for move in profiles.MOVES:
        assert list(profiles.codes(profiles.move_keys("mcp8", move))) == list(profiles.codes(move))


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
