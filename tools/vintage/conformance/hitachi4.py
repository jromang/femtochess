"""Hitachi's 4-bit processors: the HMCS40 and HMCS400 families."""

import random
from collections.abc import Iterator

from case import Case, Core, value

# ---- HMCS40 ----


def next_low(low: int) -> int:
    """The successor of the program counter's low six bits, a shift register."""
    feedback = int((low << 1 & 0x20) == (low & 0x20))
    feedback = {0x1F: 1, 0x3F: 0}.get(low, feedback)
    return (low << 1 | feedback) & 0x3F


def after(pc: int) -> int:
    return pc & ~0x3F | next_low(pc & 0x3F)


# By first and last opcode. Left out: what reads the pins (LAR, LBR, TD, TI0, TI1) and the pattern
# generator (P), whose output goes to the ports.
HMCS40_OPCODES = [
    *((0x000, 0x003), (0x004, 0x007), (0x008, 0x00B), (0x010, 0x01F), (0x020, 0x023)),
    *((0x024, 0x024), (0x030, 0x030), (0x034, 0x034), (0x040, 0x040), (0x045, 0x046)),
    *((0x04C, 0x04C), (0x04F, 0x050), (0x054, 0x054), (0x058, 0x058), (0x060, 0x060)),
    *((0x064, 0x064), (0x070, 0x08F), (0x090, 0x090), (0x0D0, 0x0D3), (0x0F0, 0x0FF)),
    *((0x110, 0x111), (0x114, 0x115), (0x118, 0x118), (0x120, 0x120), (0x124, 0x124)),
    *((0x140, 0x16F), (0x1C0, 0x1FF), (0x200, 0x20B), (0x210, 0x223), (0x224, 0x225)),
    *((0x230, 0x230), (0x234, 0x234), (0x240, 0x240), (0x244, 0x244), (0x24F, 0x250)),
    *((0x254, 0x254), (0x258, 0x258), (0x260, 0x260), (0x267, 0x267), (0x270, 0x28F)),
    *((0x290, 0x290), (0x2C0, 0x2C3), (0x2D0, 0x2D3), (0x2E0, 0x2E3), (0x320, 0x320)),
    *((0x324, 0x324), (0x340, 0x35F), (0x3C0, 0x3FF)),
]
# Pairs whose second instruction shows what the first one changed.
HMCS40_PAIRS = [
    *(("lti lat", (0x170, 0x17F), 0x23C), ("lta lat", (0x03C, 0x03C), 0x23C)),
    *(("seif1 tif1", (0x0A0, 0x0A0), 0x1A0), ("reif1 tif1", (0x2A0, 0x2A0), 0x1A0)),
    *(("seif0 tif0", (0x0A2, 0x0A2), 0x1A2), ("reif0 tif0", (0x2A2, 0x2A2), 0x1A2)),
    *(("setf ttf", (0x0A5, 0x0A5), 0x1A5), ("retf ttf", (0x2A5, 0x2A5), 0x1A5)),
]


def hmcs40_state(source: random.Random, bits: int) -> dict[str, int]:
    names = ("A", "B", "X", "Y", "SPX", "SPY")
    state = {name: value(source, 4) for name in names}
    state |= {"C": source.randrange(2), "S": source.randrange(2)}
    state["PC"] = source.randrange(1 << bits)
    # No LPU before the case, whose effect comes late.
    state |= {"@m_op": 0, "@m_prev_op": 0}
    # And no interrupt.
    state |= {"@m_ie": 0, "@m_iri": 0, "@m_irt": 0}
    return state


def hmcs40(bits: int, source: random.Random) -> Iterator[Case]:
    masks = {"data": 15, "program": 0x3FF}
    for first, last in HMCS40_OPCODES:
        for op in range(first, last + 1):
            state = hmcs40_state(source, bits)
            code = {("program", state["PC"]): op}
            yield Case(f"{first:03x}-{last:03x}", state, code, masks=masks)
    for name, (first, last), show in HMCS40_PAIRS:
        state = hmcs40_state(source, bits)
        op = source.randint(first, last)
        code = {("program", state["PC"]): op, ("program", after(state["PC"])): show}
        yield Case(name, state, code, steps=2, masks=masks)
    # LPU, then a branch or a call that it makes long, and a no-operation there, before which the
    # page changes; and a call with its return.
    for name, jump in (("lpu br", 0x1C0), ("lpu cal", 0x3C0), ("cal rtn", 0x3C0)):
        for _ in range(4):
            state = hmcs40_state(source, bits) | {"S": 1}
            pc, to, code = state["PC"], source.randrange(64), {}
            if name == "cal rtn":
                code |= {("program", pc): jump | to, ("program", to): 0x3A7}
            else:
                page = source.randrange(32)
                code |= {("program", pc): 0x340 | page, ("program", after(pc)): jump | to}
                for start in (page << 6, pc & ~0x3F, 0):
                    code.setdefault(("program", start & (1 << bits) - 1 | to), 0)
            yield Case(name, state, code, steps=2 + name.startswith("lpu"), masks=masks)


HMCS40_REGISTERS = {
    **{"A": "a", "B": "b", "X": "x", "Y": "y", "SPX": "spx", "SPY": "spy"},
    **{"C": "c", "S": "s", "PC": "pc"},
}
# What the cases set and the tests do not look at.
HMCS40_HIDDEN = ["@m_op", "@m_prev_op", "@m_ie", "@m_iri", "@m_irt"]

HMCS44 = Core(
    name="hmcs44",
    machine=["tschess"],
    clock=400_000,
    clocks_per_cycle=4,
    registers=HMCS40_REGISTERS,
    hidden=HMCS40_HIDDEN,
    cases=lambda source: hmcs40(11, source),
    spaces={"program": "rom", "data": "ram"},
    each=24,
    spares=26,
)

HMCS46 = Core(
    name="hmcs46",
    machine=["cpchess2"],
    clock=650_000,
    clocks_per_cycle=4,
    registers=HMCS40_REGISTERS,
    hidden=HMCS40_HIDDEN,
    cases=lambda source: hmcs40(12, source),
    spaces={"program": "rom", "data": "ram"},
    each=12,
    spares=13,
)

# ---- HMCS400 ----

# By first and last opcode. Left out: STOP and SBY, the pattern generator (P), what reads the pins
# (LBR, LAR, TD, TDD) and the calls of the interrupts' return (RTNI).
HMCS400_OPCODES = [
    *((0x000, 0x004), (0x008, 0x008), (0x00C, 0x00C), (0x014, 0x014), (0x018, 0x018)),
    *((0x01C, 0x01C), (0x020, 0x02F), (0x030, 0x03F), (0x040, 0x043), (0x044, 0x044)),
    *((0x048, 0x048), (0x04C, 0x04C), (0x050, 0x051), (0x054, 0x054), (0x058, 0x058)),
    *((0x05C, 0x05C), (0x060, 0x060), (0x064, 0x064), (0x068, 0x068), (0x06F, 0x06F)),
    *((0x070, 0x07F), (0x080, 0x083), (0x084, 0x087), (0x088, 0x08B), (0x08C, 0x08F)),
    *((0x090, 0x093), (0x094, 0x097), (0x098, 0x098), (0x09C, 0x09C), (0x0A0, 0x0A1)),
    *((0x0A6, 0x0A6), (0x0AA, 0x0AA), (0x0AF, 0x0AF), (0x0B0, 0x0BF), (0x0C0, 0x0C3)),
    *((0x0C4, 0x0C4), (0x0C8, 0x0C8), (0x0CF, 0x0D1), (0x0D4, 0x0D4), (0x0D8, 0x0D8)),
    *((0x0DF, 0x0DF), (0x0E4, 0x0E4), (0x0E8, 0x0E8), (0x0EC, 0x0EC), (0x0EF, 0x0F3)),
    *((0x100, 0x100), (0x104, 0x104), (0x108, 0x108), (0x10C, 0x10C), (0x110, 0x110)),
    *((0x114, 0x114), (0x118, 0x118), (0x11C, 0x11C), (0x120, 0x12F), (0x130, 0x13F)),
    *((0x140, 0x140), (0x144, 0x144), (0x150, 0x153), (0x160, 0x163), (0x170, 0x173)),
    *((0x180, 0x180), (0x184, 0x187), (0x188, 0x18B), (0x18C, 0x18F), (0x190, 0x190)),
    *((0x194, 0x194), (0x198, 0x198), (0x19C, 0x19C), (0x1A0, 0x1AF), (0x1C0, 0x1FF)),
    *((0x200, 0x23F), (0x270, 0x27F), (0x280, 0x28F), (0x290, 0x29F), (0x2B0, 0x2BF)),
    *((0x2C0, 0x2C3), (0x2D0, 0x2D3), (0x2E0, 0x2E3), (0x2F0, 0x2FF), (0x300, 0x3FF)),
    (0x010, 0x010),
]


def hmcs400(source: random.Random) -> Iterator[Case]:
    masks = {"data": 15, "program": 0x3FF}
    for first, last in HMCS400_OPCODES:
        for op in range(first, last + 1):
            state = {name: value(source, 4) for name in ("A", "B", "X", "Y", "SPX", "SPY")}
            # The memory: from $020 to $07F, and the stack's own at $3C0.
            state["W"] = source.choice([0, 0, 0, 3])
            state["X"] = source.randrange(2, 8) if state["W"] == 0 else source.randrange(12, 16)
            state |= {"CA": source.randrange(2), "ST": source.randrange(2)}
            state["PC"] = source.randrange(0x40, 0xFC0)
            state["SP"] = 0x3C0 | 63 - 4 * source.randrange(15)
            memory = {("program", state["PC"]): op}
            if 0x100 <= op < 0x140 or 0x180 <= op < 0x1B0:
                memory["program", state["PC"] + 1] = source.randrange(0x20, 0x80)
            elif 0x150 <= op < 0x180:
                memory["program", state["PC"] + 1] = source.randrange(0x400)
            yield Case(f"{first:03x}-{last:03x}", state, memory, masks=masks)


HMCS400 = Core(
    name="hmcs400",
    machine=["sjunior"],
    clock=8_000_000,
    clocks_per_cycle=8,
    registers={
        **{"A": "a", "B": "b", "W": "w", "X": "x", "Y": "y", "SPX": "spx", "SPY": "spy"},
        **{"CA": "carry", "ST": "st", "SP": "sp", "PC": "pc"},
    },
    cases=hmcs400,
    spaces={"program": "rom", "data": "ram"},
    outside=lambda space, address: (
        address >= 0x1000
        if space == "program"
        else not (0x20 <= address < 0x80 or address >= 0x3C0)
    ),
    each=16,
    spares=26,
)
