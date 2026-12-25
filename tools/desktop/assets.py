"""Prepare the simulator's offline files from the installer's pinned sources."""

import sys
from collections.abc import Iterator
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1]))
from femtotools import ROOT, PackFile, fetch, pack_files

DEST = ROOT / "sim/target/desktop"
ITEMS = (
    "gaia",
    "maia3-5m-int8",
    "openings",
    "books",
    "puzzles",
    "voice-en",
    "voice-fr",
    "voice-de",
)


def assets() -> Iterator[PackFile]:
    items = pack_files()
    for name in ITEMS:
        for entry in items[name]:
            if name != "books" or entry["path"] == "books/engine/h-varied.bin":
                yield entry


def main() -> None:
    for entry in assets():
        print("Preparing", entry["path"], flush=True)
        fetch(entry, DEST)


if __name__ == "__main__":
    main()
