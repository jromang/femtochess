#!/usr/bin/env python3
"""Link the CoreP4X twice, keeping the exact addresses used by Rust and Slint.

Only relocation-free byte/integer arrays go into the payload. The first
link supplies their data and Slint's final character metrics. In the second
link the same arrays reserve space in PSRAM, compressed bytes go in flash.
No SDK or dependency source is modified.
"""

import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

TABLES = {
    "9gaiachess8bitboard10ROOK_TABLE": 819200,
    "9gaiachess8bitboard12BISHOP_TABLE": 41984,
    "8shakmaty7attacks6magics7ATTACKS": 710176,
    "4m68k4fast6DECODE": 65536,
    "4m68k6m680007opcodes6DECODE": 131072,
}


def replace_once(text: str, old: str, new: str) -> str:
    if text.count(old) != 1:
        raise ValueError(f"review ESP-IDF linker script near {old!r}")
    return text.replace(old, new)


def script(source: str, packed: bool) -> str:
    # IDF places its PSRAM reservations after flash. Select the input
    # sections before the .rodata.* wildcard instead. The two region
    # counters are independent on this board (no XIP from PSRAM).
    start = source.index("  .ext_ram.dummy (NOLOAD)")
    end = source.index("  .dram0.heap_start", start)
    ext = source[start:end]
    source = source[:start] + source[end:]
    # Account for the payload in IDF's static reservation, outside the
    # executable JIT interval. No permission or heap boundaries are guessed.
    ext = replace_once(ext, "_ext_ram_noinit_end = ABSOLUTE(.);", "")
    ext += """
  ASSERT(ORIGIN(ext_ram_seg) != ORIGIN(flash_rodata_seg), "need separate PSRAM")
  .assets %s : ALIGN(8)
  {
    __assets_start = ABSOLUTE(.);
    *(.rodata.*13femtochess_ui*SLINT_EMBEDDED_RESOURCE_*6GLYPHS5GDATA*4DATA)
    __glyph_end = ABSOLUTE(.);
""" % ("(NOLOAD)" if packed else "")
    for name, size in TABLES.items():
        ext += f"""
    . = ALIGN(8);
    __start_{name} = ABSOLUTE(.);
    *(.rodata.*{name})
    ASSERT(ABSOLUTE(.) - __start_{name} == {size}, "unexpected {name}");
"""
    ext += """
    __assets_end = ABSOLUTE(.);
    . = ALIGN(128);
    _ext_ram_noinit_end = ABSOLUTE(.);
  } > ext_ram_seg
"""
    anchor = "  .flash.rodata : ALIGN(0x10)"
    source = replace_once(source, anchor, ext + anchor)
    # Restore the original alignment before IDF starts e.g. its libc
    # clock array. Its start symbol precedes the first input's alignment.
    return replace_once(
        source,
        "_flash_rodata_start = ABSOLUTE(.);",
        """
    _flash_rodata_start = ABSOLUTE(.);
    __metrics_start = ABSOLUTE(.);
    *(.rodata.*13femtochess_ui*SLINT_EMBEDDED_RESOURCE_*6GLYPHS5GDATA)
    __metrics_end = ABSOLUTE(.);
    __packed_start = ABSOLUTE(.);
    KEEP(*(.femto_packed))
    __packed_end = ABSOLUTE(.);
    . = ALIGN(16);""",
    )


def encode(data: bytes, metrics: bytes, base: int, glyph_end: int, zstd: bool) -> bytes:
    # i-slint-common BitmapGlyph on RV32: five i16s, padding, (ptr, len).
    # Read the actual dimensions instead of assuming a font size or order.
    glyphs = []
    for w, h, addr, size in struct.iter_unpack("<4xhh4xII", metrics):
        if size:
            if size != w * h + 1 or not (0 < w < 256 and 0 < h < 256):
                raise ValueError("unexpected Slint SDF format")
            glyphs.append((addr, w, h))
    rows = bytearray()
    delta = bytearray(data)
    cursor = 0
    for addr, w, h in sorted(glyphs):
        if addr != base + cursor:
            raise ValueError("SDF data must exactly cover the glyph area")
        rows.extend((w, h))
        for i in range(cursor + w, cursor + w * h):
            delta[i] = (data[i] - data[i - w]) & 255
        cursor += w * h + 1
    if not cursor or cursor + base != glyph_end:
        raise ValueError("missing SDF data")
    if zstd:
        stream = subprocess.check_output(["zstd", "-q", "-19", "--zstd=wlog=17", "-c"], input=delta)
    else:
        stream = zlib.compress(delta, 9)
    return struct.pack("<II", zlib.crc32(data), len(rows)) + rows + stream


def link(args: list[str], work: Path) -> None:
    gcc_arg = next(a for a in args if a.startswith("--femto-gcc="))
    args.remove(gcc_arg)
    gcc = gcc_arg.split("=", 1)[1]
    zstd = "--femto-zstd" in args
    if zstd:
        args.remove("--femto-zstd")
    source = Path("esp-idf/esp_system/ld/sections.ld").read_text()
    ld = work / "sections.ld"
    args[args.index("sections.ld")] = str(ld)
    output = args.index("-o") + 1
    first = work / "raw.elf"
    ld.write_text(script(source, False))
    raw = args.copy()
    raw[output] = str(first)
    subprocess.run([gcc, *raw], check=True)

    def tool(name: str) -> str:
        return str(Path(gcc).with_name("riscv32-esp-elf-" + name))

    def symbols(elf: Path) -> dict[str, int]:
        result = {}
        for line in subprocess.check_output([tool("nm"), elf], text=True).splitlines():
            fields = line.split()
            if len(fields) == 3 and fields[1] == "A":
                result[fields[2]] = int(fields[0], 16)
        return result

    def section(name: str) -> bytes:
        dump = work / name
        subprocess.run([tool("objcopy"), "-O", "binary", "-j", name, first, dump], check=True)
        return dump.read_bytes()

    syms = symbols(first)
    base = syms["__assets_start"]
    data = section(".assets")[: syms["__assets_end"] - base]
    offset = syms["_flash_rodata_start"]
    metrics = section(".flash.rodata")[
        syms["__metrics_start"] - offset : syms["__metrics_end"] - offset
    ]
    blob = encode(data, metrics, base, syms["__glyph_end"], zstd)
    path = work / "data.bin"
    path.write_bytes(blob)
    obj = work / "data.o"
    subprocess.run(
        [gcc, "-march=rv32imafc", "-mabi=ilp32f", "-c", "-x", "assembler", "-o", obj, "-"],
        input=f'.section .femto_packed,"a"\n.incbin "{path}"\n',
        text=True,
        check=True,
    )
    ld.write_text(script(source, True))
    subprocess.run([gcc, *args, obj], check=True)
    final = symbols(Path(args[output]))
    for key in [
        "__assets_start",
        "__assets_end",
        "__glyph_end",
        "__metrics_end",
        *("__start_" + name for name in TABLES),
    ]:
        if syms[key] != final[key]:
            raise ValueError(f"resource layout changed for {key}")
    if final["_esp_libc_clock_array_start"] % 4:
        raise ValueError("misaligned IDF clock array")
    if final["__packed_end"] - final["__packed_start"] != len(blob):
        raise ValueError("incomplete asset payload")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        link(sys.argv[1:], Path(tmp))
