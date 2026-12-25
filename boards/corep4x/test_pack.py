"""Run from boards/corep4x with python3 -m unittest test_pack."""

import shutil
import struct
import subprocess
import unittest
import zlib

import pack


class Payload(unittest.TestCase):
    # Two SDF glyphs in the opposite order from the font's character map.
    # Include wrapping differences, nonzero trailing bytes and table data.
    base = 0x48200000
    glyphs = bytes([255, 0, 0, 255, 5, 90, 12, 9, 0, 254, 21])
    original = glyphs + b"\0" * 5 + bytes(range(256)) * 30

    def glyph(self, offset: int, width: int, height: int) -> bytes:
        return struct.pack("<4xhh4xII", width, height, self.base + offset, width * height + 1)

    def verify(self, zstd: bool) -> None:
        metrics = self.glyph(7, 1, 3) + bytes(20) + self.glyph(0, 2, 3)
        blob = pack.encode(self.original, metrics, self.base, self.base + len(self.glyphs), zstd)
        crc, n = struct.unpack_from("<II", blob)
        self.assertEqual(blob[8 : 8 + n], bytes([2, 3, 1, 3]))
        stream = blob[8 + n :]
        raw = (
            subprocess.check_output(["zstd", "-qdc"], input=stream)
            if zstd
            else zlib.decompress(stream)
        )
        self.assertEqual(raw[:11], bytes([255, 0, 1, 255, 5, 91, 12, 9, 247, 254, 21]))
        self.assertEqual(raw[11:], self.original[11:])
        self.assertEqual(crc, zlib.crc32(self.original))

    def test_deflate(self) -> None:
        self.verify(False)

    @unittest.skipUnless(shutil.which("zstd"), "requires zstd")
    def test_zstd(self) -> None:
        self.verify(True)

    def test_reject_incomplete_or_relocated_raster(self) -> None:
        for metrics in [bytes(20), self.glyph(1, 2, 3), self.glyph(0, 2, 3)]:
            with self.assertRaises(ValueError):
                pack.encode(self.original, metrics, self.base, self.base + len(self.glyphs), False)


if __name__ == "__main__":
    unittest.main()
