#!/usr/bin/env python3
"""Makes the SD card image the firmware reads under esp-emu: a FAT32 volume (sparse, 128 MiB) with
a small useful part of the SD pack.

  tools/esp-emu/make-card.py OUT.img [--cache DIR] [--gaia FILE] [--tutor] [--no-int8]
  tools/esp-emu/make-card.py OUT.img --update PACK.json [--cache DIR]

What goes on it (some 73 MB of the image's 128 MiB):
- engines/maia3/maia3-5m-int8.safetensors (Maia in int8, #155, the board's) and
  engines/maia3/maia3-5m.safetensors (in f32): the installer's pinned files
  (`tools/installer/sd-pack.json`, from Hugging Face's `jromanghf/femtochess-maia3`), checked by
  their SHA-256; `--no-int8` leaves the int8 file out, for the board to quantize the f32 one while
  it reads it;
- engines/gaia/gaianet-p4b-n3200.bin, Gaia's network, when there is one (`--gaia`, else the
  simulator's card): it is not published;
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

A file already on the simulator's card (~/.local/share/femtochess/sd) or in the cache with the
expected SHA-256 is taken from there; the others are downloaded into the cache (by default
~/.cache/femtochess/esp-emu). Needs mkfs.vfat and mtools (mmd, mcopy).
"""

import argparse
import hashlib
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[2]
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
]
GAIA = "engines/gaia/gaianet-p4b-n3200.bin"
OPENINGS = "books/openings.tsv"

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


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def fetch(entry, cache):
    """The file of `entry` (path, url, sha256): the simulator's card's or the cache's when its
    SHA-256 is right, else downloaded into the cache and checked."""
    for candidate in (SIM_CARD / entry["path"], cache / entry["path"]):
        if candidate.is_file() and sha256(candidate) == entry["sha256"]:
            return candidate
    target = cache / entry["path"]
    target.parent.mkdir(parents=True, exist_ok=True)
    print(f"downloading {entry['url']}", file=sys.stderr)
    part = target.with_suffix(target.suffix + ".part")
    with urllib.request.urlopen(entry["url"]) as response, open(part, "wb") as out:
        while block := response.read(1 << 20):
            out.write(block)
    got = sha256(part)
    if got != entry["sha256"]:
        part.unlink()
        sys.exit(f"{entry['url']}: SHA-256 {got}, expected {entry['sha256']}")
    part.rename(target)
    return target


def openings(pack, cache):
    """books/openings.tsv: the simulator's card's, else joined from the pack's parts (each a
    header line and its rows), as the installer joins them."""
    local = SIM_CARD / OPENINGS
    if local.is_file():
        return local
    target = cache / OPENINGS
    if target.is_file():
        return target
    entry = next(f for item in pack["items"] for f in item["files"] if f["path"] == OPENINGS)
    lines = []
    for i, url in enumerate(entry["parts"]):
        print(f"downloading {url}", file=sys.stderr)
        with urllib.request.urlopen(url) as response:
            part = response.read().decode().splitlines()
        lines.extend(part if i == 0 else part[1:])
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text("\n".join(lines) + "\n")
    return target


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("out", type=pathlib.Path, help="the card image to write")
    ap.add_argument(
        "--cache", type=pathlib.Path, default=pathlib.Path.home() / ".cache/femtochess/esp-emu"
    )
    ap.add_argument("--gaia", type=pathlib.Path, default=SIM_CARD / GAIA, help="Gaia's network")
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
    args = ap.parse_args()

    # Share downloaded assets, but keep generated files private until mcopy
    # finishes. Concurrent games may select different ROMs in settings.toml.
    with tempfile.TemporaryDirectory(prefix="femtochess-card-") as work:
        make_card(args, pathlib.Path(work))


def make_card(args, work):
    pack = json.loads((ROOT / "tools/installer/sd-pack.json").read_text())
    by_path = {f["path"]: f for item in pack["items"] for f in item["files"] if "sha256" in f}
    files = {}
    args.cache.mkdir(parents=True, exist_ok=True)
    settings = work / "settings.toml"
    if args.update:
        for path in ["books/engine/h-varied.bin", "books/engine/books.ini"]:
            files[path] = fetch(by_path[path], args.cache)
        files[OPENINGS] = openings(pack, args.cache)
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
        # No clock at rest: a tap on it would only wake the screen.
        settings.write_text(SETTINGS + '\n[device]\nclock_at_rest = "never"\n')
        files["config/settings.toml"] = settings
    else:
        for path in ([] if args.no_int8 else [MAIA_INT8]) + FROM_PACK:
            files[path] = fetch(by_path[path], args.cache)
        files[OPENINGS] = openings(pack, args.cache)
        if args.gaia.is_file():
            files[GAIA] = args.gaia
        else:
            print(f"no Gaia network at {args.gaia}: the card has none", file=sys.stderr)
        game = TUTOR_SETTINGS if args.tutor else ""
        if args.vintage68k:
            name = args.vintage68k.stem
            if not name.isascii() or not name.replace("_", "").isalnum():
                ap.error("expected a vintage set name")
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
            subprocess.run(["mmd", *image, f"::/{sub}"], env=env, stderr=subprocess.DEVNULL)
    for path, source in sorted(files.items()):
        subprocess.run(["mcopy", *image, "-o", str(source), f"::/{path}"], env=env, check=True)
        print(f"{path} ({os.path.getsize(source)} bytes) from {source}")
    print(f"{args.out}: {SIZE_MIB} MiB")


if __name__ == "__main__":
    main()
