"""The machines of a release made before `catalogue/machines.toml`: v0.2.9 and older. The page shows
the latest release's machines, whose sources held them in tables written by hand. To be deleted once
a release has the manifest."""

import re
import sys
from collections.abc import Callable
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[2]))
from femtotools import Machine

# The text of a file of the release, by its path.
Read = Callable[[str], str]


def modules(source: str) -> dict[str, list[str]]:
    """The host -> cartridge match arms, including multi-line arrays."""
    arms = source.split("match host {")[1].split("_ =>")[0]
    arms = re.sub("//.*", "", arms)
    options = {}
    for hosts, slots in re.findall(r'([\s|"\w]+)=>\s*\{?\s*&\[([^\]]+)\]', arms):
        for host in re.findall(r'"(\w+)"', hosts):
            options[host] = re.findall(r'"(\w+)"', slots)
    if set(re.findall(r'"(\w+)"', arms)) != set(options).union(*options.values()):
        raise ValueError("Unrecognised cartridge match arm")
    return options


def machines(read: Read) -> list[Machine]:
    pattern = (
        r'set: "(\w+)",\s+family: "(\w+)",\s+maker: "([^"]*)",\s+'
        r'author: "([^"]*)",\s+year: (\d+),\s+elo: (?:None|Some\((\d+)\)),'
    )
    programs = re.findall(pattern, read("crates/core/src/vintage.rs"))
    expected = read("crates/core/src/preferences.rs").split("pub const VINTAGE:")[1].split("];")[0]
    if not programs or [row[0] for row in programs] != re.findall(r'"(\w+)"', expected):
        raise ValueError("Vintage profiles no longer match the game picker")
    text = read("crates/ui-model/src/text.rs").split("pub fn vintage_name")[1].split("\n}")[0]
    names = dict(re.findall(r'"(\w+)" => "([^"]+)"', text))
    names["turochamp"] = "Turochamp"
    shared = read("crates/retro/src/rom.rs").split("pub const SHARED_ARCHIVES:")[1].split("];")[0]
    aliases = dict(re.findall(r'\(\s*"(\w+)",\s*"(\w+)",', shared))
    options = modules(read("crates/retro/src/cartridge.rs"))
    return [
        {
            "set": key,
            "family": family,
            "maker": maker,
            "author": author,
            "year": int(year),
            "name": names[key].removesuffix(" " + year),
            "elo": int(elo) if elo else None,
            "archive": None if key in ("microchess", "turochamp") else aliases.get(key, key),
            "modules": options.get(key, []),
        }
        for key, family, maker, author, year, elo in programs
    ]
