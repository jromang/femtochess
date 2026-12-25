#!/usr/bin/env python3
"""Puts items of the SD pack (sd-pack.json) in a card's folder, checked by their SHA-256; a file
that is there already stays.

    tools/installer/fill-card.py ~/.local/share/femtochess/sd openings [ITEM…]
"""

import argparse
import sys
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1]))
from femtotools import fetch, pack_files


def main() -> None:
    items = pack_files()
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("card", type=Path)
    parser.add_argument("items", nargs="+", choices=items, metavar="ITEM", help=", ".join(items))
    options = parser.parse_args()
    for item in options.items:
        for entry in items[item]:
            print(fetch(entry, options.card))


if __name__ == "__main__":
    main()
