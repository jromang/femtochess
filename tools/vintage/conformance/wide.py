"""The 16- and 32-bit processors' instructions."""

import random
from collections.abc import Iterator

from case import Case, Core, Place, bits, value, words

# ---- DEC T-11 ----

# Left out: WAIT. The first field that varies is the source, then the destination.
T11 = {
    **{"halt": "0000000000000000", "rti": "0000000000000010", "bpt": "0000000000000011"},
    **{"iot": "0000000000000100", "reset": "0000000000000101", "rtt": "0000000000000110"},
    **{"mfpt": "0000000000000111", "jmp": "0000000001ssssss", "rts": "0000000010000rrr"},
    **{"ccc": "000000001010xxxx", "scc": "000000001011xxxx", "swab": "0000000011dddddd"},
    **{"br": "00000001xxxxxxxx", "bne": "00000010xxxxxxxx", "beq": "00000011xxxxxxxx"},
    **{"bge": "00000100xxxxxxxx", "blt": "00000101xxxxxxxx", "bgt": "00000110xxxxxxxx"},
    **{"ble": "00000111xxxxxxxx", "bpl": "10000000xxxxxxxx", "bmi": "10000001xxxxxxxx"},
    **{"bhi": "10000010xxxxxxxx", "blos": "10000011xxxxxxxx", "bvc": "10000100xxxxxxxx"},
    **{"bvs": "10000101xxxxxxxx", "bcc": "10000110xxxxxxxx", "bcs": "10000111xxxxxxxx"},
    **{"jsr": "0000100rrrdddddd", "emt": "10001000xxxxxxxx", "trap": "10001001xxxxxxxx"},
    **{"clr": "0000101000dddddd", "com": "0000101001dddddd", "inc": "0000101010dddddd"},
    **{"dec": "0000101011dddddd", "neg": "0000101100dddddd", "adc": "0000101101dddddd"},
    **{"sbc": "0000101110dddddd", "tst": "0000101111dddddd", "ror": "0000110000dddddd"},
    **{"rol": "0000110001dddddd", "asr": "0000110010dddddd", "asl": "0000110011dddddd"},
    **{"sxt": "0000110111dddddd", "clrb": "1000101000dddddd", "comb": "1000101001dddddd"},
    **{"incb": "1000101010dddddd", "decb": "1000101011dddddd", "negb": "1000101100dddddd"},
    **{"adcb": "1000101101dddddd", "sbcb": "1000101110dddddd", "tstb": "1000101111dddddd"},
    **{"rorb": "1000110000dddddd", "rolb": "1000110001dddddd", "asrb": "1000110010dddddd"},
    **{"aslb": "1000110011dddddd", "mtps": "1000110100dddddd", "mfps": "1000110111dddddd"},
    **{"mov": "0001ssssssdddddd", "cmp": "0010ssssssdddddd", "bit": "0011ssssssdddddd"},
    **{"bic": "0100ssssssdddddd", "bis": "0101ssssssdddddd", "add": "0110ssssssdddddd"},
    **{"movb": "1001ssssssdddddd", "cmpb": "1010ssssssdddddd", "bitb": "1011ssssssdddddd"},
    **{"bicb": "1100ssssssdddddd", "bisb": "1101ssssssdddddd", "sub": "1110ssssssdddddd"},
    **{"xor": "0111100rrrdddddd", "sob": "0111111rrrxxxxxx"},
    **{"mul (illegal)": "0111000rrrssssss", "fpp (illegal)": "1111xxxxxxxxxxxx"},
}


def t11(source: random.Random) -> Iterator[Case]:
    for name, pattern in T11.items():
        # An instruction with two operands has 4,096 forms.
        for _ in range(3 if "ssssssdddddd" in pattern else 1):
            pc = source.randrange(0x400, 0xF000) & ~1
            registers = {f"R{n}": value(source, 16) for n in range(6)}
            registers |= {"SP": source.randrange(0x200, 0xF000) & ~1, "PC": pc}
            # Without the trace bit, which no machine sets, and with the highest priority: the
            # machine's timer asks for interrupts.
            registers |= {"PSW": 0xE0 | value(source, 4), "@m_cp_state": 0}
            code = words(pc, bits(source, pattern), big=False)
            yield Case(name, registers, code)


T11_CORE = Core(
    name="t11",
    machine=["im01"],
    clock=4_608_000,
    clocks_per_cycle=1,
    registers={"PSW": "psw", "SP": "r6", "PC": "r7"} | {f"R{n}": f"r{n}" for n in range(6)},
    hidden=["@m_cp_state"],
    too_long=114,
    cases=t11,
    each=32,
    spares=34,
)

# ---- Hitachi H8/300 and H8S ----

# In hexadecimal digits, or by letters: r a register, i an immediate, b a bit's number (0 to 7, and 8
# to F the inverted form), a an absolute address, d a displacement, e an even one.
H8 = {
    **{"nop": "0000", "stc": "020r", "ldc": "030r", "orc": "04ii", "xorc": "05ii", "andc": "06ii"},
    **{"ldc #": "07ii", "add.b": "08rr", "add.w": "09ww", "inc.b": "0A0r", "adds 1": "0B0w"},
    **{"adds 2": "0B8w", "mov.b": "0Crr", "mov.w": "0Dww", "addx": "0Err", "daa": "0F0r"},
    **{"shll": "100r", "shal": "108r", "shlr": "110r", "shar": "118r", "rotxl": "120r"},
    **{"rotl": "128r", "rotxr": "130r", "rotr": "138r", "or": "14rr", "xor": "15rr", "and": "16rr"},
    **{"not": "170r", "neg": "178r", "sub.b": "18rr", "sub.w": "19ww", "dec.b": "1A0r"},
    **{"subs 1": "1B0w", "subs 2": "1B8w", "cmp.b": "1Crr", "cmp.w": "1Dww", "subx": "1Err"},
    **{"das": "1F0r", "bcc": "4cdd"},
    **{"mulxu.b": "50rw", "divxu.b": "51rw", "rts": "5470", "bsr": "55dd"},
    **{"jmp @r": "59p0", "jsr @r": "5Dp0"},
    **{"bset r": "60rr", "bnot r": "61rr", "bclr r": "62rr", "btst r": "63rr", "bst": "67br"},
    **{"bset": "70nr", "bnot": "71nr", "bclr": "72nr", "btst": "73nr", "bor": "74br"},
    **{"bxor": "75br", "band": "76br", "bld": "77br"},
    **{"mov.b @r,": "68pr", "mov.b ,@r": "68qr", "mov.w @r,": "69pw", "mov.w ,@r": "69qw"},
    **{"mov.b @r+,": "6Cpr", "mov.b ,@-r": "6Cqr", "mov.w @r+,": "6Dpw", "mov.w ,@-r": "6Dqw"},
    **{"mov.b @(d,r),": "6Epriiii", "mov.b ,@(d,r)": "6Eqriiii"},
    **{"mov.w @(d,r),": "6Fpwiiie", "mov.w ,@(d,r)": "6Fqwiiie"},
    **{"mov.w #": "790wiiii"},
    **{"btst r,@r": "7Cp063r0", "btst @r": "7Cp073n0", "bor @r": "7Cp074b0", "bxor @r": "7Cp075b0"},
    **{
        "band @r": "7Cp076b0",
        "bld @r": "7Cp077b0",
        "bset r,@r": "7Dp060r0",
        "bnot r,@r": "7Dp061r0",
    },
    **{"bclr r,@r": "7Dp062r0", "bst @r": "7Dp067b0", "bset @r": "7Dp070n0", "bnot @r": "7Dp071n0"},
    **{"bclr @r": "7Dp072n0"},
    **{"add.b #": "8rii", "addx #": "9rii", "cmp.b #": "Arii", "subx #": "Brii", "or #": "Crii"},
    **{"xor #": "Drii", "and #": "Erii", "mov.b #": "Frii"},
}
H8_ONLY = {
    **{"mov.b @aa:8,": "2rna", "mov.b ,@aa:8": "3rna"},
    **{"rte": "5670", "jmp @aa": "5A00iiie", "jmp @@aa": "5Baz", "jsr @aa": "5E00iiie"},
    **{"jsr @@aa": "5Faz", "eepmov": "7B5C598F"},
    **{"mov.b @aa:16,": "6A0riiii", "mov.b ,@aa:16": "6A8riiii"},
    **{"mov.w @aa:16,": "6B0wiiie", "mov.w ,@aa:16": "6B8wiiie"},
}
# By 1 (but for the bytes, above) and by 2, on a byte, a word or 32 bits.
SHIFTS = {
    f"{name}{by}.{size}": f"{first}{high + n:X}{letter}"
    for name, first, high in (
        *(("shll", "10", 0), ("shal", "10", 8), ("shlr", "11", 0), ("shar", "11", 8)),
        *(("rotxl", "12", 0), ("rotl", "12", 8), ("rotxr", "13", 0), ("rotr", "13", 8)),
    )
    for by, size, n, letter in (
        *(("", "w", 1, "w"), ("", "l", 3, "l")),
        *((" 2", "b", 4, "r"), (" 2", "w", 5, "w"), (" 2", "l", 7, "l")),
    )
}
H8S_ONLY = {
    **{"adds 1": "0B0l", "adds 2": "0B8l", "subs 1": "1B0l", "subs 2": "1B8l"},
    **{"stc exr": "021r", "ldc exr": "031r", "orc exr": "014104ii", "xorc exr": "014105ii"},
    **{"andc exr": "014106ii", "ldc # exr": "014107ii"},
    **{"add.l": "0Avl", "inc.w 1": "0B5w", "inc.w 2": "0BDw", "inc.l 1": "0B7l", "inc.l 2": "0BFl"},
    **{"adds 4": "0B9l", "mov.l": "0Fvl", "sub.l": "1Avl", "dec.w 1": "1B5w", "dec.w 2": "1BDw"},
    **{"dec.l 1": "1B7l", "dec.l 2": "1BFl", "subs 4": "1B9l", "cmp.l": "1Fvl"},
    **SHIFTS,
    **{"not.w": "171w", "not.l": "173l", "extu.w": "175w", "extu.l": "177l", "neg.w": "179w"},
    **{"neg.l": "17Bl", "exts.w": "17Dw", "exts.l": "17Fl"},
    **{"mulxu.w": "52wl", "divxu.w": "53wl", "mulxs.b": "01C050rw", "mulxs.w": "01C052wl"},
    **{"divxs.b": "01D051rw", "divxs.w": "01D053wl"},
    **{"or.w": "64ww", "xor.w": "65ww", "and.w": "66ww", "or.l": "01F064ll", "xor.l": "01F065ll"},
    **{"and.l": "01F066ll", "bcc:16": "58c0iiie", "bsr:16": "5C00iiie"},
    **{"add.w #": "791wiiii", "cmp.w #": "792wiiii", "sub.w #": "793wiiii", "or.w #": "794wiiii"},
    **{"xor.w #": "795wiiii", "and.w #": "796wiiii"},
    **{
        f"{name}.l #": f"7A{n}liiiiiiii"
        for n, name in enumerate(("mov", "add", "cmp", "sub", "or", "xor", "and"))
    },
    **{"mov.l @r,": "010069pl", "mov.l ,@r": "010069ql"},
    **{"mov.l @r+,": "01006Dpl", "mov.l ,@-r": "01006Dql"},
    **{"mov.l @(d:16,r),": "01006Fpliiie", "mov.l ,@(d:16,r)": "01006Fqliiie"},
    **{"mov.b @(d:32,r),": "78p06A2r000siiii", "mov.b ,@(d:32,r)": "78p06AAr000siiii"},
    **{"mov.w @(d:32,r),": "78p06B2w000siiie", "mov.w ,@(d:32,r)": "78p06BAw000siiie"},
    **{"mov.l @(d:32,r),": "010078p06B2l000siiie", "mov.l ,@(d:32,r)": "010078p06BAl000siiie"},
    **{"mov.b @aa:16,": "6A0rEiii", "mov.b ,@aa:16": "6A8rEiii"},
    **{"mov.w @aa:16,": "6B0wEiie", "mov.w ,@aa:16": "6B8wEiie"},
    **{"mov.b @aa:32,": "6A2r004siiii", "mov.b ,@aa:32": "6AAr004siiii"},
    **{"mov.w @aa:32,": "6B2w004siiie", "mov.w ,@aa:32": "6BAw004siiie"},
    **{"mov.l @aa:16,": "01006B0lEiie", "mov.l ,@aa:16": "01006B8lEiie"},
    **{"mov.l @aa:32,": "01006B2l004siiie", "mov.l ,@aa:32": "01006BAl004siiie"},
    **{"ldm 2": "01106D7t", "ldm 3": "01206D7u", "ldm 4": "01306D7y"},
    **{"stm 2": "01106DFT", "stm 3": "01206DFU", "stm 4": "01306DFY"},
    **{"ldc @r": "014069p0", "stc @r": "014069q0", "ldc @r+": "01406Dp0", "stc @-r": "01406Dq0"},
    **{"ldc @r exr": "014169p0", "stc @r exr": "014169q0"},
    **{"jmp @aa:24": "5A0niiie", "jsr @aa:24": "5E0niiie", "rte": "5670"},
    **{"bset @aa:16": "6A18Eiii70n0", "btst @aa:16": "6A10Eiii73n0"},
    **{"bset @aa:32": "6A38004siiii70n0", "btst @aa:32": "6A30004siiii73n0"},
}


def h8_letter(source: random.Random, letter: str) -> str:
    """The digit a letter of the patterns stands for."""
    choices = {
        # A byte register, a word one, a 32-bit one (as a source: its high bit set), a pointer.
        **{"r": range(16), "w": range(16), "l": range(8), "v": range(8, 16)},
        **{"p": range(8), "q": range(8, 16), "b": range(16), "n": range(8), "c": range(16)},
        **{"s": range(4)},
        **{"e": range(0, 16, 2), "z": range(0, 16, 2)},
        # The last register of a list, by its length, for LDM; the first for STM.
        **{"t": [1, 3, 5], "u": [2, 6], "y": [3], "T": [0, 2, 4], "U": [0, 4], "Y": [0]},
    }
    return f"{source.choice(choices.get(letter, range(16))):X}"


def h8_code(source: random.Random, pattern: str, *, wide: bool) -> bytes:
    text = ""
    for at, letter in enumerate(pattern):
        if letter in "0123456789ABCDEF":
            text += letter
        elif letter == "w" and not wide:
            text += f"{source.randrange(8):X}"
        elif letter == "d" and at == len(pattern) - 1:
            text += h8_letter(source, "e")
        else:
            text += h8_letter(source, letter)
    return bytes.fromhex(text)


def decimal(name: str, ccr: int, byte: int) -> str:
    """DAA or DAS, apart when no addition or subtraction of decimal digits leaves such operands."""
    carry, half, high, low = ccr & 1, ccr >> 5 & 1, byte >> 4, byte & 15
    if name == "daa":
        usual = low <= 3 if half else high <= (2 if carry else 15)
        usual = usual and high <= (3 if carry else 15)
    else:
        usual = low >= 6 if half else low <= 9
        usual = usual and (high >= 7 - half if carry else high <= 9 - half)
    return name if usual else f"{name} (no decimal digits)"


def h8(source: random.Random) -> Iterator[Case]:
    for name, pattern in (H8 | H8_ONLY).items():
        for _ in range(2 if "bcc" in name else 1):
            pc = source.randrange(0x100, 0xF000) & ~1
            code = h8_code(source, pattern, wide=False)
            registers = {f"R{n}": value(source, 16) for n in range(8)}
            registers["R7"] = source.randrange(0x200, 0xF000) & ~1
            if name == "divxu.b":
                # The quotient must fit.
                divisor = code[1] >> 4
                byte = source.randrange(1, 256)
                shift = 0 if divisor & 8 else 8
                registers[f"R{divisor & 7}"] = byte << shift
                to = code[1] & 7
                if to != divisor & 7:
                    registers[f"R{to}"] = source.randrange(byte << 8)
            elif name == "eepmov":
                registers |= {"R4": 0x100 | source.randrange(5)}
                registers |= {f"R{n}": source.randrange(0x200, 0xF000) for n in (5, 6)}
            registers |= {"CCR": value(source, 8), "PC": pc}
            if name in ("daa", "das"):
                word = registers[f"R{code[1] & 7}"]
                byte = word & 255 if code[1] & 8 else word >> 8
                name = decimal(name, registers["CCR"], byte)
            memory: dict[Place, int] = {("program", pc + i): byte for i, byte in enumerate(code)}
            yield Case(name, registers, memory)


H8_CORE = Core(
    name="h8",
    machine=["gk2000"],
    clock=10_000_000,
    clocks_per_cycle=1,
    registers={"CCR": "ccr", "PC": "pc"} | {f"R{n}": f"r{n}" for n in range(8)},
    cases=h8,
    # The chip's peripherals, and what other parts have before this one's memory.
    # The first word is the reset vector, in the ROM that the test's processor must have.
    outside=lambda _, address: address < 2 or address >= 0xFF80 or 0xF780 <= address < 0xFD80,
    each=16,
    spares=24,
)


def h8s(source: random.Random) -> Iterator[Case]:
    for name, pattern in (H8 | H8S_ONLY).items():
        pc = 0x1000 + (source.randrange(0x70000) & ~1)
        code = h8_code(source, pattern, wide=True)
        registers = {f"ER{n}": value(source, 32) for n in range(8)}
        pointers = range(8) if "@" in name or name in ("rts", "rte") else [7]
        for n in pointers:
            registers[f"ER{n}"] = 0x400000 + (source.randrange(0x38000) & ~1)
        if "@(d:32" in name:
            registers[f"ER{code[3 if 'mov.l' in name else 1] >> 4 & 7}"] = 0x400000
        if "bsr" in name or name.startswith(("ldm", "stm", "jsr")):
            registers["ER7"] = 0x400100 + (source.randrange(0x3000) & ~3)
        registers |= {"CCR": value(source, 8), "EXR": 0x7F & value(source, 8) | 0x78, "PC": pc}
        if name in ("daa", "das"):
            word = registers[f"ER{code[1] & 7}"]
            byte = word & 255 if code[1] & 8 else word >> 8 & 255
            name = decimal(name, registers["CCR"], byte)
        memory: dict[Place, int] = {("program", pc + i): byte for i, byte in enumerate(code)}
        if name in ("rts", "rte"):
            # An address in the program, and what RTE takes with it: the CCR.
            to = value(source, 8) << 24 | source.randrange(0x70000) & ~1
            for i, byte in enumerate(to.to_bytes(4, "big")):
                memory["program", registers["ER7"] + i] = byte
        yield Case(name, registers, memory)


H8S_CORE = Core(
    name="h8s",
    machine=["sdiamond"],
    clock=25_000_000,
    clocks_per_cycle=1,
    registers={"CCR": "ccr", "EXR": "exr", "PC": "pc"} | {f"ER{n}": f"er{n}" for n in range(8)},
    cases=h8s,
    # But for the program's ROM, the external RAM and the chip's.
    outside=lambda _, address: (
        not (address < 0x80000 or 0x400000 <= address < 0x440000 or 0xFFDC00 <= address < 0xFFFC00)
    ),
    each=8,
    spares=14,
)
