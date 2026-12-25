# /// script
# requires-python = ">=3.11"
# dependencies = ["fonttools>=4.55"]
# ///
"""The screens' fonts, cut down to the characters FemtoChess shows: Noto Sans (400, 600, 700) and
Noto Sans Symbols 2 for the pieces on the boards, from Google Fonts at a pinned commit (SIL Open
Font License); DejaVu Sans Mono (400, 700) for the clocks and the notation, with its chess
figurines, from its 2.37 release (Bitstream Vera licence, changes in the public domain). The
boards and the simulator bundle the result (crates/ui/ui/fonts/), so that nothing depends on the
fonts of the machine.

    uv run tools/fonts/subset.py
"""

import io
import pathlib
import sys
import urllib.request
import zipfile

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

COMMIT = "97b86ff6f36da243cc5de16185f9e82eebec2970"
BASE = f"https://raw.githubusercontent.com/google/fonts/{COMMIT}/ofl"
DEJAVU = (
    "https://github.com/dejavu-fonts/dejavu-fonts/releases/download/version_2_37/"
    "dejavu-fonts-ttf-2.37.zip"
)
OUT = pathlib.Path(__file__).resolve().parents[2] / "crates" / "ui" / "ui" / "fonts"

# Latin for English, French and German, the opening names and players' names; punctuation,
# arrows, the minus sign of the screens and the "about" of the vintage machines' ratings (≈).
TEXT = [
    (0x20, 0x7E),
    (0xA0, 0xFF),
    (0x100, 0x17F),
    (0x1E9E, 0x1E9E),
    (0x2010, 0x2027),
    (0x2030, 0x203A),
    (0x20AC, 0x20AC),
    (0x2190, 0x2195),
    (0x2212, 0x2212),
    (0x2248, 0x2248),
]
# The pieces, and the small shapes and arrows of the screens.
SYMBOLS = [(0x2190, 0x21FF), (0x25A0, 0x25FF), (0x2654, 0x265F)]
# The notation's figurines ("♘f3"), in the clocks' font.
FIGURINES = [(0x2654, 0x265F)]

FONTS = [
    # (file, source, weight, characters)
    ("NotoSans-Regular.ttf", "notosans/NotoSans%5Bwdth,wght%5D.ttf", 400, TEXT),
    ("NotoSans-SemiBold.ttf", "notosans/NotoSans%5Bwdth,wght%5D.ttf", 600, TEXT),
    ("NotoSans-Bold.ttf", "notosans/NotoSans%5Bwdth,wght%5D.ttf", 700, TEXT),
    ("DejaVuSansMono.ttf", "dejavu:DejaVuSansMono.ttf", None, TEXT + FIGURINES),
    ("DejaVuSansMono-Bold.ttf", "dejavu:DejaVuSansMono-Bold.ttf", None, TEXT + FIGURINES),
    (
        "NotoSansSymbols2-Regular.ttf",
        "notosanssymbols2/NotoSansSymbols2-Regular.ttf",
        None,
        SYMBOLS,
    ),
]


def download(url: str) -> bytes:
    with urllib.request.urlopen(url) as response:
        return response.read()


def fetch(path: str, cache: dict) -> bytes:
    """A file of google/fonts' `ofl/`, or `dejavu:NAME` from DejaVu's archive."""
    if path not in cache:
        if path.startswith("dejavu:"):
            if "dejavu" not in cache:
                cache["dejavu"] = zipfile.ZipFile(io.BytesIO(download(DEJAVU)))
            archive = cache["dejavu"]
            name = path.removeprefix("dejavu:")
            member = next(m for m in archive.namelist() if m.endswith(f"/{name}"))
            cache[path] = archive.read(member)
        else:
            cache[path] = download(f"{BASE}/{path}")
    return cache[path]


def main() -> int:
    OUT.mkdir(parents=True, exist_ok=True)
    cache: dict = {}
    for name, source, weight, ranges in FONTS:
        font = TTFont(io.BytesIO(fetch(source, cache)))
        if weight is not None:
            font = instancer.instantiateVariableFont(
                font, {"wght": weight, "wdth": 100}, updateFontNames=True
            )
        options = subset.Options()
        options.hinting = False
        options.layout_features = ["kern", "liga", "calt", "ccmp", "locl", "mark", "mkmk"]
        options.name_IDs = ["*"]
        options.name_languages = ["*"]
        options.notdef_outline = True
        subsetter = subset.Subsetter(options)
        subsetter.populate(unicodes=[c for lo, hi in ranges for c in range(lo, hi + 1)])
        subsetter.subset(font)
        target = OUT / name
        font.save(target)
        names = font["name"]
        family = names.getDebugName(16) or names.getDebugName(1)
        print(
            f"{name}: {family}, weight {font['OS/2'].usWeightClass}, "
            f"{len(font.getBestCmap())} characters, {target.stat().st_size} bytes"
        )
    (OUT / "OFL.txt").write_bytes(fetch("notosans/OFL.txt", cache))
    (OUT / "DejaVu-LICENSE.txt").write_bytes(fetch("dejavu:LICENSE", cache))
    return 0


if __name__ == "__main__":
    sys.exit(main())
