"""A set of an invented driver, from a zip made here: no ROM and no network."""

import hashlib
import json
import tomllib
import zipfile
import zlib
from pathlib import Path

import pytest
from romsets import entry, index, mame_sets

LOW, HIGH = b"low" * 100, b"high" * 50


def chip(name: str, data: bytes) -> str:
    return (
        f'ROM_LOAD("{name}", 0x0000, {len(data):#06x}, '
        f"CRC({zlib.crc32(data):08x}) SHA1({hashlib.sha1(data).hexdigest()}))"
    )


@pytest.fixture
def folder(tmp_path: Path) -> Path:
    driver = f"""
ROM_START( tester )
    ROM_REGION( 0x10000, "maincpu", 0 )
    {chip("low.u1", LOW)}
    {chip("high.u2", HIGH)}
ROM_END
SYST( 1980, tester, 0, 0, tester, tester, x_state, empty_init, "Maker", "Chess Tester", 0 )
"""
    (tmp_path / "maker_tester.cpp").write_text(driver, encoding="utf-8")
    with zipfile.ZipFile(tmp_path / "tester.zip", "w") as archive:
        # In another order, under another name.
        archive.writestr("b.bin", HIGH)
        archive.writestr("a.bin", LOW)
    return tmp_path


def test_an_entry_has_mames_names_and_order(folder: Path) -> None:
    sets = mame_sets(folder)
    text = entry("tester", sets["tester"], folder, index(folder))
    assert text.startswith("# Chess Tester | Maker | 1980")
    (rom,) = tomllib.loads(text)["rom"]
    assert rom["set"] == "tester"
    assert [file["file"] for file in rom["files"]] == ["low.u1", "high.u2"]
    assert rom["files"][1] == {
        "file": "high.u2",
        "size": len(HIGH),
        "crc32": f"{zlib.crc32(HIGH):08x}",
        "sha1": hashlib.sha1(HIGH).hexdigest(),
        "sha256": hashlib.sha256(HIGH).hexdigest(),
    }
    json.dumps(sets)


def test_a_chip_that_no_zip_holds_is_a_comment(folder: Path) -> None:
    sets = mame_sets(folder)
    with zipfile.ZipFile(folder / "tester.zip", "w") as archive:
        archive.writestr("a.bin", LOW)
    text = entry("tester", sets["tester"], folder, index(folder))
    assert "# In no zip of yours: high.u2" in text
    (rom,) = tomllib.loads(text)["rom"]
    assert [file["file"] for file in rom["files"]] == ["low.u1"]
