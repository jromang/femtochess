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
import zipfile

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

sys.path.append(str(pathlib.Path(__file__).resolve().parents[1]))
from femtotools import CACHE, ROOT, download

COMMIT = "97b86ff6f36da243cc5de16185f9e82eebec2970"
BASE = f"https://raw.githubusercontent.com/google/fonts/{COMMIT}/ofl"
DEJAVU = (
    "https://github.com/dejavu-fonts/dejavu-fonts/releases/download/version_2_37/"
    "dejavu-fonts-ttf-2.37.zip"
)
NOTO = "notosans/NotoSans%5Bwdth,wght%5D.ttf"
NOTO_SYMBOLS = "notosanssymbols2/NotoSansSymbols2-Regular.ttf"
NOTO_LICENCE = "notosans/OFL.txt"
SHA256 = {
    NOTO: "bfb7bb691513f12e734dc346c03a03f784912432d7e3fa8e56efcf906fe86b3d",
    NOTO_SYMBOLS: "7d5fb73b7ca67a6798101741f5d280a3d016a56a197afcd4199dbb57b4b82a21",
    NOTO_LICENCE: "cee9892f9f0cc8fe882c9e9537ee6a89621d86ee7ceaf70b02e2b2b1c25c061a",
    DEJAVU: "7576310b219e04159d35ff61dd4a4ec4cdba4f35c00e002a136f00e96a908b0a",
}
OUT = ROOT / "crates/ui/ui/fonts"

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
    ("NotoSans-Regular.ttf", NOTO, 400, TEXT),
    ("NotoSans-SemiBold.ttf", NOTO, 600, TEXT),
    ("NotoSans-Bold.ttf", NOTO, 700, TEXT),
    ("DejaVuSansMono.ttf", "dejavu:DejaVuSansMono.ttf", None, TEXT + FIGURINES),
    ("DejaVuSansMono-Bold.ttf", "dejavu:DejaVuSansMono-Bold.ttf", None, TEXT + FIGURINES),
    (
        "NotoSansSymbols2-Regular.ttf",
        NOTO_SYMBOLS,
        None,
        SYMBOLS,
    ),
]


def pinned(url: str, sha256: str) -> bytes:
    """What `url` holds, kept in the cache under its hash."""
    kept = CACHE / "fonts" / sha256
    return (kept if kept.is_file() else download(url, kept, sha256)).read_bytes()


def fetch(path: str, cache: dict) -> bytes:
    """A file of google/fonts' `ofl/`, or `dejavu:NAME` from DejaVu's archive."""
    if path not in cache:
        if path.startswith("dejavu:"):
            if "dejavu" not in cache:
                cache["dejavu"] = zipfile.ZipFile(io.BytesIO(pinned(DEJAVU, SHA256[DEJAVU])))
            archive = cache["dejavu"]
            name = path.removeprefix("dejavu:")
            member = next(m for m in archive.namelist() if m.endswith(f"/{name}"))
            cache[path] = archive.read(member)
        else:
            cache[path] = pinned(f"{BASE}/{path}", SHA256[path])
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
    (OUT / "OFL.txt").write_bytes(fetch(NOTO_LICENCE, cache))
    (OUT / "DejaVu-LICENSE.txt").write_bytes(fetch("dejavu:LICENSE", cache))
    return 0


if __name__ == "__main__":
    sys.exit(main())
