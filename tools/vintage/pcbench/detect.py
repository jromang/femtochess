"""Recognise the four changed squares after a legal opening pair."""

from dataclasses import dataclass

from .pc import PC, Bounds

# The probe sends 12 x 12 interior pixels per square, in scanline order.
INDICES = {
    chr(97 + file) + str(8 - rank): tuple(
        (rank * 12 + y) * 96 + file * 12 + x for y in range(12) for x in range(12)
    )
    for rank in range(8)
    for file in range(8)
}
# The two white openings leave all twenty initial black replies legal.
REPLIES = [f"{file}7{file}{rank}" for file in "abcdefgh" for rank in "65"]
REPLIES.extend(("b8a6", "b8c6", "g8f6", "g8h6"))


def reply(before: bytes, after: bytes, move: str, game: str) -> str | None:
    if before == after:
        return None
    old, new = memoryview(before).cast("I"), memoryview(after).cast("I")
    if len(old) != 96**2 or len(new) != len(old):
        raise ValueError("Incomplete board samples")
    changed = {
        square
        for square, indices in INDICES.items()
        if sum(old[i] != new[i] for i in indices) >= 13
    }
    # Colossus starts with a hand cursor on e4 even when moving the knight.
    if game == "colossus" and move == "b1a3":
        changed.discard("e4")
    if len(changed) != 4 or not {move[:2], move[2:]} <= changed:
        return None
    return next((r for r in REPLIES if {r[:2], r[2:]} <= changed), None)


def lit(vm: PC, bounds: Bounds) -> int:
    return sum(bool(pixel) for pixel in memoryview(vm.samples(bounds)).cast("I"))


@dataclass(frozen=True)
class Marker:
    label: Bounds
    digit: Bounds
    expected: int

    def thinking(self, vm: PC) -> bool:
        return lit(vm, self.label) > 1000

    def at_depth(self, vm: PC) -> bool:
        return lit(vm, self.digit) == self.expected


# Counts of lit samples in the VGA glyphs for Rex's black "4 PLY" and
# Comet's "Search Ply: 2". The Comet label covers the end of "searching"
# which is blank during "waiting". Rex flashes THINKING in reverse video.
REX_CGA = Marker((104, 126, 64, 8), (176, 102, 8, 8), 3744)
MARKERS = {
    "rex230": Marker((104, 161, 64, 10), (176, 119, 8, 10), 3024),
    "comet": Marker((376, 21, 16, 12), (528, 21, 8, 12), 2400),
}
