"""The release notes taken from the changelog."""

import pytest
from notes import changes, fill

CHANGELOG = """# Changelog

## [Unreleased]

- Not yet.

## [1.2.0] - 2026-12-25

### Fixed

- A thing (#1).

## [1.1.0] - 2026-12-01

- Older.

[Unreleased]: https://example.net/compare
"""


def test_a_version_has_its_own_section() -> None:
    assert changes(CHANGELOG, "1.2.0") == "### Fixed\n\n- A thing (#1)."
    assert changes(CHANGELOG, "1.1.0") == "- Older."


@pytest.mark.parametrize("version", ["1.3.0", "1.2", "Unreleased"])
def test_a_version_without_a_section_stops_the_release(version: str) -> None:
    with pytest.raises(SystemExit):
        changes(CHANGELOG, version)


def test_no_placeholder_is_left() -> None:
    assert fill("{{a}} and {{b}}", {"a": "1", "b": "2"}) == "1 and 2"
    with pytest.raises(SystemExit):
        fill("{{a}} and {{b}}", {"a": "1"})
