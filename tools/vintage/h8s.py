"""Inspect the two Novag H8S startup sequences from local MAME sets.

Only recognize the reviewed ROM revisions. Report addresses and counts so
the first interpreter tests have independent expected values. No ROM output.
"""

import argparse
import struct
from pathlib import Path
from zipfile import BadZipFile, ZipFile

SETS = {
    "sdiamond": (0xEE9A4FEE, "jmp"),
    "ssapphire": (0x3854C8CB, "jsr"),
}


def program(path: Path, crc: int) -> bytearray:
    with ZipFile(path) as archive:
        chips = [f for f in archive.infolist() if f.file_size == 0x80000 and f.CRC == crc]
        if len(chips) != 1:
            raise ValueError(f"{path}: expected one 512 KiB chip with CRC {crc:08x}")
        raw = archive.read(chips[0])  # verifies the CRC
    # MAME ROM_LOAD16_WORD_SWAP, independent of host byte order.
    rom = bytearray(len(raw))
    rom[::2], rom[1::2] = raw[1::2], raw[::2]
    return rom


def inspect(rom: bytearray, transfer: str) -> None:
    vectors = struct.unpack_from(">96I", rom)
    reset = vectors[0]
    op, sp, exr, ccr, branch = struct.unpack_from(">HIIHI", rom, reset)
    if (op, exr, ccr) != (0x7A07, 0x01410707, 0x0780):
        raise ValueError("unexpected stack or status initialization")
    if branch >> 24 != {"jmp": 0x5A, "jsr": 0x5E}[transfer]:
        raise ValueError("unexpected reset transfer")
    target = branch & 0xFFFFFF
    init = target
    if transfer == "jmp":
        # Diamond reloads ER7 and calls port initialization.
        op, stack, call = struct.unpack_from(">HII", rom, target)
        if (op, stack, call >> 24) != (0x7A07, sp, 0x5E):
            raise ValueError("unexpected Diamond entry")
        init = call & 0xFFFFFF
    # Both routines load ER6 with the I/O base and ER1 with a ROM table.
    # This is static inspection of those instructions, without simulating I/O.
    loads = rom.index(bytes.fromhex("7a06 00ff0000 7a01"), init, init + 32)
    (table,) = struct.unpack_from(">I", rom, loads + 8)
    writes = []
    for address, value in struct.iter_unpack(">HH", memoryview(rom)[table : table + 4 * 128]):
        if not address:
            break
        if address < 0xFE00 or value > 0xFF:
            raise ValueError("unexpected I/O table entry")
        writes.append(0xFF0000 | address)
    else:
        raise ValueError("unterminated I/O table")
    # Filter reset aliases, empty slots and the shared RTE stub.
    handlers = [
        f"{i}={pc:06x}"
        for i, pc in enumerate(vectors)
        if pc not in (0, reset) and rom[pc : pc + 2] != b"\x56\x70"
    ]
    print(f"  reset={reset:06x} SP={sp:06x} {transfer}={target:06x} init={init:06x}")
    print(f"  table={table:06x} writes={len(writes)} unique={len(set(writes))}")
    print("  vectors", " ".join(handlers))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("roms", type=Path, help="directory containing the selected archives")
    parser.add_argument("--set", choices=SETS, help="inspect only one program (default both)")
    args = parser.parse_args()
    for name, (crc, transfer) in SETS.items():
        if args.set and name != args.set:
            continue
        try:
            print(name)
            inspect(program(args.roms / f"{name}.zip", crc), transfer)
        except (OSError, ValueError, BadZipFile, struct.error) as error:
            parser.error(str(error))


if __name__ == "__main__":
    main()
