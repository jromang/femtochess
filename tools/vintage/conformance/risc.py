"""The 32-bit processors' instructions: ARM and SPARClite."""

import random
from collections.abc import Iterator

from case import Case, Core, bits, value, words

# ---- ARM, with a 26-bit program counter ----

ARM_DATA = "and eor sub rsb add adc sbc rsc tst teq cmp cmn orr mov bic mvn".split()
ARM = {
    **{f"{name} #": f"001{n:04b}Snnnnddddrrrriiiiiiii" for n, name in enumerate(ARM_DATA)},
    **{f"{name} shift #": f"000{n:04b}Snnnnddddsssssxx0mmmm" for n, name in enumerate(ARM_DATA)},
    **{f"{name} shift r": f"000{n:04b}Snnnnddddssss0xx1mmmm" for n, name in enumerate(ARM_DATA)},
    **{"mul": "0000000Sddddnnnnssss1001mmmm", "mla": "0000001Sddddnnnnssss1001mmmm"},
    **{"str post": "0100UB00nnnnddddiiiiiiiiiiii", "ldr post": "0100UB01nnnnddddiiiiiiiiiiii"},
    **{"str pre": "0101UBW0nnnnddddiiiiiiiiiiii", "ldr pre": "0101UBW1nnnnddddiiiiiiiiiiii"},
    **{"str r post": "0110UB00nnnnddddsssssxx0mmmm", "ldr r post": "0110UB01nnnnddddsssssxx0mmmm"},
    **{"str r pre": "0111UBW0nnnnddddsssssxx0mmmm", "ldr r pre": "0111UBW1nnnnddddsssssxx0mmmm"},
    **{"stm": "100PU0W0nnnnrrrrrrrrrrrrrrrr", "ldm": "100PU0W1nnnn0rrrrrrrrrrrrrrr"},
    **{"ldm pc": "100PU0W1nnnn1rrrrrrrrrrrrrrr", "stm ^": "100PU100nnnnrrrrrrrrrrrrrrrr"},
    **{"ldm ^": "100PU101nnnn0rrrrrrrrrrrrrrr", "ldm pc ^": "100PU1W1nnnn1rrrrrrrrrrrrrrr"},
    **{"b": "1010xxxxxxxxxxxxxxxxxxxxxxxx", "bl": "1011xxxxxxxxxxxxxxxxxxxxxxxx"},
    **{"swi": "1111xxxxxxxxxxxxxxxxxxxxxxxx"},
}


def arm_register(source: random.Random) -> int:
    """R15 now and then: its reading and its writing have rules of their own."""
    return 15 if source.random() < 0.08 else source.randrange(15)


def arm(source: random.Random) -> Iterator[Case]:
    for name, pattern in ARM.items():
        pc = source.randrange(0x400, 0x1F000) & ~3
        registers = {f"R{n}": value(source, 32) for n in range(15)}
        # The other modes' own.
        for bank, first in (("FR", 8), ("IR", 13), ("SR", 13)):
            full = source.random() < 0.3
            registers |= {f"{bank}{n}": value(source, 32) * full for n in range(first, 15)}
        # In the user mode MAME lets R15 change the mode, which the processor forbids.
        modes = [1, 2, 3] if name == "ldm pc ^" else [0, 1, 2, 3, 3]
        psr = source.randrange(64) << 26 | source.choice(modes)
        op = bits(source, pattern) | (0xE if source.random() < 0.8 else source.randrange(15)) << 28
        memory = name.startswith(("str", "ldr", "stm", "ldm"))
        if name in ("mul", "mla") or name.endswith(" shift r"):
            op = op & ~0xF00 | source.randrange(15) << 8
        fields = {"n": pattern.find("nnnn"), "d": pattern.find("dddd"), "m": pattern.find("mmmm")}
        for letter, at in fields.items():
            if at < 0:
                continue
            register = arm_register(source)
            # MAME reads R15 8 bytes on where a register gives the shift; the data sheet, 12. The
            # other uses of R15 left out have no defined result.
            shifted = name.endswith(" shift r") and letter != "d"
            if shifted or name in ("mul", "mla") or (memory and letter != "d"):
                register = source.randrange(15)
            op = op & ~(15 << 24 - at) | register << 24 - at
        if memory:
            # Every bank's, the instruction using the one of its mode.
            base = (op >> 16) & 15
            # Not R15 where MAME's is not the data sheet's: stored 8 bytes on instead of 12, stored
            # without the mode's bits with the user mode's registers; nor loaded with a byte.
            if (op >> 12) & 15 == 15 and name.startswith("str"):
                op ^= 1 << 14
            elif (op >> 12) & 15 == 15 and name.startswith("ldr"):
                op &= ~(1 << 22)
            elif name == "stm ^":
                op &= ~(1 << 15)
            # Not a base that the instruction loads or stores too, which has no defined result when
            # it is written back.
            if name.startswith(("ldm", "stm")):
                op &= ~(1 << base)
            elif (op >> 12) & 15 == base:
                op = op & ~(15 << 12) | (base + 1) % 15 << 12
            address = source.randrange(0x3000, 0x1C000)
            if name.startswith(("stm", "ldm")):
                address &= ~3
            for bank in ("R", "FR", "IR", "SR"):
                if f"{bank}{base}" in registers:
                    registers[f"{bank}{base}"] = address
            if " r " in name and (offset := op & 15) not in (15, base):
                for bank in ("R", "FR", "IR", "SR"):
                    if f"{bank}{offset}" in registers:
                        registers[f"{bank}{offset}"] = source.randrange(0x1000)
        registers["R15"] = pc | psr
        yield Case(name, registers, words(pc, op, big=False, size=4))


ARM_CORE = Core(
    name="arm",
    machine=["risc2500"],
    clock=14_161_000,
    clocks_per_cycle=1,
    registers={f"R{n}": f"r{n}" for n in range(16)}
    | {f"FR{n}": f"fiq{n}" for n in range(8, 15)}
    | {
        f"{mode}R{n}": f"{ours}{n}" for mode, ours in (("I", "irq"), ("S", "svc")) for n in (13, 14)
    },
    cases=arm,
    # Past the board's 128 KB of memory.
    outside=lambda _, address: address >= 0x20000,
    # MAME counts the board's wait states.
    timed=False,
    each=12,
    spares=40,
)

# ---- Fujitsu MB86930 (SPARClite) ----

# MAME 0.289 does not have DIVScc and SCAN.
SPARC_ALU = {
    **{"add": 0x00, "and": 0x01, "or": 0x02, "xor": 0x03, "sub": 0x04, "andn": 0x05, "orn": 0x06},
    **{"xnor": 0x07, "addx": 0x08, "umul": 0x0A, "smul": 0x0B, "subx": 0x0C},
    **{"addcc": 0x10, "andcc": 0x11, "orcc": 0x12, "xorcc": 0x13, "subcc": 0x14, "andncc": 0x15},
    **{"orncc": 0x16, "xnorcc": 0x17, "addxcc": 0x18, "umulcc": 0x1A, "smulcc": 0x1B},
    **{"subxcc": 0x1C, "taddcc": 0x20, "tsubcc": 0x21, "mulscc": 0x24},
    **{"sll": 0x25, "srl": 0x26, "sra": 0x27, "rdy": 0x28, "rdpsr": 0x29, "rdwim": 0x2A},
    **{"rdtbr": 0x2B, "wry": 0x30, "wrwim": 0x32, "wrtbr": 0x33},
    **{"jmpl": 0x38, "rett": 0x39, "ticc": 0x3A, "save": 0x3C, "restore": 0x3D},
}
SPARC_MEMORY = {
    **{"ld": 0x00, "ldub": 0x01, "lduh": 0x02, "ldd": 0x03, "st": 0x04, "stb": 0x05, "sth": 0x06},
    **{"std": 0x07, "ldsb": 0x09, "ldsh": 0x0A, "ldstub": 0x0D, "swap": 0x0F},
}
SPARC_RAM = 0x0100_0000


class Window:
    """The registers as one window's instructions name them."""

    def __init__(self, source: random.Random) -> None:
        self.number = source.randrange(8)
        self.globals = [0, *(value(source, 32) for _ in range(7))]
        # The window's registers and its caller's; the others are 0.
        self.windows = [0] * 128
        for register in range(8, 32):
            self[register] = value(source, 32)

    def __setitem__(self, register: int, word: int) -> None:
        if register >= 8:
            self.windows[(16 * self.number + register - 8) % 128] = word
        elif register > 0:
            self.globals[register] = word

    def registers(self) -> dict[str, int]:
        return {f"@m_r#{n}": word for n, word in enumerate(self.globals + self.windows)}


def sparc(source: random.Random) -> Iterator[Case]:
    for name in [*SPARC_ALU, *SPARC_MEMORY, "sethi", "call", *4 * ["bicc"]]:
        yield sparc_case(source, name)


def sparc_address(source: random.Random, name: str, window: Window) -> tuple[int, int]:
    """An address in memory, aligned for the instruction: the instruction's fields for it."""
    sizes = {"ldub": 1, "stb": 1, "ldsb": 1, "ldstub": 1, "lduh": 2, "sth": 2, "ldsh": 2}
    align = 8 if name in ("ldd", "std") else sizes.get(name, 4)
    address = SPARC_RAM + (source.randrange(0x2000, 0xE0000) & -align)
    offset = (source.randrange(0x1000) - 0x800) & -align
    rs1, rs2 = source.sample(range(1, 32), 2)
    window[rs1] = address - offset
    if source.random() < 0.5:
        return rs1, 1 << 13 | offset & 0x1FFF
    window[rs2] = offset & 0xFFFF_FFFF
    return rs1, rs2


def sparc_operation(source: random.Random, name: str, window: Window) -> int:
    """An instruction's word; those that read memory find their address in the registers."""
    rd, rs1 = source.randrange(32), source.randrange(32)
    low = 1 << 13 | value(source, 13) if source.random() < 0.5 else source.randrange(32)
    if name == "sethi":
        return rd << 25 | 4 << 22 | source.getrandbits(22)
    if name == "call":
        return 1 << 30 | source.getrandbits(30)
    if name == "bicc":
        return rd << 25 | 2 << 22 | source.getrandbits(22)
    if name in SPARC_MEMORY or name in ("jmpl", "rett"):
        rs1, low = sparc_address(source, name, window)
        rd *= name != "rett"
    if name in SPARC_MEMORY:
        rd &= ~1 if name in ("ldd", "std") else 31
        return 3 << 30 | rd << 25 | SPARC_MEMORY[name] << 19 | rs1 << 14 | low
    if name == "ticc":
        rd, rs1, low = rd & 15, 0, 1 << 13 | source.randrange(128)
    elif name.startswith("rd"):
        rs1, low = 0, 0
    elif name.startswith("wr"):
        rd = 0
    return 2 << 30 | rd << 25 | SPARC_ALU[name] << 19 | rs1 << 14 | low


def sparc_case(source: random.Random, name: str) -> Case:
    pc = SPARC_RAM + (source.randrange(0x1000, 0xE0000) & ~3)
    window = Window(source)
    op = sparc_operation(source, name, window)
    # Supervisor mode, with traps enabled but for RETT, which returns to supervisor mode: the
    # board's program knows no other.
    psr = 0x0200_0080 | source.randrange(16) << 20 | window.number
    psr |= 0x40 if name == "rett" else 0x20 | source.randrange(2) << 6
    # A trap while traps are disabled stops the processor for good.
    trapped = source.random() < 0.4 and name != "rett"
    registers = window.registers() | {
        "WIM": 1 << source.randrange(8) if trapped else 0,
        "TBR": SPARC_RAM + (source.randrange(0xE0) << 12),
        "Y": value(source, 32),
        "PC": pc,
        "nPC": pc + 4,
    }
    # WR %g1,%psr: MAME finds the window's registers as it runs it.
    code = words(pc - 4, 0x8188_4000, op, big=True, size=4, space="super_insn")
    lead = {"PC": pc - 4, "nPC": pc, "@m_r#1": psr, "@m_s": 1, "@m_error_mode": 0}
    return Case(name, registers, code, lead=lead)


def past_annulled(after: dict[str, int]) -> None:
    """MAME stops at the instruction that a branch annuls; the vectors, after it."""
    if after["ANNUL"] == 0:
        after["PC"], after["nPC"] = after["nPC"], after["nPC"] + 4


SPARC = Core(
    name="sparclite",
    machine=["leonardo", "-exp", "sparc"],
    tag=":exp:sparc:maincpu",
    clock=20_000_000,
    clocks_per_cycle=1,
    registers={"PC": "pc", "nPC": "npc", "PSR": "psr", "WIM": "wim", "TBR": "tbr", "Y": "y"}
    | {f"@m_r#{n}": f"g{n}" for n in range(8)}
    | {f"@m_r#{8 + n}": f"w{n}" for n in range(128)},
    hidden=["@m_s", "@m_error_mode"],
    settle=past_annulled,
    cases=sparc,
    spaces={"super_insn": "ram", "super_data": "data"},
    outside=lambda _, address: not SPARC_RAM <= address < SPARC_RAM + 0x10_0000,
    # The caches' and the bus's cycles are not MAME's.
    timed=False,
    each=12,
    spares=20,
)
