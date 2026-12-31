"""Profile data describes recurring instruction boundaries only."""

import i386_profile as profile
import pytest


def test_search_mask() -> None:
    pages = profile.trace(
        [
            "I386PAGE 1111 1000 [4, 6]",
            "BOARDTEST PHASE input 2 3",
            "I386PAGE 1234 200 [1, 0]",
            "I386PAGE 1234 200 [5, ff]",
            "BOARDTEST PHASE search 7 11",
            "I386PAGE 2222 0 [8, 0]",
        ]
    )
    assert pages == {(0x1234, 0x200): (5, 255)}


def test_include_boot() -> None:
    assert profile.trace(
        [
            "I386PAGE 1111 1000 [4, 6]",
            "BOARDTEST PHASE input 2 3",
            "BOARDTEST PHASE search 7 11",
            "I386PAGE 2222 0 [8, 0]",
        ],
        include_boot=True,
    ) == {(0x1111, 0x1000): (4, 6)}


def test_select_common_pages_and_merge_their_entries() -> None:
    a = {(2, 0): (1, 4), (1, 0): (2, 0)}
    b = {(1, 0): (1, 1)}
    assert profile.common([a, b], 2) == {(1, 0): (3, 1)}
    with pytest.raises(ValueError):
        profile.common([a, {(1, 0): (1,)}], 2)


@pytest.mark.parametrize("record", ["", "I386PAGE 1 0 [100000000]", "I386PAGE 10000 0 [2]"])
def test_bad_record(record: str) -> None:
    with pytest.raises(ValueError):
        profile.trace(["BOARDTEST PHASE input 0 0", record, "BOARDTEST PHASE search 0 0"])


def test_partial_run() -> None:
    with pytest.raises(ValueError):
        profile.trace(["BOARDTEST PHASE input 0 0", "I386PAGE 1 0 [a]"])
