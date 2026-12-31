"""86Box VGA coordinates (left, top, width, height) and AT keyboard scripts."""

from collections.abc import Iterator


def controls() -> list[str]:
    # Keep the original PC comparison groups stable as drivers join the catalogue.
    return list(CONTROL_BOARDS)


MOVES = ("e2e4", "b1a3")

CONTROL_BOARDS = {
    "centaur3": (176, 21, 448, 320),
    "colossus": (140, 45, 392, 328),
    "comet": (13, 66, 360, 240),
    "diogenes501": (16, 44, 320, 256),
    "fritz2": (24, 46, 320, 320),
    "genius1": (26, 34, 320, 224),
    "hiarcs1": (39, 38, 320, 240),
    "hiarcs71": (40, 65, 320, 320),
    "isichess25": (20, 52, 296, 288),
    "kallisto2": (20, 50, 360, 360),
    "mchess171": (9, 9, 376, 320),
    "nero53": (130, 48, 400, 400),
    "nimzo35": (15, 54, 320, 320),
    "psion213": (326, 82, 320, 288),
    "rebel12": (31, 33, 352, 352),
    "rex230": (294, 26, 352, 240),
    "socrates95": (28, 12, 384, 288),
    "tiger10": (26, 37, 256, 256),
    "wchess105": (28, 23, 384, 384),
    "zarkov304": (16, 36, 432, 400),
    "zeus31": (28, 29, 384, 384),
}
BOARDS = {
    **CONTROL_BOARDS,
    "mcp8": (29, 32, 376, 376),
    "genius3": (26, 34, 320, 320),
    "genius5": (26, 34, 320, 320),
    "fritz3": (24, 46, 320, 320),
    "cstal": (438, 22, 200, 200),
    "rebel8": (30, 34, 352, 352),
    "rebel9": (30, 34, 352, 352),
    "rebel10": (31, 47, 352, 352),
    "tascbase": (26, 39, 320, 320),
    "mcp5": (23, 29, 376, 376),
    "gideon": (29, 29, 352, 352),
    "ccs": (220, 36, 424, 424),
    "gmchess": (24, 32, 472, 440),
    "cc2175": (264, 31, 384, 352),
    "cm2000": (16, 7, 480, 384),
    "cm3000": (28, 29, 448, 352),
    "battle": (106, 15, 448, 384),
    "cp2150": (20, 7, 392, 352),
    "cm2100": (28, 14, 480, 368),
    "sargon3": (279, 7, 432, 384),
    "sargon4": (23, 56, 400, 336),
    "sargon5": (23, 30, 432, 336),
    "hiarcs3": (40, 52, 320, 240),
    "hiarcs6": (40, 65, 320, 320),
}
for game, layout in (("genius2", "genius3"), ("mcp4", "mcp5"), ("rebel7", "rebel8")):
    BOARDS[game] = BOARDS[layout]
INSTANT = "alt right right right right right down enter"
COMET_START = "alt+p 500 "
COMET_DEPTH = "depth enter 2 enter"
COMET_RESTART = COMET_START + "an enter 4000 hash enter 3000 " + COMET_DEPTH
START = {
    "centaur3": "enter 1600 f4 l1 enter",
    "colossus": "ctrl+q 1500 ins 1500 ins",
    "hiarcs1": "alt right down enter",
    "rex230": "alt+l enter down down down down enter up enter",
    "genius1": "enter",
    "hiarcs71": INSTANT,
    "hiarcs3": INSTANT,
    "hiarcs6": INSTANT,
    "comet": COMET_START + COMET_DEPTH,
    "wchess105": "enter",
    "zeus31": "enter",
    "mchess171": "1",
    "tiger10": "enter",
    "kallisto2": "enter 2500",
    "rebel12": "space 6000 space 1500 f2 down right enter",
    "sargon3": "f10",
    "sargon4": "enter",
    "gmchess": "enter",
    "cc2175": "alt+d 4600",
    "cm2000": "enter",
    "cm3000": "enter",
    "battle": "enter 5500 f1 1400 right right 600 down down down enter 3000",
    "cp2150": "f1 6600 alt+d 900 up 400 enter 2600 alt+e 800 alt+f",
    "cm2100": "enter",
    "mcp8": "enter",
    "mcp5": "enter 6000 enter 5000",
    "genius3": "enter",
    "genius5": "enter",
    "rebel8": "space 12000 space 16000",
    "rebel9": "space 12000 space 16000",
    "rebel10": "space 12000 space 16000",
}
START["mcp4"] = START["mcp5"]
START["genius2"] = "66000 enter"
START["rebel7"] = START["rebel8"] + " f2 2400 down 2000 right 2000 enter 4200"
MOUSE = {"fritz2", "fritz3", "cstal", "zeus31", "tascbase"}
# SARGON4.DEF uses absolute paths on the guest hard drive.
SARGON_DIR = r"CHESS\SARGON\V4"
SARGON_INSTALL = "\r\n".join(
    [
        "md CHESS",
        r"md CHESS\SARGON",
        f"md {SARGON_DIR}",
        rf"md {SARGON_DIR}\MOODS",
        rf"md {SARGON_DIR}\SETS",
        rf"copy MOODS\DEFAULT.MOO {SARGON_DIR}\MOODS",
        rf"copy SETS\2D*.* {SARGON_DIR}\SETS",
        f"copy B000.BOK {SARGON_DIR}",
        f"copy DEFALT.SGN {SARGON_DIR}",
        f"copy *.PAK {SARGON_DIR}",
        "sargon4",
    ]
)

COMMAND = {
    "sargon3": "sargon3 -g",
    "sargon4": SARGON_INSTALL,
    "ccs": "chess",
    "gmchess": "gmchess",
    "cc2175": "chess106",
    "cm2000": "cm",
    "cm3000": "cm",
    "battle": "chess",
    "cp2150": "cp2150",
    "cm2100": "cm2100",
    "genius2": "cg2",
    "mcp4": "mcp4",
    # Direct entry into MCP8.EXE skips the installed game's start-up helpers.
    "mcp8": "C.BAT",
    "rebel7": "rebel7 W6",
    "wchess105": "wchess -h1048576",
    "kallisto2": "k2 N",
    "hiarcs71": "hiarcs71 -s",
    "hiarcs3": "hiarcs -s",
    "hiarcs6": "hiarcs -s",
    "genius5": "cg5",
    "genius3": "cg3",
    "fritz2": "fritz2 /X",
    "fritz3": "fritz3 /X",
    "cstal": "chess",
}
BOOKS = {
    "isichess25": ["OPENBOOK.ISX", "OPENBOOK.ISI"],
    "rex230": ["REX.BOK"],
    "comet": ["COMET.SBK", "COMET.LBK", "COMET.HBK", "GRUENF.BOK"],
    "rebel12": ["BOOKS/REBEL.MVS"],
}
ENTER = {
    "zeus31",
    "hiarcs71",
    "mchess171",
    "rex230",
    "nimzo35",
    "zarkov304",
    "hiarcs1",
    "tiger10",
    "socrates95",
    "centaur3",
    "mcp4",
    "mcp5",
    "hiarcs3",
    "hiarcs6",
    "cm2100",
    "cm3000",
    "cm2000",
    "cc2175",
    "gmchess",
    "sargon3",
    "sargon4",
    "sargon5",
}


def move_keys(game: str, move: str) -> str:
    if game == "ccs":
        return "shift+n a3 enter" if move == "b1a3" else "e4 enter"
    if game in {"psion213", "nero53"}:
        x = y = 0
        keys = ["left", "down"] * 7
        for square in [move[:2], move[2:]]:
            i, j = ord(square[0]) - ord("a"), int(square[1]) - 1
            keys += ["right" if i > x else "left"] * abs(x - i)
            keys += ["up" if j > y else "down"] * abs(y - j)
            keys.append("enter")
            x, y = i, j
        return " ".join(keys)
    if game in {"battle", "colossus"}:
        return move[:2] + " enter " + move[2:] + " enter"
    if game == "rebel9":
        # Enter activates the board cursor at e2. Move it before selecting a piece.
        keys = (
            "left right enter up up" if move == "e2e4" else "left left left down enter left up up"
        )
        return " 700 ".join(("enter " + keys + " enter").split())
    if game.startswith("rebel"):
        return " 2500 ".join(move)
    return move + (" enter" if game in ENTER else "")


def codes(script: str) -> Iterator[int | list[int]]:
    keys = {
        "enter": 28,
        "left": 0x14B,
        "down": 0x150,
        "up": 0x148,
        "right": 0x14D,
        "ins": 0x152,
        "alt": 56,
        "ctrl": 29,
        "shift": 42,
        "space": 57,
        "f1": 59,
        "f2": 60,
        "f4": 62,
        "f10": 68,
    }
    for offset, row in [(2, "1234567890"), (16, "qwertyuiop"), (30, "asdfghjkl"), (44, "zxcvbnm")]:
        keys.update({c: offset + i for i, c in enumerate(row)})
    for token in script.split():
        if token.isdigit() and len(token) > 2:
            yield int(token)
        elif "+" in token:
            yield [keys[k] for k in token.split("+")]
        elif token in keys:
            yield [keys[token]]
        else:
            for c in token:
                yield [keys[c]]
