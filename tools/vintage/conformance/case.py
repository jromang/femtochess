"""What record.py asks MAME: a processor, and the instructions to run on it."""

import random
from collections.abc import Callable, Iterator
from dataclasses import dataclass, field

Place = tuple[str, int]


@dataclass
class Case:
    """One instruction (or a few) and the state it starts from.

    What it reads that `memory` does not give is made up by record.lua, and written down.
    """

    name: str
    registers: dict[str, int]
    memory: dict[Place, int]
    steps: int = 1
    # The registers of an instruction to run before the case's, for what MAME sets only by running
    # one (a register bank's place).
    lead: dict[str, int] = field(default_factory=dict)
    # What MAME must show before the case, or it is not kept.
    at: dict[str, int] = field(default_factory=dict)
    # The bits a made-up value may have, by space.
    masks: dict[str, int] = field(default_factory=dict)
    seed: int = 0


@dataclass
class Core:
    """A processor in a machine of MAME's."""

    name: str
    machine: list[str]
    clock: int
    clocks_per_cycle: int
    # MAME's names of the registers to keep, and the tests' names. A saved variable has an @ before
    # its name, and its place in an array after a #.
    registers: dict[str, str]
    cases: Callable[[random.Random], Iterator[Case]]
    # MAME's address spaces that the instructions use, and the tests' names.
    spaces: dict[str, str] = field(default_factory=lambda: {"program": "ram"})
    tag: str = ":maincpu"
    # Whether a place belongs to the chip's peripherals or to its board: no vector touches one.
    outside: Callable[[str, int], bool] = lambda _space, _address: False
    # Internal memory that the processor reaches without its bus: written before each case, the
    # places it does not give being 0, and read after it. By MAME's space, its length.
    inside: dict[str, int] = field(default_factory=dict)
    # MAME's names of what the cases set and the tests do not look at.
    hidden: list[str] = field(default_factory=list)
    # Cycles that no instruction takes, only an interrupt: a case that long is not kept.
    too_long: int | None = None
    # Changes the registers read after a case, before they are kept.
    settle: Callable[[dict[str, int]], None] = lambda _after: None
    # For a processor that keeps the next opcode, a no-operation for it to read before a case.
    filler: int | None = None
    # Whether the clocks MAME counts are to be compared.
    timed: bool = True
    # Vectors of each kind, and how many times more cases to try for them.
    each: int = 8
    spares: int = 12


def value(source: random.Random, bits: int) -> int:
    """A number, often one at an edge."""
    top = 1 << bits
    if source.random() < 0.4:
        edges = [0, 1, top // 2 - 1, top // 2, top - 1, top - 2, 0x0F & (top - 1), 0x10 % top]
        return source.choice(edges)
    return source.randrange(top)


def bits(source: random.Random, pattern: str) -> int:
    """A word of a pattern: `0` and `1` as they are, anything else at random."""
    return int("".join(c if c in "01" else source.choice("01") for c in pattern), 2)


def words(
    at: int, *code: int, big: bool, size: int = 2, space: str = "program"
) -> dict[Place, int]:
    """The words of a program at an address, byte by byte."""
    order = "big" if big else "little"
    data = b"".join(word.to_bytes(size, order) for word in code)
    return {(space, at + i): byte for i, byte in enumerate(data)}
