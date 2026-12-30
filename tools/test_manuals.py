"""The page limit and the files offered by the browser installer."""

import json
from pathlib import Path

import manuals
import pytest
from femtotools import sha256


@pytest.mark.parametrize("info", ["Pages: 0", "Pages: 5", "Pages: 10", "Pages: ?", ""])
def test_invalid_page_count_stops_the_build(info: str) -> None:
    with pytest.raises(ValueError):
        manuals.check_pages("test.pdf", info)


def test_each_language_has_a_guide() -> None:
    manuals.check_pages("test.pdf", "Title: Guide\nPages:   4\nPage size: A4")
    sources = {path.stem for path in manuals.SOURCE.glob("??.typ")}
    assert sources == set(manuals.languages())


def test_incomplete_release_leaves_the_catalogue_untouched(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    pack = tmp_path / "sd-pack.json"
    original = '{"items": [{"id":"other"}]}'
    pack.write_text(original)
    monkeypatch.setattr(manuals, "check", Path.read_bytes)
    folder = tmp_path / "manuals"
    folder.mkdir()
    with pytest.raises(FileNotFoundError):
        manuals.add_to_installer(tmp_path)
    assert pack.read_text() == original
    for code in manuals.languages():
        (folder / manuals.filename(code)).write_text(code)
    manuals.add_to_installer(tmp_path)
    first, added = json.loads(pack.read_text())["items"]
    assert first == {"id": "other"}
    assert added["default"]
    assert added["installerOnly"]
    for code, item in zip(manuals.languages(), added["files"], strict=True):
        pdf = tmp_path / item["url"]
        assert pdf.read_text() == code
        assert item["sha256"] == sha256(pdf)
        assert item["size"] == pdf.stat().st_size
        assert item["path"] == f"docs/{pdf.name}"
    with pytest.raises(ValueError):
        manuals.add_to_installer(tmp_path)
