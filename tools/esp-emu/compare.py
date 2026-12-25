#!/usr/bin/env python3
"""Compares a frame captured from the emulated panel (`frames.py`'s PNG) with the PC's drawing of
the same screen (a PPM, as `cargo run --release -p femtochess-ui --example start_screen FILE.ppm
--turned` writes it), pixel by pixel in RGB565, the panel's format (both sides widen it to 8 bits
a colour their own way).

  compare.py FRAME.png PC.ppm [--turn]   # --turn: the PC's frame turned by 180° first

Prints the pixels that differ and their bounding box; exit status 0 when none does.
"""

import argparse
import struct
import sys
import zlib


def png_pixels(path: str) -> tuple[int, int, bytes]:
    """A PNG of 8-bit RGB rows with filter 0 (as esp-emulator's cosim_tcp writes them)."""
    data = open(path, "rb").read()
    at, idat, width, height = 8, b"", 0, 0
    while at < len(data):
        length = struct.unpack(">I", data[at : at + 4])[0]
        kind, body = data[at + 4 : at + 8], data[at + 8 : at + 8 + length]
        at += 12 + length
        if kind == b"IHDR":
            width, height, depth, colour = struct.unpack(">IIBB", body[:10])
            if (depth, colour) != (8, 2):
                sys.exit(f"{path}: not 8-bit RGB")
        elif kind == b"IDAT":
            idat += body
    raw = zlib.decompress(idat)
    stride = width * 3 + 1
    rows = []
    for y in range(height):
        row = raw[y * stride : (y + 1) * stride]
        if row[0] != 0:
            sys.exit(f"{path}: row {y} filtered ({row[0]}), which this reader does not undo")
        rows.append(row[1:])
    return width, height, b"".join(rows)


def ppm_pixels(path: str) -> tuple[int, int, bytes]:
    data = open(path, "rb").read()
    fields, at = [], 0
    while len(fields) < 4:
        while data[at : at + 1].isspace():
            at += 1
        end = at
        while not data[end : end + 1].isspace():
            end += 1
        fields.append(data[at:end])
        at = end
    at += 1
    if fields[0] != b"P6" or fields[3] != b"255":
        sys.exit(f"{path}: not a P6 PPM of 8 bits")
    width, height = int(fields[1]), int(fields[2])
    return width, height, data[at : at + width * height * 3]


def rgb565(pixels: bytes) -> list[tuple[int, int, int]]:
    return [
        (pixels[i] >> 3, pixels[i + 1] >> 2, pixels[i + 2] >> 3) for i in range(0, len(pixels), 3)
    ]


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("frame")
    ap.add_argument("pc")
    ap.add_argument("--turn", action="store_true", help="turn the PC's frame by 180° first")
    args = ap.parse_args()
    w1, h1, a = png_pixels(args.frame)
    w2, h2, b = ppm_pixels(args.pc)
    if (w1, h1) != (w2, h2):
        sys.exit(f"sizes differ: {w1}x{h1} and {w2}x{h2}")
    a, b = rgb565(a), rgb565(b)
    if args.turn:
        b.reverse()
    differ = [i for i, (p, q) in enumerate(zip(a, b)) if p != q]
    if not differ:
        print(f"{args.frame}: the same {w1}x{h1} pixels as {args.pc}")
        return
    xs, ys = [i % w1 for i in differ], [i // w1 for i in differ]
    print(
        f"{args.frame}: {len(differ)} of {w1 * h1} pixels differ from {args.pc}, "
        f"within x {min(xs)}..{max(xs)}, y {min(ys)}..{max(ys)}"
    )
    sys.exit(1)


if __name__ == "__main__":
    main()
