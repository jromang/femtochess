"""Measure a locally built release ELF against its espflash application image.

Run from boards/corep4x with GNU binutils and zstd on PATH. The inputs are trusted
build outputs. All compression trials run on the host and verify the decoded bytes.
"""

import argparse
import csv
import gzip
import re
import subprocess
import zlib
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

BOARD = Path(__file__).resolve().parent


@dataclass(frozen=True)
class Region:
    address: int
    data: bytes

    def extract(self, address: int, size: int) -> bytes:
        offset = address - self.address
        if offset < 0 or size < 0 or offset + size > len(self.data):
            raise ValueError(f"outside section at {address:#x}, size {size}")
        return self.data[offset : offset + size]


def sections(elf: Path) -> dict[str, Region]:
    raw = elf.read_bytes()
    result = {}
    listing = subprocess.check_output(["readelf", "-SW", elf], text=True)
    for line in listing.splitlines():
        fields = line.partition("]")[2].split()
        if len(fields) < 7 or fields[1] == "NOBITS" or "A" not in fields[6]:
            continue
        address, offset, size = (int(value, 16) for value in fields[2:5])
        if size:
            result[fields[0]] = Region(address, Region(0, raw).extract(offset, size))
    return result


def code_owner(name: str) -> str:
    # LTO assigns inlined callees to the surviving symbol. Attribute trait methods
    # to the first named type and leave native functions together.
    match = re.search(r"([a-zA-Z_]\w*)::", name)
    return match[1] if match else "native or unclassified"


def vintage_method(name: str) -> str | None:
    # Keep one row per method across the machines that specialise it.
    method = re.match(
        r"^<femtochess_retro::(?:follow|opponent)::(Follower|Opponent)<.*?>::(\w+)", name
    )
    return f"{method[1]}::{method[2]}" if method else None


def symbols(elf: Path, text: Region, const: Region) -> tuple[dict[str, int], dict[str, bytes]]:
    marks = {}
    tables = {}
    owners: Counter[str] = Counter()
    methods: Counter[str] = Counter()
    copies: Counter[str] = Counter()
    end = text.address
    listing = subprocess.check_output(["nm", "-nSC", "--defined-only", elf], text=True)
    for line in listing.splitlines():
        fields = line.split(maxsplit=3)
        if len(fields) == 3 and fields[1] in ("A", "R"):
            marks[fields[2]] = int(fields[0], 16)
        if len(fields) != 4 or fields[3].startswith("$"):
            continue
        addr, size = (int(value, 16) for value in fields[:2])
        kind, name = fields[2:]
        if kind in "tTwW" and text.address <= addr < text.address + len(text.data):
            # Overlapping symbols and aliases count only once.
            stop = min(addr + size, text.address + len(text.data))
            length = max(0, stop - max(addr, end))
            owners[code_owner(name)] += length
            if length and (method := vintage_method(name)):
                methods[method] += length
                copies[method] += 1
            end = max(stop, end)
        if kind in "rR" and const.address <= addr < const.address + len(const.data):
            if size >= 10_000:
                tables[name] = const.extract(addr, size)
    print("\n.flash.text by symbol (approximate)")
    for name, count in owners.most_common():
        if count >= 10_000:
            print(f"{count:10}  {name}")
    print(f"{len(text.data) - owners.total():10}  outside named functions")
    print("\nWithin femtochess_retro, largest method families")
    for name, count in methods.most_common(8):
        print(f"{count:10}  {copies[name]:4} symbols  {name}")
    return marks, tables


def zstd(data: bytes) -> int:
    stream = subprocess.check_output(["zstd", "-q", "-19", "--zstd=wlog=17", "-c"], input=data)
    if subprocess.check_output(["zstd", "-qdc"], input=stream) != data:
        raise ValueError("Zstandard round trip failed")
    return len(stream)


def deflate(data: bytes) -> int:
    stream = zlib.compress(data, 9)
    if zlib.decompress(stream) != data:
        raise ValueError("DEFLATE round trip failed")
    return len(stream)


def trial(name: str, parts: list[bytes]) -> None:
    print(
        f"{sum(map(len, parts)):10} {sum(map(deflate, parts)):10} {sum(map(zstd, parts)):10}  {name}"
    )


def resources(
    release: Path, const: Region, marks: dict[str, int], tables: dict[str, bytes]
) -> None:
    for label in ("assets", "metrics", "packed"):
        size = marks[f"__{label}_end"] - marks[f"__{label}_start"]
        print(f"{size:10}  {label} {'(PSRAM)' if label == 'assets' else '(flash)'}")

    root = BOARD.parents[1]
    locales = sorted((root / "crates/i18n/locales").glob("*.ftl"))
    texts = [path.read_bytes() for path in locales]
    if not texts or any(const.data.count(data) != 1 for data in texts):
        raise ValueError("expected one copy of each Fluent file in this ELF")
    prompts = (root / "tools/installer/voice/lines.json").read_bytes()
    if const.data.count(prompts) != 1:
        raise ValueError("expected one copy of the voice prompts")
    # ESP-IDF exports bounds for the certificate bundle without a symbol size.
    start = marks["_binary_x509_crt_bundle_start"]
    certificates = const.extract(start, marks["_binary_x509_crt_bundle_end"] - start)

    # Different builds can leave several output directories. Only count files that
    # occur in this exact image. LLVM can also merge identical byte arrays.
    bodies = {
        body
        for path in (release / "build").glob("femtochess-web*/**/out/*.gz")
        if (body := path.read_bytes()) and body in const.data
    }
    if not bodies:
        raise ValueError("missing matching Web build outputs")
    print(f"{sum(map(len, bodies)):10}  Web gzip in flash ({len(bodies)} unique bodies)")
    print("\n       raw    DEFLATE       Zstd  separate streams unless marked")
    trial("Fluent", texts)
    trial("Fluent (one stream)", [b"".join(texts)])
    trial("Voice prompts", [prompts])
    trial("ESP-IDF certificates", [certificates])
    trial("Web", [gzip.decompress(body) for body in bodies])
    trial("Web gzip wrapped again", sorted(bodies))
    for name, data in sorted(tables.items(), key=lambda item: -len(item[1])):
        trial(name, [data])


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("elf", type=Path)
    parser.add_argument("app", type=Path, help="application only, without --merge")
    parser.add_argument("--release", type=Path, help="Cargo release directory if ELF was copied")
    args = parser.parse_args()
    with (BOARD / "partitions.csv").open(newline="") as source:
        slot = next(int(row[4], 0) for row in csv.reader(source) if row and row[0] == "factory")
    image = args.app.read_bytes()
    parts = sections(args.elf)
    text = parts[".flash.text"]
    const = parts[".flash.rodata"]
    if not image.startswith(b"\xe9") or text.data not in image or const.data not in image:
        raise ValueError("application and ELF disagree")
    print(
        f"{len(image):10}  application ({len(image) / slot:.2%} of {slot}, {slot - len(image)} free)"
    )
    for name, section in parts.items():
        print(f"{len(section.data):10}  {name}")
    print(f"{len(image) - sum(len(p.data) for p in parts.values()):10}  image overhead")
    marks, tables = symbols(args.elf, text, const)
    print("\nResources")
    resources(args.release or args.elf.parent, const, marks, tables)


if __name__ == "__main__":
    main()
