"""Two campaigns of the board side by side."""

import sys
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parent))

from campaigns import changed, read, report

HEADER = "set,played,reply,boot_wall_us,input_wall_us,search_wall_us\n"
COLUMNS = {"boot": "boot_wall_us", "search": "search_wall_us"}


def campaign(folder: Path, name: str, rows: str) -> dict:
    path = folder / name
    path.write_text(HEADER + rows)
    return read(path, "set", "played")


def test_what_is_slower_is_named(tmp_path: Path) -> None:
    before = campaign(
        tmp_path, "a", "x,b1a3,e7e6,100,1,1000\ny,b1a3,e7e6,100,1,1000\nold,b1a3,,,,\n"
    )
    after = campaign(tmp_path, "b", "x,b1a3,e7e6,100,1,1200\ny,b1a3,e7e6,100,1,900\n")
    assert report(before, after, COLUMNS, 3.0) == [
        "2 in both, 1 in one only",
        "boot: median 1.000, from 1.000 to 1.000",
        "search: median 1.050, from 0.900 to 1.200",
        "  x b1a3: 1.200",
    ]
    assert changed(before, after) == []


def test_another_reply_is_found(tmp_path: Path) -> None:
    before = campaign(tmp_path, "a", "x,b1a3,e7e6,1,1,1\n")
    after = campaign(tmp_path, "b", "x,b1a3,d7d5,1,1,1\n")
    assert changed(before, after) == [("x", "b1a3")]


def test_the_recorded_survey_reads(tmp_path: Path) -> None:
    survey = Path(__file__).parent / "corep4x/survey-2026-12-23.csv"
    rows = read(survey, "set", "played")
    assert changed(rows, rows) == []
    assert len(rows) == 988
