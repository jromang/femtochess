"""The vintage machines' runs: the replies of their reference games, and the line that says their
code was translated and linked."""

from dataclasses import dataclass


@dataclass(frozen=True)
class Machine:
    """A set the game's scenario plays (`--vintage SET.ZIP`)."""

    # The replies to 1. Na3 and 2. d4, then, 2. d4 taken back, to 2. Nf3, from the interpreter: the
    # last one with the transposition table the machine has by then.
    after_na3: list[str]
    # The core whose linked code the log announces, if it has any.
    linked: str | None = None
    # Whether an SRAM loop is installed besides (`68k JIT: … bytes at SRAM offset …`).
    sram_loop: bool = False


# The replies after 1. e4 in place of 1. Na3.
AFTER_E4 = {
    "feagv10": ["e7e6", "d7d5", "d7d5"],
    "diogenes501": ["e7e6", "d7d5", "d7d5"],
    "centaur3": ["e7e6", "d7d5", "d7d5"],
    "colossus": ["e7e5", "e5d4", "b8c6"],
    "fritz2": ["e7e6", "d7d5", "d7d5"],
    "fritz3": ["d7d6", "c7c5", "g8f6"],
    "genius1": ["d7d6", "g8f6", "g7g6"],
    "cc2175": ["e7e5", "e5d4", "b8c6"],
    "gmchess": ["e7e5", "e5d4", "b8c6"],
    "cp2150": ["c7c6", "d7d5", "e7e6"],
    "ccs": ["c7c6", "d7d5", "d7d5"],
    "battle": ["c7c5", "c5d4", "e7e6"],
    "battle4000": ["b7b6", "c8b7", "e7e6"],
    "kgambit": ["c7c5", "c5d4", "b8c6"],
    "cm3000": ["e7e5", "e5d4", "g8f6"],
    "cm2000": ["b8c6", "d7d6", "g8f6"],
    "cm2100": ["e7e5", "e5d4", "b8c6"],
    "genius2": ["e7e5", "e5d4", "b8c6"],
    "genius3": ["e7e5", "e5d4", "b8c6"],
    "genius5": ["e7e5", "e5d4", "b8c6"],
    "gideon": ["c7c5", "c5d4", "d7d6"],
    "hiarcs3": ["e7e5", "e5d4", "b8c6"],
    "hiarcs6": ["c7c5", "c5d4", "e7e6"],
    "mcp4": ["e7e6", "d7d5", "d7d5"],
    "mcp5": ["e7e6", "d7d5", "d7d5"],
    "mcp8": ["e7e6", "d7d5", "d7d5"],
    "cstal": ["e7e5", "f8b4", "d7d6"],
    "tascbase": ["d7d5", "d5e4", "d5e4"],
    "hiarcs71": ["c7c5", "c5d4", "d7d6"],
    "isichess25": ["d7d5", "d5e4", "d5e4"],
    "kallisto2": ["e7e6", "f8b4", "b8c6"],
    "comet": ["e7e5", "e5d4", "b8c6"],
    "socrates95": ["e7e5", "e5d4", "g8f6"],
    "wchess105": ["e7e5", "b8c6", "b8c6"],
    "zeus31": ["e7e5", "e5d4", "b8c6"],
    "tiger10": ["e7e5", "e5d4", "b8c6"],
    "mchess171": ["e7e5", "e5d4", "b8c6"],
    "rebel7": ["c7c5", "c5d4", "d7d6"],
    "rebel8": ["e7e5", "e5d4", "b8c6"],
    "rebel9": ["e7e5", "e5d4", "b8c6"],
    "rebel10": ["e7e6", "d7d5", "d7d5"],
    "sargon3": ["g7g6", "f8g7", "f8g7"],
    "sargon4": ["e7e5", "e5d4", "b8c6"],
    "sargon5": ["c7c5", "c5d4", "b8c6"],
    "rebel12": ["d7d5", "d5e4", "d5e4"],
    "nimzo35": ["e7e5", "e5d4", "b8c6"],
    "hiarcs1": ["e7e5", "e5d4", "b8c6"],
    "nero53": ["e7e5", "e5d4", "b8c6"],
    "psion213": ["c7c5", "c5d4", "b8c6"],
    "kchess12": ["g8f6", "f6e4", "f6e4"],
    "kchess15": ["g8f6", "f6e4", "f6e4"],
    "kchess20": ["g8f6", "f6e4", "f6e4"],
    "kchess22": ["g8f6", "f6e4", "f6e4"],
    "siberian106": ["e7e5", "e5d4", "b8c6"],
    "siberian201": ["e7e5", "e5d4", "b8c6"],
    "siberian215": ["e7e5", "e5d4", "b8c6"],
    "wappler": ["e7e5", "b8c6", "b8c6"],
    "chess88": ["g8f6", "f6e4", "f6e4"],
    "mychess": ["e7e5", "e5d4", "b8c6"],
    "power53": ["e7e5", "e5d4", "b8c6"],
    "power60": ["c7c6", "d7d5", "d7d5"],
    "ychess108": ["g8f6", "f6e4", "f6e4"],
    "ychess109": ["g8f6", "f6e4", "f6e4"],
    "ychess110": ["g8f6", "f6e4", "f6e4"],
    "chessfiz14": ["c7c5", "c5d4", "g8f6"],
    "chessfiz16": ["c7c5", "c5d4", "g8f6"],
    "now100": ["d7d5", "d5e4", "d5e4"],
    "nova100": ["e7e5", "e5d4", "g8f6"],
    "nova111": ["e7e5", "e5d4", "b8c6"],
    "nova112": ["e7e5", "e5d4", "b8c6"],
    "wcc87": ["g8f6", "f6e4", "f6e4"],
    "quest31": ["d7d5", "d5e4", "d5e4"],
    "rex230": ["e7e5", "e5d4", "b8c6"],
    "zarkov304": ["e7e5", "b8c6", "b8c6"],
}
# The Genius 68030's (`--genius`), after 1. e4.
GENIUS = ["e7e5", "e5d4", "b8c6"]


def m68k(*replies: str) -> Machine:
    return Machine(list(replies), "68k", sram_loop=True)


def h8(*replies: str) -> Machine:
    return Machine(list(replies), "H8")


def i386(*replies: str) -> Machine:
    return Machine(list(replies), "386")


def interpreted(*replies: str) -> Machine:
    return Machine(list(replies))


MACHINES = {
    "diogenes501": interpreted("g8f6", "d7d5", "d7d5"),
    "fritz2": i386("e7e6", "f8a3", "f8a3"),
    "fritz3": i386("b8c6", "d7d5", "d7d5"),
    "genius1": i386("e7e5", "b8c6", "e5e4"),
    "cc2175": i386("d7d5", "e7e6", "e7e6"),
    "gmchess": i386("d7d5", "g8f6", "g8f6"),
    "cp2150": i386("g8f6", "e7e6", "d7d6"),
    "ccs": i386("d7d5", "e7e6", "e7e6"),
    "battle": i386("b8c6", "g8f6", "g8f6"),
    "battle4000": i386("d7d5", "e7e6", "e7e6"),
    "kgambit": i386("e7e5", "f8a3", "f8a3"),
    "cm3000": i386("d7d5", "g8f6", "e7e6"),
    "cm2000": i386("g8f6", "b8c6", "b8c6"),
    "cm2100": i386("g8f6", "b8c6", "b8c6"),
    "genius2": i386("e7e5", "b8c6", "e5e4"),
    "genius3": i386("e7e5", "b8c6", "e5e4"),
    "genius5": i386("e7e5", "e5d4", "e5e4"),
    "gideon": i386("d7d5", "g8f6", "g8f6"),
    "hiarcs3": i386("d7d5", "c8d7", "c8d7"),
    "hiarcs6": i386("e7e5", "b8c6", "b8c6"),
    "mcp4": i386("d7d5", "c8f5", "c8g4"),
    "mcp5": i386("d7d5", "c8f5", "c8g4"),
    "mcp8": i386("d7d5", "c8f5", "c8g4"),
    "cstal": i386("d7d5", "e7e6", "d5d4"),
    "tascbase": i386("d7d5", "g8f6", "e7e5"),
    "hiarcs71": i386("e7e5", "b8c6", "b8c6"),
    "isichess25": i386("e7e5", "f8a3", "e5e4"),
    "kallisto2": i386("e7e5", "e5d4", "f8a3"),
    "comet": i386("g8f6", "e7e6", "b8a6"),
    "socrates95": i386("g8f6", "d7d5", "b8c6"),
    "wchess105": i386("g8f6", "d7d5", "d7d5"),
    "zeus31": i386("g7g6", "e7e6", "c7c6"),
    "tiger10": i386("g8f6", "e7e6", "b8c6"),
    "mchess171": i386("d7d5", "g8f6", "g8f6"),
    "rebel7": i386("d7d5", "e7e6", "g8f6"),
    "rebel8": i386("d7d5", "g8f6", "g8f6"),
    "rebel9": i386("d7d5", "g8f6", "g8f6"),
    "rebel10": i386("d7d5", "g8f6", "g8f6"),
    "sargon3": i386("e7e6", "f8a3", "f8a3"),
    "sargon4": i386("b8c6", "e7e5", "e7e5"),
    "sargon5": i386("e7e5", "f8a3", "f8a3"),
    "rebel12": i386("d7d5", "e7e6", "b8c6"),
    "nimzo35": i386("e7e5", "e5d4", "e5e4"),
    "centaur3": interpreted("d7d5", "c7c5", "b8c6"),
    "colossus": interpreted("d7d5", "e7e6", "e7e6"),
    "hiarcs1": interpreted("e7e5", "b8c6", "b8c6"),
    "nero53": interpreted("b8c6", "g8f6", "g8f6"),
    "psion213": interpreted("e7e5", "e5d4", "e5e4"),
    "kchess12": i386("g8f6", "f6e4", "f6e4"),
    "kchess15": i386("g8f6", "f6e4", "f6e4"),
    "kchess20": i386("g8f6", "f6e4", "f6e4"),
    "kchess22": i386("g8f6", "f6e4", "f6e4"),
    "siberian106": i386("e7e5", "f8a3", "e5e4"),
    "siberian201": i386("e7e5", "f8a3", "f8a3"),
    "siberian215": i386("e7e5", "f8a3", "e5e4"),
    "wappler": i386("e7e5", "f8a3", "f8a3"),
    "chess88": i386("b8c6", "e7e5", "g8f6"),
    "mychess": i386("e7e5", "f8a3", "b8c6"),
    "power53": i386("g8f6", "d7d5", "d7d5"),
    "power60": i386("e7e5", "e5d4", "f8a3"),
    "ychess108": i386("e7e6", "f8a3", "f8a3"),
    "ychess109": i386("e7e6", "f8a3", "f8a3"),
    "ychess110": i386("e7e6", "f8a3", "f8a3"),
    "chessfiz14": i386("c7c5", "c5d4", "d7d5"),
    "chessfiz16": i386("c7c5", "c5d4", "d7d5"),
    "now100": i386("e7e5", "f8a3", "f8a3"),
    "nova100": i386("e7e5", "f8b4", "b8c6"),
    "nova111": i386("e7e5", "f8a3", "f8a3"),
    "nova112": i386("e7e5", "f8a3", "f8a3"),
    "wcc87": i386("d7d5", "d8d6", "d8d6"),
    "quest31": i386("e7e5", "f8a3", "e5e4"),
    "rex230": i386("e7e5", "f8a3", "b8c6"),
    "zarkov304": interpreted("d7d5", "c8f5", "c8f5"),
    "feagv5": interpreted("d7d5", "e7e6", "e7e6"),
    "feagv7": m68k("e7e6", "d7d5", "g8f6"),
    "feagv10": m68k("e7e6", "d7d5", "g8f6"),
    "feagv11": m68k("e7e6", "g8f6", "g8f6"),
    "lyon32t8": m68k("b8c6", "e7e5", "e7e5"),
    "berlinpl": m68k("g7g6", "f8g7", "f8g7"),
    "berl32t8p": m68k("b8c6", "e7e6", "e7e5"),
    "lond32t8": m68k("g7g6", "g8f6", "f8g7"),
    # The Designer runs linked RAM code without installing an SRAM loop.
    "fdes2325": Machine(["e7e6", "f8b4", "f8a3"], "68k"),
    "sdiamond": Machine(["d7d5", "e7e6", "g8f6"], "H8S"),
    "ssapphire": Machine(["d7d5", "e7e6", "g8f6"], "H8S"),
    "osa_bforce": h8("d7d5", "e7e6", "e7e6"),
    "diamond2": h8("d7d5", "e7e6", "e7e6"),
    "sapphire2": h8("e7e5", "f8b4", "f8a3"),
    "cougar": h8("e7e6", "g8f6", "d7d5"),
    "gk2100": h8("e7e6", "d7d5", "d7d5"),
    "mm6": h8("e7e6", "d7d5", "d7d5"),
    "atm18mcc": Machine(["b8c6", "e7e5", "d7d5"], "AVR8"),
    "cc2schach": Machine(["b8c6", "e7e5", "d7d5"], "AVR8"),
    "osa_sparc": Machine(["e7e5", "f8a3", "e5e4"], "SPARClite"),
    "osa_maestroa": interpreted("e7e5", "f8a3", "f8a3"),
    "osa_maestro": interpreted("e7e5", "e5d4", "f8a3"),
    "osa_analyst": interpreted("e7e5", "e5d4", "f8a3"),
    "cpchess2": interpreted("d7d5", "c8f5", "c8f5"),
    "pchess": interpreted("e7e5", "b8c6", "e5e4"),
    "mk12": interpreted("d7d5", "g8f6", "g8f6"),
    "electrio": interpreted("d7d5", "g8f6", "b8c6"),
    "pmicrodx": interpreted("d7d5", "e7e6", "b8c6"),
    "sjunior": interpreted("d7d5", "c7c6", "e7e6"),
    "sroyal": interpreted("d7d5", "b8c6", "b8c6"),
    "granada": interpreted("e7e5", "e5d4", "e5e4"),
    "supra": interpreted("e7e5", "e5d4", "e5e4"),
}
