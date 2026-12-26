#!/usr/bin/env python3
"""Makes the SD card image the firmware reads under esp-emu: a FAT32 volume (sparse, 128 MiB) with
a small useful part of the SD pack.

  tools/esp-emu/make-card.py OUT.img [--cache DIR] [--gaia FILE] [--tutor] [--no-int8]
  tools/esp-emu/make-card.py OUT.img --update PACK.json [--cache DIR]
  tools/esp-emu/make-card.py OUT.img --bare

What goes on it (some 73 MB of the image's 128 MiB):
- engines/maia3/maia3-5m-int8.safetensors (Maia in int8, #155, the board's) and
  engines/maia3/maia3-5m.safetensors (in f32): the installer's pinned files
  (`tools/installer/sd-pack.json`, from Hugging Face's `jromanghf/femtochess-maia3`), checked by
  their SHA-256; `--no-int8` leaves the int8 file out, for the board to quantize the f32 one while
  it reads it;
- engines/gaia/gaianet-p4b-n3200.bin, Gaia's network: the installer's pinned file, or another one
  (`--gaia FILE`);
- voices/en-al.opus and .json (the English voice the preferences' "en-m" stands for),
  books/engine/h-varied.bin (the default book) and books.ini, books/openings.tsv,
  books/tree/lichess.otree (the opening tree, 40 MB): the installer's pinned files, checked by
  their SHA-256;
- config/settings.toml: the defaults, but Maia answering at once (`human_time = false`), so that a
  scripted game does not wait for its human-like delays; with `--tutor`, the tutor at "Mistakes
  and players", 10 s a move (Gaia's searches are slow in emulated time), and no clock at rest.

With `--update PACK.json` (the update's scenario, #58), a small card instead: the preferences
(the defaults, but Maia answering at once and no clock at rest), the default book and
`books.ini`, the openings' names, and each file of PACK.json's items (`path`, from a local
`source` beside its `sha256`), with the card's record, `femtochess/pack.json`: PACK.json, its
items installed, as the web installer writes it. The firmware's images and their copies
(`update/`, some 45 MB at most) take the room left.

With `--bare` (the short scenario, for CI), the preferences only, without a clock at rest: nothing
is downloaded, and the firmware plays its provisional engine.

A file already on the simulator's card (~/.local/share/femtochess/sd) or in the cache with the
expected SHA-256 is taken from there; the others are downloaded into the cache (by default
~/.cache/femtochess/esp-emu). Needs mkfs.vfat and mtools (mmd, mcopy).
"""

import argparse
import json
import os
import pathlib
import subprocess
import sys
import tempfile

sys.path.append(str(pathlib.Path(__file__).resolve().parents[1]))
from femtotools import CACHE, fetch, pack_files, sha256

SIM_CARD = pathlib.Path.home() / ".local/share/femtochess/sd"
SIZE_MIB = 128

MAIA_INT8 = "engines/maia3/maia3-5m-int8.safetensors"
# From the installer's pack, by path.
FROM_PACK = [
    "engines/maia3/maia3-5m.safetensors",
    "voices/en-al.opus",
    "voices/en-al.json",
    "books/engine/h-varied.bin",
    "books/engine/books.ini",
    "books/tree/lichess.otree",
    "books/openings.tsv",
]
# What the update's card takes of them.
UPDATE_FROM_PACK = [
    "books/engine/h-varied.bin",
    "books/engine/books.ini",
    "books/openings.tsv",
]
GAIA = "engines/gaia/gaianet-p4b-n3200.bin"

SETTINGS = """\
# FemtoChess settings for esp-emu's runs (tools/esp-emu/make-card.py): the defaults, but Maia
# answering at once.
[game]
human_time = false
"""
# With `--tutor`: the tutor at its second level, 10 s a move for Gaia, and no clock at rest (its
# first tap would only wake the screen).
TUTOR_SETTINGS = """\
tutor = "players"
time = "10s"

[device]
clock_at_rest = "never"
"""
FRENCH = '\n[ui]\nlanguage = "fr"\n'
# Where a tap on the clock at rest would only wake the screen.
NO_CLOCK = '\n[device]\nclock_at_rest = "never"\n'


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("out", type=pathlib.Path, help="the card image to write")
    ap.add_argument("--cache", type=pathlib.Path, default=CACHE / "esp-emu")
    ap.add_argument("--gaia", type=pathlib.Path, help="Gaia's network (default: the pack's)")
    vintage = ap.add_mutually_exclusive_group()
    vintage.add_argument(
        "--vintage68k",
        "--vintage",
        type=pathlib.Path,
        metavar="SET.ZIP",
        help="play the supplied vintage ROM at full speed",
    )
    vintage.add_argument(
        "--genius",
        type=pathlib.Path,
        metavar="GEN32.ZIP",
        help="play the user's Genius 68030 ROM at full speed",
    )
    ap.add_argument(
        "--tutor", action="store_true", help='the tutor at "Mistakes and players", 10 s a move'
    )
    ap.add_argument("--no-int8", action="store_true", help="Maia's f32 file only")
    ap.add_argument(
        "--update",
        type=pathlib.Path,
        metavar="PACK.json",
        help="the update's small card: PACK.json's files and its record",
    )
    ap.add_argument("--bare", action="store_true", help="the preferences only")
    ap.add_argument(
        "--fault",
        choices=("panic", "content", "freeze"),
        help="with --bare: what goes wrong with this card (src/fault.rs)",
    )
    args = ap.parse_args()

    # Share downloaded assets, but keep generated files private until mcopy
    # finishes. Concurrent games may select different ROMs in settings.toml.
    with tempfile.TemporaryDirectory(prefix="femtochess-card-") as work:
        make_card(args, pathlib.Path(work))


def make_card(args: argparse.Namespace, work: pathlib.Path) -> None:
    by_path = {f["path"]: f for files in pack_files().values() for f in files}
    files = {}
    args.cache.mkdir(parents=True, exist_ok=True)
    settings = work / "settings.toml"
    if args.update:
        for path in UPDATE_FROM_PACK:
            files[path] = fetch(by_path[path], args.cache, [SIM_CARD])
        update = json.loads(args.update.read_text())
        for item in update["items"]:
            for f in item["files"]:
                source = pathlib.Path(f.pop("source"))
                if sha256(source) != f["sha256"]:
                    sys.exit(f"{source}: not the SHA-256 {args.update} gives")
                files[f["path"]] = source
        # The card's record, as the web installer writes it: the pack, its items installed.
        update["installed"] = [item["id"] for item in update["items"]]
        record = work / "pack-record.json"
        record.write_text(json.dumps(update, indent=2) + "\n")
        files["femtochess/pack.json"] = record
        settings.write_text(SETTINGS + NO_CLOCK)
        files["config/settings.toml"] = settings
    elif args.bare:
        # In French, to see that a start without the card's content keeps the language.
        settings.write_text(SETTINGS + NO_CLOCK + (FRENCH if args.fault else ""))
        files["config/settings.toml"] = settings
        if args.fault:
            fault = work / "emu-fault.txt"
            fault.write_text(args.fault + "\n")
            files[fault.name] = fault
    else:
        for path in ([] if args.no_int8 else [MAIA_INT8]) + FROM_PACK:
            files[path] = fetch(by_path[path], args.cache, [SIM_CARD])
        files[GAIA] = args.gaia or fetch(by_path[GAIA], args.cache, [SIM_CARD])
        game = TUTOR_SETTINGS if args.tutor else ""
        if args.vintage68k:
            name = args.vintage68k.stem
            if not name.isascii() or not name.replace("_", "").isalnum():
                sys.exit("expected a vintage set name")
            files[f"engines/retro/{name}.zip"] = args.vintage68k
            game = f'opponent = "vintage"\nvintage = "{name}"\nvintage_speed = "fast"\n'
        elif args.genius:
            files["engines/retro/gen32.zip"] = args.genius
            game = 'opponent = "vintage"\nvintage = "gen32"\nvintage_speed = "fast"\n'
        settings.write_text(SETTINGS + game)
        files["config/settings.toml"] = settings

    args.out.unlink(missing_ok=True)
    with open(args.out, "wb") as f:
        f.truncate(SIZE_MIB << 20)
    subprocess.run(
        ["mkfs.vfat", "-F", "32", "-n", "FEMTOCHESS", str(args.out)],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    image = ["-i", str(args.out)]
    env = dict(os.environ, MTOOLS_SKIP_CHECK="1")
    folders = sorted({str(pathlib.PurePosixPath(p).parent) for p in files} - {"."})
    for folder in folders:
        parts = pathlib.PurePosixPath(folder).parts
        for depth in range(1, len(parts) + 1):
            sub = "/".join(parts[:depth])
            # A folder made for an earlier file is there already: mcopy tells of any other failure.
            subprocess.run(
                ["mmd", *image, f"::/{sub}"], env=env, stderr=subprocess.DEVNULL, check=False
            )
    for path, source in sorted(files.items()):
        subprocess.run(["mcopy", *image, "-o", str(source), f"::/{path}"], env=env, check=True)
        print(f"{path} ({os.path.getsize(source)} bytes) from {source}")
    print(f"{args.out}: {SIZE_MIB} MiB")


if __name__ == "__main__":
    main()
