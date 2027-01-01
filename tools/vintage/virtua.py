"""Prepare a private Virtua Chess 1.04 set from the DOSBox-X entry position."""

import argparse
import hashlib
import io
import struct
import tomllib
import zipfile
import zlib
from pathlib import Path

STATE_SHA256 = "60b7d4df3e77164d8ca59c6dac33286b8aeec9c1b2f1fd34cee60c9e79dc52b7"


def checked(path: Path, size: int, digest: str) -> bytes:
    with path.open("rb") as stream:
        data = stream.read(size + 1)
    if len(data) != size or hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Unknown edition of {path}")
    return data


def image(state: Path) -> bytearray:
    # This one known state fixes the DOSBox-X version, page directory,
    # selectors and register values. Never import arbitrary host memory.
    with zipfile.ZipFile(io.BytesIO(checked(state, 724410, STATE_SHA256))) as archive:
        ram = memoryview(zlib.decompress(archive.read("Memory")))[68:]

    def frame(offset: int) -> int | None:
        (entry,) = struct.unpack_from("<I", ram, offset)
        return entry & ~4095 if entry & 1 else None

    def pages(start: int, count: int) -> bytearray:
        data = bytearray()
        for address in range(start, start + count * 4096, 4096):
            table = frame(0x1B000 + 4 * (address >> 22))
            if table is None:
                raise ValueError("Missing page table")
            physical = frame(table + 4 * ((address >> 12) & 1023))
            # DOSBox-X allocates untouched pages on first access.
            data.extend(bytes(4096) if physical is None else ram[physical : physical + 4096])
        return data

    # Omit free space and the empty transposition table. The saved game
    # keeps the table length, collision limit and index mask together.
    game = pages(0x10000000, 0x20A)
    entries = 65536
    struct.pack_into("<III", game, 0xDADC4, entries, entries - 16, entries - 1)
    return game + pages(0x13E66000, 1) + pages(0xEFFFC000, 4)


def prepare(state: Path, directory: Path, output: Path) -> None:
    catalogue = Path(__file__).resolve().parents[2] / "catalogue/roms.toml"
    sets = tomllib.loads(catalogue.read_text())["rom"]
    files = next(row["files"] for row in sets if row["set"] == "vchess")
    data = {}
    for spec in files:
        name = spec["file"]
        if name == "VCHESS.RAM":
            content = image(state)
            if hashlib.sha256(content).hexdigest() != spec["sha256"]:
                raise ValueError("Unexpected Virtua Chess state")
        else:
            content = checked(directory / name, spec["size"], spec["sha256"])
        data[name] = content
    with zipfile.ZipFile(output, "x") as archive:
        for name, content in data.items():
            archive.writestr(zipfile.ZipInfo(name), content, zipfile.ZIP_DEFLATED)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("state", type=Path)
    parser.add_argument("directory", type=Path)
    parser.add_argument("output", type=Path)
    prepare(**vars(parser.parse_args()))
