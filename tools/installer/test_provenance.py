"""provenance.toml says how each file of sd-pack.json was made: none is left out, and a file that
changes needs a new record."""

import re
import tomllib
from typing import Any

from femtotools import ROOT, pack_files

ARTIFACTS: list[dict[str, Any]] = tomllib.loads(
    (ROOT / "tools/installer/provenance.toml").read_text(encoding="utf-8")
)["artifact"]
COMMIT = re.compile(r"[0-9a-f]{40}")
ANY = re.compile(r".+")
# The repository's own files that a command names.
OURS = re.compile(r"tools/[\w./-]+")


def test_each_item_has_one_record() -> None:
    recorded = [item for artifact in ARTIFACTS for item in artifact["items"]]
    assert sorted(recorded) == sorted(pack_files())


def test_a_record_is_of_the_version_in_the_pack() -> None:
    pack = pack_files()
    for artifact in ARTIFACTS:
        assert COMMIT.fullmatch(artifact["revision"])
        for item in artifact["items"]:
            for file in pack[item]:
                for url in file.get("parts") or [file.get("url", "")]:
                    assert f"/{artifact['revision']}/" in url, f"{item}: {file['path']}"


def test_what_is_missing_is_said() -> None:
    for artifact in ARTIFACTS:
        items = artifact["items"]
        assert artifact["commands"] or artifact.get("unknown"), items
        assert artifact["inputs"], items
        for given in artifact["inputs"]:
            assert "item" not in given or given["item"] in pack_files(), items
            pins = {"revision": COMMIT, "sha256": re.compile(r"[0-9a-f]{64}"), "item": ANY}
            for name, shape in pins.items():
                assert name not in given or shape.fullmatch(given[name]), items
            # Pinned, or said not to be: one or the other.
            assert bool(given.keys() & pins) != ("unpinned" in given), items


def test_the_commands_name_files_that_exist() -> None:
    for artifact in ARTIFACTS:
        for command in artifact["commands"]:
            for path in OURS.findall(command):
                assert (ROOT / path).exists(), path
