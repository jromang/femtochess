"""Run from boards/corep4x with python3 -m unittest test_pack."""

import struct
import tempfile
import unittest
import zlib
from pathlib import Path

import pack
import pyzstd as z
from size_report import verify_archive


class Payload(unittest.TestCase):
    # Two SDF glyphs in the opposite order from the font's character map.
    # Include wrapping differences, nonzero trailing bytes and table data.
    base = 0x48200000
    glyphs = bytes([255, 0, 0, 255, 5, 90, 12, 9, 0, 254, 21])
    original = glyphs + b"\0" * 5 + bytes(range(256)) * 30

    def glyph(self, offset: int, width: int, height: int) -> bytes:
        return struct.pack("<4xhh4xII", width, height, self.base + offset, width * height + 1)

    def test_round_trip(self) -> None:
        metrics = self.glyph(7, 1, 3) + bytes(20) + self.glyph(0, 2, 3)
        header, raw = pack.filtered(self.original, metrics, self.base, self.base + len(self.glyphs))
        crc, n = struct.unpack_from("<II", header)
        self.assertEqual(header[8 : 8 + n], bytes([2, 3, 1, 3]))
        self.assertEqual(raw[:11], bytes([255, 0, 1, 255, 5, 91, 12, 9, 247, 254, 21]))
        self.assertEqual(raw[11:], self.original[11:])
        self.assertEqual(crc, zlib.crc32(self.original))

        texts = pack.sources()
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "assets.zst"
            pack.encode(path, header, raw, texts)
            blob = path.read_bytes()
            pack.encode(path, header, raw, texts)
            self.assertEqual(blob, path.read_bytes())
        args = (len(self.original), len(self.glyphs), texts)
        self.assertEqual(verify_archive(blob, *args), self.original)
        damaged = bytearray(blob)
        for _ in range(len(texts) + 2):
            length = z.get_frame_size(damaged)
            at = len(blob) - len(damaged) + length - 1
            with self.assertRaises((ValueError, z.ZstdError)):
                verify_archive(blob[:at] + bytes([blob[at] ^ 1]) + blob[at + 1 :], *args)
            del damaged[:length]
        for broken in [blob[:-1], blob[: -len(damaged)], blob + b"\0"]:
            with self.assertRaises((ValueError, z.SeekableFormatError)):
                verify_archive(broken, *args)

    def test_reject_incomplete_or_relocated_raster(self) -> None:
        for metrics in [bytes(20), self.glyph(1, 2, 3), self.glyph(0, 2, 3)]:
            with self.assertRaises(ValueError):
                pack.filtered(self.original, metrics, self.base, self.base + len(self.glyphs))


def tiny_archive(path: Path) -> None:
    """Regenerate crates/board-logic/tests/data/glyphs.zst for offline tests."""
    fonts = Payload()
    header, delta = pack.filtered(
        fonts.glyphs,
        fonts.glyph(7, 1, 3) + fonts.glyph(0, 2, 3),
        fonts.base,
        fonts.base + len(fonts.glyphs),
    )
    pack.encode(path, header, delta, {"en": b"ab" * 256, "fr": b"cd" * 256})


def rust_fixture(fault: str) -> bytes:
    """Keep the original raster and its coverage beside the PC decoder's test input."""
    fonts = Payload()
    metrics = fonts.glyph(7, 1, 3) + fonts.glyph(0, 2, 3)
    header, delta = pack.filtered(
        fonts.original, metrics, fonts.base, fonts.base + len(fonts.glyphs)
    )
    texts = pack.sources()
    if fault == "crc":
        header = bytes([header[0] ^ 1]) + header[1:]
    elif fault == "utf8":
        texts["fr"] += b"\xff"
    elif fault != "valid":
        raise ValueError(fault)
    with tempfile.TemporaryDirectory() as work:
        path = Path(work) / "assets.zst"
        pack.encode(path, header, delta, texts)
        return (
            struct.pack("<II", len(fonts.original), len(fonts.glyphs))
            + fonts.original
            + path.read_bytes()
        )


if __name__ == "__main__":
    unittest.main()
