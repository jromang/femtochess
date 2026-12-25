"""The 4- and 8-bit processors' instructions."""

import random
from collections.abc import Iterator

from case import Case, Core, Place, value


def program(at: int, *code: int, space: str = "program") -> dict[Place, int]:
    return {(space, at + i): byte for i, byte in enumerate(code)}


# ---- Hitachi HD6301 ----


def hd6301(source: random.Random) -> Iterator[Case]:
    for op in range(256):
        # SLP and WAI wait for an interrupt.
        if op in (0x1A, 0x3E):
            continue
        pc = source.randrange(0x1000, 0xF000)
        registers = {
            "A": value(source, 8),
            "B": value(source, 8),
            "X": value(source, 16),
            "S": source.randrange(0x200, 0xF000),
            "CC": 0xC0 | value(source, 6),
            "PC": pc,
        }
        # TAP and CLI let one more instruction run before MAME counts their time: a no-operation.
        if op in (0x06, 0x0E):
            yield Case(f"{op:02x}", registers, program(pc, op, 0x01), steps=2)
        else:
            yield Case(f"{op:02x}", registers, program(pc, op))


HD6301 = Core(
    name="hd6301",
    machine=["compan2"],
    clock=1_000_000,
    clocks_per_cycle=1,
    registers={"A": "a", "B": "b", "X": "x", "S": "sp", "CC": "cc", "PC": "pc"},
    cases=hd6301,
    # The chip's own registers, in the first 32 bytes.
    outside=lambda _, address: address < 0x40,
    spares=24,
)

# ---- Intel MCS-48 ----

# What reads the machine's pins: INS, IN, MOVD A, JT0, JNT0, JT1, JNT1, JNI.
MCS48_PINS = {0x08, 0x09, 0x0A, 0x0C, 0x0D, 0x0E, 0x0F, 0x26, 0x36, 0x46, 0x56, 0x86}


def mcs48(source: random.Random) -> Iterator[Case]:
    for op in range(256):
        if op in MCS48_PINS:
            continue
        pc = source.randrange(0x101, 0x1000)
        psw = value(source, 8) & 0xF7
        registers = {
            "A": value(source, 8),
            "P1": value(source, 8),
            "P2": value(source, 8),
            "PC": pc,
            "@m_psw": psw,
            "@m_timer": value(source, 8),
            "@m_prescaler": source.randrange(32),
            "@m_f1": source.randrange(2),
            "@m_a11": source.choice([0, 0x800]),
            "@m_timer_flag": source.randrange(2),
            "@m_timer_overflow": 0,
            "@m_timecount_enabled": source.choice([0, 1]),
            "@m_tirq_enabled": 0,
            "@m_xirq_enabled": 0,
            "@m_irq_in_progress": 0,
        }
        memory = program(pc, op)
        # The registers of both banks, what R0 and R1 point at, and the top of the stack.
        for n in (0, 1, op & 7, 24, 25, 24 | op & 7):
            memory["data", n] = value(source, 8)
        for n in (0, 1, 24, 25):
            memory.setdefault(("data", memory["data", n]), value(source, 8))
        top = 8 + 2 * ((psw - 1) & 7)
        memory["data", top], memory["data", top + 1] = value(source, 8), value(source, 8)
        # SEL RB0 or RB1: MAME finds the bank's registers as it runs it.
        lead = {"PC": pc - 1}
        memory["program", pc - 1] = 0xD5 if psw & 0x10 else 0xC5
        yield Case(f"{op:02x}", registers, memory, lead=lead)


MCS48 = Core(
    name="mcs48",
    machine=["classic"],
    clock=6_000_000,
    clocks_per_cycle=15,
    registers={
        **{"A": "a", "PC": "pc", "P1": "p1", "P2": "p2", "@m_psw": "psw", "@m_f1": "f1"},
        **{"@m_a11": "a11", "@m_timer": "timer", "@m_prescaler": "prescaler"},
        **{"@m_timer_flag": "timer_flag", "@m_timer_overflow": "timer_overflow"},
        **{"@m_timecount_enabled": "timecount", "@m_tirq_enabled": "timer_irq"},
        **{"@m_xirq_enabled": "external_irq", "@m_irq_in_progress": "in_interrupt"},
    },
    cases=mcs48,
    spaces={"program": "ram", "io": "external", "data": "data"},
    inside={"data": 256},
)

# ---- Fairchild F8 ----


def f8(source: random.Random) -> Iterator[Case]:
    for op in range(256):
        # This board decodes 12 bits of an address.
        pc = source.randrange(0x10, 0xFF0)
        reads = op in (0x16, 0x17) or 0x88 <= op <= 0x8E
        registers = {
            "A": value(source, 8),
            "W": value(source, 5),
            "IS": value(source, 6),
            "PC1": value(source, 16),
            "DC0": source.randrange(0x1000) if reads else value(source, 16),
            "DC1": value(source, 16),
        }
        scratch = {registers["IS"], op & 15, 9, 10, 11, 12, 13, 14, 15}
        memory = {("register", register): value(source, 8) for register in scratch}
        # The instruction before reads the opcode: a no-operation.
        memory |= program(pc, op)
        yield Case(f"{op:02x}", registers, memory, lead={"PC0": pc}, at={"GENPC": pc})


F8 = Core(
    name="f8",
    machine=["boris"],
    clock=2_000_000,
    clocks_per_cycle=1,
    registers={
        **{"A": "a", "W": "w", "IS": "isar", "GENPC": "pc0", "PC1": "pc1"},
        **{"DC0": "dc0", "DC1": "dc1"},
    },
    cases=f8,
    spaces={"program": "ram", "io": "ports", "register": "scratchpad"},
    inside={"register": 64},
    filler=0x2B,
)

# ---- Atmel AVR ----


def avr8(source: random.Random) -> Iterator[Case]:
    for kind, bits in AVR8:
        fixed = int(bits.replace("x", "0"), 2)
        free = int(bits.replace("0", "1").replace("x", "0"), 2) ^ 0xFFFF
        op = fixed | source.getrandbits(16) & free
        pc = source.randrange(0x40, 0xF00)
        registers = {f"R{n}": value(source, 8) for n in range(32)}
        registers["STATUS"] = value(source, 8)
        stack = source.randrange(0x140, 0x4F0)
        registers |= {"SPL": stack & 255, "SPH": stack >> 8}
        if kind.startswith(("ld", "st")):
            for low in (26, 28, 30):
                pointer = source.randrange(0x110, 0x4B0)
                registers |= {f"R{low}": pointer & 255, f"R{low + 1}": pointer >> 8}
        memory = program(2 * pc, op & 255, op >> 8)
        if kind in ("lds", "sts"):
            memory |= program(2 * pc + 2, source.randrange(256), source.randrange(1, 5))
        elif kind in ("jmp", "call"):
            memory |= program(2 * pc + 2, source.randrange(256), source.randrange(16))
        elif kind in ("cpse", "sbrc", "sbrs") and source.random() < 0.5:
            # What is skipped may be two words long.
            memory |= program(2 * pc + 2, 0x0E, 0x94)
        registers["PC"] = 2 * pc
        yield Case(kind, registers, memory)


# The ATmega88's instructions but for SLEEP, WDR, SPM and those of the I/O registers.
AVR8 = [
    *(("nop", "0000000000000000"), ("movw", "00000001xxxxxxxx"), ("muls", "00000010xxxxxxxx")),
    *(("mulsu", "000000110xxx0xxx"), ("fmul", "000000110xxx1xxx"), ("fmuls", "000000111xxx0xxx")),
    *(("fmulsu", "000000111xxx1xxx"), ("cpc", "000001xxxxxxxxxx"), ("sbc", "000010xxxxxxxxxx")),
    *(("add", "000011xxxxxxxxxx"), ("cpse", "000100xxxxxxxxxx"), ("cp", "000101xxxxxxxxxx")),
    *(("sub", "000110xxxxxxxxxx"), ("adc", "000111xxxxxxxxxx"), ("and", "001000xxxxxxxxxx")),
    *(("eor", "001001xxxxxxxxxx"), ("or", "001010xxxxxxxxxx"), ("mov", "001011xxxxxxxxxx")),
    *(("cpi", "0011xxxxxxxxxxxx"), ("sbci", "0100xxxxxxxxxxxx"), ("subi", "0101xxxxxxxxxxxx")),
    *(("ori", "0110xxxxxxxxxxxx"), ("andi", "0111xxxxxxxxxxxx"), ("ldi", "1110xxxxxxxxxxxx")),
    *(("ldd z", "10x0xx0xxxxx0xxx"), ("ldd y", "10x0xx0xxxxx1xxx")),
    *(("std z", "10x0xx1xxxxx0xxx"), ("std y", "10x0xx1xxxxx1xxx")),
    *(("lds", "1001000xxxxx0000"), ("sts", "1001001xxxxx0000")),
    *(("ld z+", "1001000xxxxx0001"), ("ld -z", "1001000xxxxx0010")),
    *(("ld y+", "1001000xxxxx1001"), ("ld -y", "1001000xxxxx1010")),
    *(("ld x", "1001000xxxxx1100"), ("ld x+", "1001000xxxxx1101"), ("ld -x", "1001000xxxxx1110")),
    *(("st z+", "1001001xxxxx0001"), ("st -z", "1001001xxxxx0010")),
    *(("st y+", "1001001xxxxx1001"), ("st -y", "1001001xxxxx1010")),
    *(("st x", "1001001xxxxx1100"), ("st x+", "1001001xxxxx1101"), ("st -x", "1001001xxxxx1110")),
    *(("lpm z", "1001000xxxxx0100"), ("lpm z+", "1001000xxxxx0101"), ("lpm", "1001010111001000")),
    *(("pop", "1001000xxxxx1111"), ("push", "1001001xxxxx1111")),
    *(("com", "1001010xxxxx0000"), ("neg", "1001010xxxxx0001"), ("swap", "1001010xxxxx0010")),
    *(("inc", "1001010xxxxx0011"), ("asr", "1001010xxxxx0101"), ("lsr", "1001010xxxxx0110")),
    *(("ror", "1001010xxxxx0111"), ("dec", "1001010xxxxx1010"), ("bset", "100101000xxx1000")),
    *(("bclr", "100101001xxx1000"), ("ijmp", "1001010000001001"), ("icall", "1001010100001001")),
    *(("ret", "1001010100001000"), ("reti", "1001010100011000")),
    *(("jmp", "1001010000001100"), ("call", "1001010000001110")),
    *(("adiw", "10010110xxxxxxxx"), ("sbiw", "10010111xxxxxxxx"), ("mul", "100111xxxxxxxxxx")),
    *(("rjmp", "1100xxxxxxxxxxxx"), ("rcall", "1101xxxxxxxxxxxx")),
    *(("brbs", "111100xxxxxxxxxx"), ("brbc", "111101xxxxxxxxxx")),
    *(("bld", "1111100xxxxx0xxx"), ("bst", "1111101xxxxx0xxx")),
    *(("sbrc", "1111110xxxxx0xxx"), ("sbrs", "1111111xxxxx0xxx")),
]

AVR = Core(
    name="avr8",
    machine=["avrmax"],
    clock=8_000_000,
    clocks_per_cycle=1,
    registers={"PC": "pc", "STATUS": "sreg", "SPL": "spl", "SPH": "sph"}
    | {f"R{n}": f"r{n}" for n in range(32)},
    cases=avr8,
    spaces={"program": "flash", "data": "ram"},
    # The registers and I/O registers below the static RAM, and past it.
    outside=lambda space, address: (
        address >= 0x2000 if space == "program" else not 0x100 <= address < 0x500
    ),
    each=16,
    spares=24,
)

# ---- Zilog Z8 ----


def z8(source: random.Random) -> Iterator[Case]:
    for op in range(256):
        # LDE and LDEI, as this board has no external data memory, and the LDC and LDCI that write,
        # as its program is in ROM.
        if op in (0x82, 0x83, 0x92, 0x93, 0xD2, 0xD3):
            continue
        pc = source.randrange(0x20, 0xFF0)
        bank = source.randrange(1, 8) << 4
        registers = {
            "PC": pc,
            "CURFLAGS": value(source, 8),
            "RP": bank,
            "SP": source.randrange(0x08, 0x78),
            # The stack in the chip, no interrupt and no timer, whatever ran before.
            **{"P01M": 0x4D, "IMR": 0, "IRQ": 0, "TMR": 0},
        }
        memory = program(pc, op)
        # For the indirect modes, registers that point at registers.
        indirect = op & 15 in (1, 3, 5, 7)
        for n in range(16):
            to = source.randrange(4, 0x80) if indirect else value(source, 8)
            memory["register", bank | n] = to
        code = []
        low = op & 15
        if low in (0, 1, 2, 3, 4, 5, 6, 7, 9) and op not in (0x31,):
            code = [source.randrange(4, 0x80), source.randrange(4, 0x80)]
            if low in (6, 7):
                code[1] = value(source, 8)
        elif low == 8:
            code = [source.randrange(4, 0x80)]
        if op in (0xC2, 0xC3):
            # LDC and LDCI: a pair of registers that points into the ROM.
            to, pair = (n * 2 for n in source.sample(range(8), 2))
            code = [to << 4 | pair]
            for n in (to, pair):
                memory["register", bank | n] = source.randrange(4, 16)
        yield Case(f"{op:02x}", registers, memory | program(pc + 1, *code))


Z8 = Core(
    name="z8",
    machine=["miniscco"],
    clock=8_000_000,
    clocks_per_cycle=2,
    registers={"PC": "pc", "CURFLAGS": "flags", "RP": "rp", "SP": "sp"},
    cases=z8,
    spaces={"program": "rom", "register": "registers"},
    # The ports and the control registers; past the ROM, the board's.
    outside=lambda space, address: (
        address >= 0x1000 if space == "program" else not 4 <= address < 0x80
    ),
    spares=24,
)

# ---- RCA CDP1806 ----


def cosmac(source: random.Random) -> Iterator[Case]:
    # Behind the 0x68 prefix (the CDP1802's own instructions have a public suite): RLXA, RSXD, RNX
    # and RLDI. MAME 0.289 runs the others as no-operations; its development version has them.
    for row in (0x60, 0xA0, 0xB0, 0xC0):
        for n in range(16):
            yield cosmac_case(source, row | n)


def cosmac_case(source: random.Random, op: int) -> Case:
    # Not P or X as the register loaded or stored: MAME 0.289 uses it half changed.
    p, x = source.sample([n for n in range(16) if n != op & 15], 2)
    registers = {f"R{n}": value(source, 16) for n in range(16)}
    registers[f"R{p}"] = source.randrange(0x100, 0xFF00)
    registers |= {
        "P": p,
        "X": x,
        "D": value(source, 8),
        "DF": source.randrange(2),
        "T": value(source, 8),
        "B": value(source, 8),
    }
    pc = registers[f"R{p}"]
    return Case(f"68{op:02x}", registers, program(pc, 0x68, op))


COSMAC = Core(
    name="cdp1806",
    machine=["mm1"],
    clock=8_000_000,
    clocks_per_cycle=8,
    registers={"P": "p", "X": "x", "D": "d", "DF": "df", "T": "t", "B": "b", "IE": "ie"}
    | {f"R{n}": f"r{n}" for n in range(16)},
    cases=cosmac,
    # MAME 0.289 gives all of them three machine cycles; the data sheet, five.
    timed=False,
)
