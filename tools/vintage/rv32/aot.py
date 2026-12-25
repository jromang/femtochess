"""Experimental, local-only 68040 AOT backend for the Linux RV32 harness.

Reuse the 68k decoder, clock guards and side exits. Lift the uncompressed
linked RV32 subset to freestanding C for Clang/LLVM. Unsupported operations
abort generation. Never feed an external native image to the emulator.
"""

import argparse
import struct
import subprocess
from collections import Counter
from pathlib import Path

SLOTS = 8192


def words(path: Path) -> tuple[int, ...]:
    data = path.read_bytes()
    return struct.unpack(f"<{len(data) // 4}I", data)


def profile(directory: Path, limit: int) -> list[int]:
    address, _, _ = map(int, (directory / "layout").read_text().split())
    hits = Counter()
    for line in (directory / "profile").read_text().splitlines():
        if line.startswith("dispatch "):
            _, pc, count = line.split()
            hits[int(pc)] += int(count)
    # Byte offsets are relative to the table, after the initial JAL.
    table = words(directory / "compact")[1 : SLOTS + 1]
    by_pc = Counter({2 * i: hits[address + 4 + offset] for i, offset in enumerate(table)})
    top = [(pc, count) for pc, count in by_pc.most_common(limit) if count]
    if not top:
        raise ValueError("no dispatcher samples for this region")
    print(f"{len(top)} entries, {sum(n for _, n in top)}/{by_pc.total()} dispatches")
    return [pc for pc, _ in top]


def signed(x: int, width: int) -> int:
    return x - (1 << width) if x >> (width - 1) else x


def arithmetic(w: int, a: str, b: str) -> str:
    # All register arithmetic wraps at 32 bits. Cast only where the RV32
    # instruction interprets its input as signed.
    if w & 127 == 0x37:
        return f"{w & ~4095}u"
    if w & 127 == 0x33:
        if w & 0xFE00707F == 0x08004033 and b != "r0":
            raise ValueError("unexpected zext.h encoding")
        return {
            0x33: f"{a}+{b}",
            0x40000033: f"{a}-{b}",
            0x2033: f"(int){a}<(int){b}",
            0x3033: f"{a}<{b}",
            0x4033: f"{a}^{b}",
            0x5033: f"{a}>>({b}&31)",
            0x6033: f"{a}|{b}",
            0x7033: f"{a}&{b}",
            0x40004033: f"~({a}^{b})",
            0x40007033: f"{a}&~{b}",
            0x2000033: f"{a}*{b}",
            0x2005033: f"{b}?{a}/{b}:~0u",
            0x0A005033: f"{a}<{b}?{a}:{b}",
            0x20002033: f"({a}<<1)+{b}",
            0x20004033: f"({a}<<2)+{b}",
            0x20006033: f"({a}<<3)+{b}",
            0x28001033: f"{a}|(1u<<({b}&31))",
            0x48005033: f"({a}>>({b}&31))&1",
            0x08004033: f"(unsigned short){a}",
        }[w & 0xFE00707F]
    if w & 127 != 0x13:
        raise ValueError(f"unexpected operation {w:#010x}")
    kind = (w >> 12) & 7
    imm = w >> 20
    k = signed(imm, 12) & 0xFFFFFFFF
    if kind not in (1, 5):
        op = {0: "+", 3: "<", 4: "^", 6: "|", 7: "&"}[kind]
        return f"{a}{op}{k}u"
    if kind == 1 and imm in (0x604, 0x605):
        return f"(signed char){a}" if imm == 0x604 else f"(short){a}"
    if kind == 5 and imm == 0x698:
        return f"__builtin_bswap32({a})"
    s = imm & 31
    return {
        (1, 0): f"{a}<<{s}",
        (5, 0): f"{a}>>{s}",
        (5, 0x20): f"(int){a}>>{s}",
        (5, 0x24): f"({a}>>{s})&1",
        (5, 0x30): f"__builtin_rotateright32({a},{s})",
    }[kind, imm >> 5]


def instruction(i: int, w: int) -> tuple[str, list[int]]:
    """Return one C statement and the reachable successors (word indices)."""
    op, rd, kind = w & 127, (w >> 7) & 31, (w >> 12) & 7
    a, b = f"r{w >> 15 & 31}", f"r{w >> 20 & 31}"
    if op in (0x63, 0x6F):
        if op == 0x63:
            delta = signed(
                (w >> 31 << 12) | ((w >> 7 & 1) << 11) | ((w >> 25 & 63) << 5) | (rd & 30), 13
            )
        elif rd == 0:
            delta = signed(
                (w >> 31 << 20) | (w & 0xFF000) | ((w >> 20 & 1) << 11) | (w >> 20 & 0x7FE), 21
            )
        else:
            raise ValueError("unexpected call")
        if delta % 4:
            raise ValueError("unaligned target")
        dest = i + delta // 4
        if op == 0x6F:
            return f"goto L{dest};", [dest]
        if kind in (4, 5):
            a, b = "(int)" + a, "(int)" + b
        cond = {0: "==", 1: "!=", 4: "<", 5: ">=", 6: "<", 7: ">="}[kind]
        return f"if ({a}{cond}{b}) goto L{dest};", [dest, i + 1]
    if op in (3, 0x23):
        if (op == 3 and not rd) or (op == 0x23 and kind > 2):
            raise ValueError("unexpected memory operation")
        offset = signed(w >> 20 if op == 3 else (w >> 25 << 5) | rd, 12)
        ty = {0: "signed char", 1: "short", 2: "U", 4: "unsigned char", 5: "unsigned short"}[kind]
        if a == "r2":
            if kind != 2 or offset % 4 or not 0 <= offset < 80:
                raise ValueError("unexpected stack access")
            slot = f"stack[{offset // 4}]"
        else:
            slot = f"*({ty}*)({a}+({offset}))"
        stmt = f"r{rd}={slot};" if op == 3 else f"{slot}={b};"
    else:
        expr = arithmetic(w, a, b)
        stmt = f"r{rd}={expr};" if rd else ";"
    return stmt, [i + 1]


def generate(directory: Path, pcs: list[int]) -> None:
    raw = words(directory / "raw")
    _, dispatch, end = map(int, (directory / "layout").read_text().split())
    # Replace the table base and the native stack allocation with C locals.
    # Lift the emitter's prologue and epilogue, including A5 and cycle checks.
    prologue = 1 + SLOTS
    if (
        raw[prologue] & 0xFFF != 0x317
        or raw[prologue + 1] != 0xFB010113
        or end != dispatch + 5
        or raw[dispatch:end] != (0x03812303, 0x2060A433, 0x00042403, 0x00830433, 0x00040067)
    ):
        raise ValueError("unexpected 68040 ABI")
    if any(raw[1 + pc // 2] % 4 for pc in pcs):
        raise ValueError("unaligned entry")
    entries = {pc: 1 + raw[1 + pc // 2] // 4 for pc in pcs}
    todo = [prologue + 2, *entries.values()]
    code = {}
    while todo:
        i = todo.pop()
        if i in code:
            continue
        if not prologue + 2 <= i < len(raw):
            raise ValueError(f"invalid label {i}")
        if i == dispatch:
            cases = [f"case {pc}: goto L{target};" for pc, target in entries.items()]
            code[i] = "switch (r1) {\n" + "\n".join(cases) + f"\ndefault: cold=1; goto L{end}; }}"
            todo.append(end)
        elif raw[i] == 0x8067:
            code[i] = "goto finish;"
        else:
            code[i], targets = instruction(i, raw[i])
            todo.extend(targets)
    print(f"{len(code)} reachable words of {len(raw) - prologue}")
    with (directory / "region.c").open("w") as out:
        print(
            """typedef unsigned U;
static const unsigned char expected[] = {
#embed "raw"
};
int v11_matches(const U *data, U bytes) {
    return bytes == sizeof expected && !__builtin_memcmp(data, expected, bytes);
}
typedef void (*Entry)(U*, unsigned char*, const unsigned char*, unsigned char*);
void v11(U *f, unsigned char *ram, const unsigned char *rom, unsigned char *hash, Entry jit) {
    U stack[20], cold=0;
""",
            file=out,
        )
        print("U " + ",".join(f"r{i}=0" for i in range(32)) + ";", file=out)
        print("r10=(U)f; r11=(U)ram; r12=(U)rom; r13=(U)hash;", file=out)
        for i in sorted(code):
            print(f"L{i}: {code[i]}", file=out)
        print(
            """finish:
    if (cold) {
        U prior=f[18];
        jit(f,ram,rom,hash);
        f[18]+=prior;
    }
}""",
            file=out,
        )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--training", type=Path)
    parser.add_argument("--entries", type=int, default=100)
    parser.add_argument("--opt", choices=["O3", "Os", "Oz"], default="O3")
    args = parser.parse_args()
    base = args.directory
    generate(base, profile(args.training or base, args.entries))
    subprocess.run(
        [
            "clang",
            "--target=riscv32",
            "-march=rv32imafdc_zba_zbb_zbs",
            "-mabi=ilp32d",
            "-std=c23",
            "-" + args.opt,
            "-ffreestanding",
            "-fno-strict-aliasing",
            "-c",
            base / "region.c",
            "-o",
            base / "region.o",
        ],
        check=True,
    )


if __name__ == "__main__":
    main()
