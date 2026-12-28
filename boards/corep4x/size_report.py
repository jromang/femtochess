"""Measure a locally built release ELF against its espflash application image.

Run from boards/corep4x with GNU binutils and zstd on PATH. The inputs are trusted
build outputs. All compression trials run on the host and verify the decoded bytes.
"""

import argparse
import csv
import gzip
import io
import re
import struct
import subprocess
import tempfile
import time
import zlib
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

import pack
import pyzstd as z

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


@dataclass(frozen=True)
class Span:
    address: int
    size: int
    name: str


def symbols(
    elf: Path, text: Region, const: Region, inventory: list[Span] | None = None
) -> tuple[dict[str, int], dict[str, bytes]]:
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
            if inventory is not None and size:
                inventory.append(Span(addr, size, name))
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


def verify_archive(blob: bytes, size: int, glyph_bytes: int, texts: dict[str, bytes]) -> bytes:
    """Verify the index, frame checksums, restored CRC and each source independently."""
    count = len(texts) + 2
    with z.SeekableZstdFile(io.BytesIO(blob)) as archive:
        info = archive.seek_table_info
        if info is None:
            raise ValueError("no seek table")
        frames, compressed, total = info
    if frames != count or compressed + 17 + 8 * count != len(blob):
        raise ValueError("unexpected seek table")
    entries = list(struct.iter_unpack("<II", blob[compressed + 8 : -9]))
    if total != sum(n for _, n in entries):
        raise ValueError("incorrect uncompressed size")
    inputs = []
    start = 0
    for length, _ in entries:
        frame = blob[start : start + length]
        if z.get_frame_size(frame) != length or not frame[4] & 4:
            raise ValueError("unseekable frame or missing checksum")
        inputs.append(frame)
        start += length
    if start != compressed:
        raise ValueError("frame range outside archive")

    def decode(i: int, dictionary: z.ZstdDict | None = None) -> bytes:
        limit = pack.BOOT_LOG if i == 1 else pack.SMALL_LOG
        data = z.decompress(
            inputs[i], zstd_dict=dictionary, option={z.DParameter.windowLogMax: limit}
        )
        if len(data) != entries[i][1]:
            raise ValueError("frame output size mismatch")
        return data

    header = decode(0)
    crc, n = struct.unpack_from("<II", header)
    if header[8 + n :] != "".join(texts).encode("ascii"):
        raise ValueError("language order mismatch")
    data = bytearray(decode(1))
    if len(data) != size:
        raise ValueError("asset size mismatch")
    cursor = 0
    for width, height in struct.iter_unpack("BB", header[8 : 8 + n]):
        end = cursor + width * height
        if not width or not height or end >= glyph_bytes or glyph_bytes > size:
            raise ValueError("incorrect raster dimensions")
        for i in range(cursor + width, end):
            data[i] = (data[i] + data[i - width]) & 255
        cursor = end + 1
    if cursor != glyph_bytes or zlib.crc32(data) != crc:
        raise ValueError("incorrect raster coverage or asset CRC")
    dictionary = z.ZstdDict(decode(2))
    if not dictionary.dict_content.endswith(texts["en"]):
        raise ValueError("English missing from dictionary")
    for i, code in reversed(list(enumerate(texts, 2))[1:]):
        if (
            z.get_frame_info(inputs[i]).dictionary_id != dictionary.dict_id
            or decode(i, dictionary) != texts[code]
        ):
            raise ValueError(f"incorrect language frame for {code}")
    return bytes(data)


def compare_levels(const: Region, marks: dict[str, int], restored: bytes, packed: bytes) -> None:
    """Rebuild the release payload, holding linker layout, windows and source files fixed."""
    base = marks["__assets_start"]
    metrics = const.extract(
        marks["__metrics_start"], marks["__metrics_end"] - marks["__metrics_start"]
    )
    header, delta = pack.filtered(restored, metrics, base, marks["__glyph_end"])
    texts = pack.sources()
    print("\n level     header       boot  languages    archive    host ms")
    with tempfile.TemporaryDirectory() as work:
        path = Path(work) / "trial.zst"
        for level in range(1, pack.LEVEL + 1):
            start = time.monotonic()
            pack.encode(path, header, delta, texts, level=level)
            elapsed = (time.monotonic() - start) * 1000
            trial = path.read_bytes()
            if level == pack.LEVEL and trial != packed:
                raise ValueError("the default level did not reproduce the linked archive")
            if verify_archive(trial, len(restored), marks["__glyph_end"] - base, texts) != restored:
                raise ValueError(f"boot data changed at level {level}")
            first = z.get_frame_size(trial)
            boot = z.get_frame_size(trial[first:])
            languages = len(trial) - first - boot - (17 + 8 * (len(texts) + 2))
            print(f"{level:6} {first:10} {boot:10} {languages:10} {len(trial):10} {elapsed:10.0f}")


def inventory(const: Region, known: list[Span], named: list[Span]) -> None:
    """Partition all of .flash.rodata. Prefer identified payloads over overlapping symbols."""
    counts: Counter[str] = Counter()
    covered = bytearray(len(const.data))
    for span in [*known, *named]:
        start = span.address - const.address
        end = start + span.size
        if start < 0 or end > len(covered):
            raise ValueError(f"{span.name} outside .flash.rodata")
        n = covered.count(0, start, end)
        if n:
            counts[span.name] += n
            covered[start:end] = b"\x01" * span.size
    gaps = [
        Span(const.address + m.start(), len(m[0]), "unnamed") for m in re.finditer(rb"\0+", covered)
    ]
    unnamed = sum(g.size for g in gaps)
    if counts.total() + unnamed != len(const.data):
        raise ValueError("incomplete flash inventory")
    print("\n.flash.rodata by payload, symbol and remaining spans (each byte once)")
    other = 0
    for name, length in counts.most_common():
        if length >= 4096:
            print(f"{length:10}  {name}")
        else:
            other += length
    print(f"{other:10}  smaller named items")
    print(f"{unnamed:10}  {len(gaps)} remaining spans including alignment")
    print(f"{counts.total() + unnamed:10}  total")
    print("\n       raw       Zstd  unnamed spans of at least 8 KiB (gross potential only)")
    for gap in sorted(gaps, key=lambda g: -g.size):
        if gap.size >= 8192:
            length = zstd(const.extract(gap.address, gap.size))
            print(f"{gap.size:10} {length:10}  {gap.address:#x}")


def resources(
    release: Path,
    const: Region,
    marks: dict[str, int],
    tables: dict[str, bytes],
    levels: bool,
    named: list[Span] | None,
) -> None:
    for label in ("assets", "metrics", "packed"):
        size = marks[f"__{label}_end"] - marks[f"__{label}_start"]
        print(f"{size:10}  {label} {'(PSRAM)' if label == 'assets' else '(flash)'}")

    root = BOARD.parents[1]
    locales = pack.sources()
    texts = list(locales.values())
    packed = const.extract(marks["__packed_start"], marks["__packed_end"] - marks["__packed_start"])
    indexed = packed.startswith(b"\x28\xb5\x2f\xfd")
    if levels and not indexed:
        raise ValueError("--levels needs the indexed release")
    if any(const.data.count(data) != (0 if indexed else 1) for data in texts):
        raise ValueError("unexpected number of plain Fluent files in this ELF")
    if indexed:
        size = marks["__assets_end"] - marks["__assets_start"]
        glyph_bytes = marks["__glyph_end"] - marks["__assets_start"]
        restored = verify_archive(packed, size, glyph_bytes, locales)
        if restored[:glyph_bytes] in const.data:
            raise ValueError("duplicate uncompressed glyphs")
        print(f"{zlib.crc32(restored):#10x}  restored CRC, {len(texts)} Fluent files verified")
        start = 0
        for name, length in pack.TABLES.items():
            at = marks["__start_" + name] - marks["__assets_start"]
            if restored[at : at + length] in const.data:
                raise ValueError(f"duplicate uncompressed {name}")
        for label in ["header", "boot", *locales]:
            length = z.get_frame_size(packed[start:])
            print(f"{length:10}  Zstd {label}")
            start += length
        print(f"{len(packed) - start:10}  seek table")
        if levels:
            compare_levels(const, marks, restored, packed)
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
    if named is not None:
        known = [
            Span(marks["__packed_start"], len(packed), "packed assets"),
            Span(
                marks["__metrics_start"],
                marks["__metrics_end"] - marks["__metrics_start"],
                "Slint metrics",
            ),
            Span(start, len(certificates), "certificate bundle"),
        ]
        for label, files in [
            ("Web gzip", bodies),
            ("voice prompts", [prompts]),
            ("plain Fluent", [] if indexed else texts),
        ]:
            for file in files:
                known.append(Span(const.address + const.data.index(file), len(file), label))
        inventory(const, known, named)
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
    parser.add_argument("--levels", action="store_true", help="repack and verify Zstd levels 1–22")
    parser.add_argument(
        "--inventory", action="store_true", help="account for every byte of .flash.rodata"
    )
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
    named: list[Span] | None = [] if args.inventory else None
    marks, tables = symbols(args.elf, text, const, named)
    print("\nResources")
    resources(args.release or args.elf.parent, const, marks, tables, args.levels, named)


if __name__ == "__main__":
    main()
