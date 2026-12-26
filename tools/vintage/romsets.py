"""Writes a machine's entry for catalogue/roms.toml, from MAME's chess drivers (`fetch.sh DIR`) and
your ROMs: a folder of MAME zips, whose files are matched by their CRC.

    python3 tools/vintage/romsets.py DIR/src ROMS SET...

A comment above each entry says what MAME knows of the machine, and one takes the place of a file
that no zip holds. The display's artwork and speech samples are to be left out by hand; keep both
chips of `ivanto`, whose banked sound ROM also holds code.

With `--json FILE`, everything MAME says of every set is written there too: the region, offset and
flags of each file, and the zips where it was found."""

import argparse
import hashlib
import json
import re
import sys
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path
from typing import Any

# A set by its name: its driver, its files, and its parent, year, maker and title if MAME says.
Sets = dict[str, dict[str, Any]]
# By CRC: the zips that hold a file, and its name in each.
Index = dict[str, list[tuple[str, str]]]

ROM_SET = re.compile(r"ROM_START\(\s*(\w+)\s*\)(.*?)ROM_END", re.S)
REGION = re.compile(r'ROM_REGION\w*\(\s*(?:0x[0-9a-fA-F]+|\d+)\s*,\s*"([^"]+)"')
LOAD = re.compile(
    r'(ROM_LOAD\w*|ROMX_LOAD)\(\s*"([^"]+)"\s*,\s*(0x[0-9a-fA-F]+)\s*,\s*(0x[0-9a-fA-F]+)\s*,'
    r"\s*CRC\(([0-9a-fA-F]+)\)\s*SHA1\(([0-9a-fA-F]+)\)"
)
EXTRA = re.compile(r"(ROM_RELOAD|ROM_CONTINUE|ROM_FILL|ROM_COPY)\((.*)\)")
SHARED = re.compile(r"^\s*#define\s+rom_(\w+)\s+rom_(\w+)\b", re.M)
MACHINE = re.compile(
    r"^\s*(?:SYST|COMP)\(\s*(\d+)\s*,\s*(\w+)\s*,\s*(\w+)\s*,\s*\w+\s*,\s*(\w+)\s*,\s*\w+\s*,"
    r'\s*\w+\s*,\s*\w+\s*,\s*"((?:\\.|[^"\\])*)"\s*,\s*"([^"]*)"',
    re.M,
)
# Cartridges have no ROM_START block; the lists also hold software that is not chess.
CARTRIDGES = [
    ("fidel_msc", "fidelity/msc", {"cac", "cbo"}),
    ("ggm", "appliedconcepts/ggm", {"boris25", "morphy", "sandy", "steinitz"}),
    ("intellect02", "ussr/intellect02", {"chess", "chess2"}),
]
# MAME aliases and the names used for the same dumps in CB-Emu.
ALIASES = {
    "sc80": "lc80e",
    "sc880": "poly880s",
    "slc10": "poly880s",
    "cougar": "centurion",
    "kblitzx": "kblitz",
    "kblitzxa": "kblitza",
    "regency": "kchal",
}


def files_of(body: str) -> list[dict[str, Any]]:
    """The files of a ROM_START block, in their order."""
    region = None
    files: list[dict[str, Any]] = []
    for line in body.splitlines():
        if found := REGION.search(line):
            region = found[1]
        elif found := LOAD.search(line):
            flags, file, offset, size, crc, sha1 = found.groups()
            files.append(
                dict(
                    region=region,
                    file=file,
                    offset=int(offset, 16),
                    size=int(size, 16),
                    crc=crc.lower(),
                    sha1=sha1.lower(),
                    flags=flags,
                )
            )
        elif (found := EXTRA.search(line)) and files:
            files[-1].setdefault("extra", []).append(f"{found[1]}({found[2].strip()})")
    return files


def drivers(source: Path) -> Sets:
    sets: Sets = {}
    for path in sorted(source.glob("*.cpp")):
        text = path.read_text(encoding="utf-8", errors="replace")
        driver = path.stem.replace("_", "/", 1)
        for name, body in ROM_SET.findall(text):
            sets[name] = dict(driver=driver, files=files_of(body))
        # Resolve shared chips before SYST so each machine keeps its own wiring and title.
        for alias, parent in SHARED.findall(text):
            if parent in sets and alias not in sets:
                sets[alias] = dict(driver=driver, files=sets[parent]["files"])
        for year, name, parent, config, maker, title in MACHINE.findall(text):
            if name in sets:
                sets[name].update(
                    year=int(year),
                    parent=parent,
                    config=config,
                    maker=maker.replace(r"\"", '"'),
                    title=title,
                )
    # The SLC 1 offers alternative BIOS images, each a complete program.
    if "slc1" in sets:
        slc = sets["slc1"]
        alternate = [chip for chip in slc["files"] if chip["crc"] == "1f122a85"]
        if alternate:
            slc["files"] = [chip for chip in slc["files"] if chip not in alternate]
            sets["slc1a"] = dict(slc, parent="slc1", files=alternate, title="SLC 1 (SC 1 v2)")
    return sets


def add_cartridges(source: Path, sets: Sets) -> None:
    for system, driver, wanted in CARTRIDGES:
        path = source / f"{system}.xml"
        if not path.exists():
            continue
        for cartridge in ET.parse(path).findall("software"):
            name = cartridge.get("name", "")
            if name not in wanted:
                continue
            files = [
                dict(
                    region="rom",
                    file=rom.get("name"),
                    offset=int(rom.get("offset", "0"), 0),
                    size=int(rom.get("size", "0"), 0),
                    crc=rom.get("crc"),
                    sha1=rom.get("sha1"),
                    flags="ROM_LOAD",
                )
                for rom in cartridge.findall("./part/dataarea/rom[@crc]")
            ]
            if system == "fidel_msc":
                if "miniscco" not in sets:
                    continue
                # The Z8 starts in its internal ROM and selects the low bank of the module.
                # Keep the existing MCS-48 set "cac" separate.
                name += "_z8"
                files = sets["miniscco"]["files"] + files
            sets[name] = dict(
                driver=driver,
                parent="0",
                year=int(cartridge.findtext("year", "0")),
                config=system,
                maker=cartridge.findtext("publisher"),
                title=cartridge.findtext("description"),
                files=files,
            )


def mame_sets(source: Path) -> Sets:
    """Every set of the drivers and cartridge lists in `source`."""
    sets = drivers(source)
    add_cartridges(source, sets)
    for alias, parent in ALIASES.items():
        if parent in sets and alias not in sets:
            sets[alias] = dict(sets[parent], parent=parent)
    return sets


def index(roms: Path) -> Index:
    found: Index = {}
    for path in sorted(roms.glob("*.zip")):
        with zipfile.ZipFile(path) as archive:
            for file in archive.infolist():
                found.setdefault(f"{file.CRC:08x}", []).append((path.name, file.filename))
    return found


def entry(name: str, machine: dict[str, Any], roms: Path, found: Index) -> str:
    """The set's entry in catalogue/roms.toml."""
    said = (machine.get(key) for key in ("title", "maker", "year", "parent", "driver"))
    lines = [f"# {' | '.join(str(fact) for fact in said if fact)}", "[[rom]]", f'set = "{name}"']
    lines.append("files = [")
    for chip in machine["files"]:
        if chip["crc"] not in found:
            lines.append(f"    # In no zip of yours: {chip['file']}, CRC {chip['crc']}")
            continue
        archive, member = found[chip["crc"]][0]
        with zipfile.ZipFile(roms / archive) as file:
            data = file.read(member)
        sha1, sha256 = hashlib.sha1(data).hexdigest(), hashlib.sha256(data).hexdigest()
        # MAME's size is of a part where a file is loaded in several (ROM_CONTINUE).
        if sha1 != chip["sha1"]:
            raise SystemExit(f"{name}: {archive}/{member} is not MAME's {chip['file']}")
        lines.append(
            f"    {{ file = {json.dumps(chip['file'], ensure_ascii=False)}, size = {len(data)}, "
            f'crc32 = "{chip["crc"]}", sha1 = "{sha1}", sha256 = "{sha256}" }},'
        )
    return "\n".join([*lines, "]"])


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("source", type=Path, help="MAME's drivers, from fetch.sh")
    parser.add_argument("roms", type=Path, help="a folder of MAME zips")
    parser.add_argument("sets", nargs="*", metavar="SET")
    parser.add_argument("--json", type=Path, metavar="FILE", help="all that MAME says of every set")
    args = parser.parse_args()
    sets = mame_sets(args.source)
    found = index(args.roms)
    if args.json:
        for machine in sets.values():
            for chip in machine["files"]:
                chip["found"] = found.get(chip["crc"], [])
        args.json.write_text(json.dumps(sets, indent=1), encoding="utf-8")
    if unknown := set(args.sets) - set(sets):
        parser.error(f"not sets of these drivers: {' '.join(sorted(unknown))}")
    for name in args.sets:
        print(entry(name, sets[name], args.roms, found), end="\n\n")
    print(f"{len(sets)} sets in the drivers", file=sys.stderr)


if __name__ == "__main__":
    main()
