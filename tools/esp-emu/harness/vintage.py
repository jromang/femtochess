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
AFTER_E4 = {"feagv10": ["e7e6", "d7d5", "d7d5"]}
# The Genius 68030's (`--genius`), after 1. e4.
GENIUS = ["e7e5", "e5d4", "b8c6"]


def m68k(*replies: str) -> Machine:
    return Machine(list(replies), "68k", sram_loop=True)


def h8(*replies: str) -> Machine:
    return Machine(list(replies), "H8")


def interpreted(*replies: str) -> Machine:
    return Machine(list(replies))


MACHINES = {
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
