"""Translate a complete read-only V11 68040 routine to LLVM IR for RV32.

The compact image supplies entry points and profile labels only. Instruction
semantics, control flow and timing come from the original 68k text.
"""

import argparse
import hashlib
import re
import struct
import subprocess
from collections import Counter
from pathlib import Path

from aot import SLOTS, signed, words

# Offsets in the RAM engine. All RTS paths share the checked JIT return.
ENTRY, RTS = 0xBF4, 0xC80
# Fixed register contract of jit68k/region/emit.rs. x1, x6, x7 and x8 are
# scratch. x1 returns to the bridge, x6 reports success or the replay count.
LIVE = [5, *range(9, 32)]
NZ, RAM, LEFT, X, CV = 10, 11, 12, 13, 14
D, A, PAGE = 16, 24, 29


# An IR name or a constant.
Value = str | int


def edges(directory: Path) -> Counter[tuple[int, int]]:
    base = int((directory / "layout").read_text().split()[0])
    table = words(directory / "compact")[1 : SLOTS + 1]
    guest = {base + 4 + offset: i * 2 for i, offset in enumerate(table)}
    counts = Counter()
    for line in (directory / "profile").read_text().splitlines():
        if line.startswith("edge "):
            fall, dest, skipped, taken = map(int, line.split()[1:])
            if fall in guest:
                counts[guest[fall], guest[fall]] += skipped
                if dest in guest:
                    counts[guest[fall], guest[dest]] += taken
    return counts


class Function:
    def __init__(self, directory: Path, profile: Counter[tuple[int, int]], checked: bool) -> None:
        self.text = (directory / "guest").read_bytes()
        self.base, self.anchor = map(int, (directory / "bases").read_text().split())
        if len(self.text) != 0x4000:
            raise ValueError("unexpected guest bank")
        # Range proofs below apply only to this exact instruction stream.
        digest = hashlib.sha256(self.text[ENTRY : RTS + 2]).hexdigest()
        if digest != "244ec0c63f3c9d0e50b05a7fefb1de9987735c022cc9057edb430be2d94a0db9":
            raise ValueError("unrecognized 68040 routine")
        if (self.base, self.anchor) != (0x1018000, 0x101CCE0):
            raise ValueError("unexpected RAM or A5 base")
        self.profile = profile
        self.checked = checked
        self.lines = []
        self.metadata = []
        self.serial = 0
        self.pc = ENTRY

    def emit(self, line: str) -> None:
        self.lines.append(line)

    def value(self, expr: str) -> str:
        self.serial += 1
        name = f"%v{self.serial}"
        self.emit(f"  {name} = {expr}")
        return name

    def get(self, reg: int) -> str:
        return self.value(f"load i32, ptr %r{reg}")

    def put(self, reg: int, value: Value) -> None:
        self.emit(f"  store i32 {value}, ptr %r{reg}")

    def binary(self, op: str, a: Value, b: Value) -> str:
        return self.value(f"{op} i32 {a}, {b}")

    def cast(self, value: Value, bits: int, signed_value: bool = False) -> str:
        low = self.value(f"trunc i32 {value} to i{bits}")
        op = "sext" if signed_value else "zext"
        return self.value(f"{op} i{bits} {low} to i32")

    def guard(self, test: str) -> None:
        label = f"ok{self.serial}"
        self.emit(f"  br i1 {test}, label %{label}, label %cold")
        self.emit(label + ":")

    def fetch(self) -> int:
        (word,) = struct.unpack_from(">H", self.text, self.pc)
        self.pc += 2
        return word

    def operand(self, ea: int, bits: int) -> str | int:
        if ea < 8:
            return self.get(D + ea)
        if ea == 60:
            return self.fetch()
        if bits != 8 or not 40 <= ea <= 55:
            raise ValueError(f"unsupported effective address at {self.pc - 2:x}")
        reg = A + (ea & 7)
        addr = self.anchor if reg == PAGE else self.get(reg)
        ext = self.fetch()
        if ea < 48:
            disp = signed(ext, 16)
        else:
            if ext & 0x8F00:
                raise ValueError("only unscaled Dn.W indices are supported")
            disp = signed(ext & 255, 8)
            index = self.cast(self.get(D + (ext >> 12)), 8)
            addr = self.binary("add", addr, index)
        offset = self.binary("add", addr, disp - self.base)
        # The 68040 emitter biases the host RAM pointer by 2048 bytes.
        page = reg == PAGE
        ptr = self.binary(
            "add",
            self.get(PAGE if page else RAM),
            self.binary("sub", offset, 0x5800 if page else 2048),
        )
        ptr = self.value(f"inttoptr i32 {ptr} to ptr")
        self.cost += 4
        byte = self.value(f"load i8, ptr {ptr}")
        return self.value(f"zext i8 {byte} to i32")

    def result(self, reg: int | None, value: Value, bits: int, cv: Value = 0) -> None:
        self.put(NZ, self.cast(value, bits, True))
        self.put(CV, cv)
        if reg is not None:
            high = self.binary("and", self.get(reg), -(1 << bits))
            self.put(reg, self.binary("or", high, self.cast(value, bits)))

    def lower(self, pc: int, op: int) -> tuple[str, int] | None:
        ea, dst = op & 63, D + ((op >> 9) & 7)
        if op & 0xFFF8 == 0x0800:  # BTST #n,Dn preserves N, V and C.
            bit = self.fetch() & 31
            self.put(CV, self.binary("xor", self.get(CV), self.binary("and", self.get(NZ), -4)))
            self.put(NZ, self.binary("and", self.binary("lshr", self.get(D + ea), bit), 1))
        elif op & 0xF000 == 0x6000 and op & 255 not in (0, 255):
            target = pc + 2 + signed(op & 255, 8)
            cc = (op >> 8) & 15
            nz = self.get(NZ)
            if cc == 2:  # BHI
                test = self.value(f"icmp ne i32 {nz}, 0")
                carry = self.binary("and", self.get(CV), 1)
                clear = self.binary("icmp eq", carry, 0)
                test = self.value(f"and i1 {test}, {clear}")
            elif cc == 11:  # BMI
                test = self.binary("icmp slt", self.binary("xor", nz, self.get(CV)), 0)
            else:
                test = self.binary({6: "icmp ne", 7: "icmp eq"}[cc], nz, 0)
            return test, target
        elif op & 0xF1FF == 0x41FA:  # LEA d16(PC),An
            if dst + 8 == PAGE:
                raise ValueError("cannot redefine the guarded A5")
            self.put(dst + 8, self.base + self.pc + signed(self.fetch(), 16))
        elif op & 0xF100 == 0x7000:
            value = signed(op & 255, 8)
            self.put(dst, value)
            self.put(NZ, value)
            self.put(CV, 0)
        elif op & 0xF1C0 in (0x1000, 0x3000):  # MOVE to Dn
            bits = 8 if op < 0x3000 else 16
            self.result(dst, self.operand(ea, bits), bits)
        elif op & 0xF1C0 in (0x9000, 0xB000):  # SUB.B or CMP.B
            lhs = self.cast(self.get(dst), 8, True)
            rhs = self.cast(self.operand(ea, 8), 8, True)
            diff = self.binary("sub", lhs, rhs)
            carry = self.binary("icmp ult", lhs, rhs)
            overflow = self.binary("icmp ne", diff, self.cast(diff, 8, True))
            c = self.value(f"zext i1 {carry} to i32")
            v = self.value(f"zext i1 {overflow} to i32")
            if op < 0xB000:
                self.put(X, c)
            self.result(
                dst if op < 0xB000 else None,
                diff,
                8,
                self.binary("or", c, self.binary("shl", v, 1)),
            )
        elif op & 0xF1C0 in (0x8000, 0xC000, 0xC040):
            bits = 16 if op & 64 else 8
            rhs = self.operand(ea, bits)
            self.result(dst, self.binary("or" if op < 0xC000 else "and", self.get(dst), rhs), bits)
        elif op & 0xF1F8 == 0xB100:
            self.result(D + ea, self.binary("xor", self.get(D + ea), self.get(dst)), 8)
        elif op & 0xFFF8 == 0x0A00:
            self.result(D + ea, self.binary("xor", self.get(D + ea), self.fetch()), 8)
        elif op & 0xFFF8 == 0x4240:
            self.result(D + ea, 0, 16)
        else:
            raise ValueError(f"unsupported 68k word {op:04x} at {pc:04x}")
        return None

    def output(self, success: bool) -> None:
        values: list[Value] = [self.get(i) if success else f"%in{i}" for i in LIVE]
        count = self.get(6) if self.checked else 1
        values.append(count if success else 0)
        binds = ",".join(f"{{x{i}}}" for i in [*LIVE, 6])
        args = ", ".join(f"i32 {v}" for v in values)
        self.emit(f'  call void asm sideeffect "", "{binds}"({args})')
        self.emit("  ret void")

    def generate(self) -> str:
        self.emit('target triple = "riscv32"')
        self.emit("define ghccc void @direct() {")
        ty = "{" + ",".join(["i32"] * len(LIVE)) + "}"
        regs = ",".join(f"={{x{i}}}" for i in LIVE)
        self.emit(f'  %args = call {ty} asm sideeffect "", "{regs}"()')
        for i in [*LIVE, 6]:
            self.emit(f"  %r{i} = alloca i32")
        for j, i in enumerate(LIVE):
            self.emit(f"  %in{i} = extractvalue {ty} %args, {j}")
            self.put(i, f"%in{i}")
        self.put(6, 0)
        reserve = 4 * (RTS - ENTRY + 8 * (0xC70 - 0xC36))
        self.guard(self.binary("icmp sge", self.get(LEFT), reserve))
        self.emit(f"  br label %pc{ENTRY}")
        starts, targets = set(), set()
        while self.pc <= RTS:
            pc = self.pc
            starts.add(pc)
            self.emit(f"pc{pc}:")
            op = self.fetch()
            if op == 0x4E75:
                self.emit("  br label %done")
                continue
            self.cost = 0
            branch = self.lower(pc, op)
            cost = self.cost + 2 * (self.pc - pc)
            left = self.binary("sub", self.get(LEFT), cost)
            if cost > 4 * (self.pc - pc):
                raise ValueError("clock bound exceeded")
            self.put(LEFT, left)
            if self.checked:
                self.put(6, self.binary("add", self.get(6), 1))
            targets.add(self.pc)
            if not branch:
                self.emit(f"  br label %pc{self.pc}")
                continue
            test, target = branch
            targets.add(target)
            yes, no = self.profile[self.pc, target], self.profile[self.pc, self.pc]
            suffix = ""
            if yes + no:
                tag = len(self.metadata)
                self.metadata.append(
                    f'!{tag} = !{{!"branch_weights", i32 {1 + yes}, i32 {1 + no}}}'
                )
                suffix = f", !prof !{tag}"
            self.emit(f"  br i1 {test}, label %pc{target}, label %pc{self.pc}{suffix}")
        if targets - starts or op != 0x4E75:
            raise ValueError("invalid branch or missing RTS")
        self.emit("done:")
        self.output(True)
        self.emit("cold:")
        self.output(False)
        self.emit("}")
        return "\n".join(self.lines + self.metadata) + "\n"


def call_site(code: bytes, slots: list[int]) -> int:
    """Find the direct link at the end of BSR.W from the caller."""
    start = slots[0x292 // 2]
    stop = slots[0x29A // 2]
    i = start
    while i < stop:
        (word,) = struct.unpack_from("<I", code, i)
        if word & 0xFFF == 0x6F:
            delta = signed(
                (word >> 31 << 20) | (word & 0xFF000) | (word >> 20 & 0x7FE) | (word >> 9 & 0x800),
                21,
            )
            if i + delta == slots[ENTRY // 2]:
                return i
        i += 4 if word & 3 == 3 else 2
    raise ValueError("no direct BSR link to the selected routine")


def spill_frame(asm: str) -> int:
    """Validate the boundary of the live-register fragment before linking."""
    # An empty inline asm declares fixed live-ins. LLVM can schedule
    # constants before that declaration and overwrite the incoming RAM
    # base. Only scratch registers are safe there. No code may run between
    # the outgoing register assignment and the return to the bridge.
    markers = asm.split("#NO_APP")
    if len(markers) < 3 or "direct:" not in markers[0]:
        raise ValueError("missing register boundaries")
    for line in markers[0].split("direct:", 1)[1].splitlines():
        inst = line.partition("#")[0].strip()
        if inst and not re.fullmatch(r"lui\s+(t1|t2|s0),\s*\d+", inst):
            raise ValueError(f"unsafe instruction before live-ins: {inst}")
    if any(not re.match(r"\s*ret\b", part) for part in markers[2:]):
        raise ValueError("unexpected instruction after live-outs")
    size = 0
    for line in asm.splitlines():
        inst = line.partition("#")[0]
        if re.search(r"\b(ra|gp|tp|call|tail)\b", inst):
            raise ValueError(f"unexpected register or call: {line}")
        if re.search(r"\bsp\b", inst):
            m = re.fullmatch(r"\s*(?:l[bhw]u?|s[bhw])\s+\w+,\s*(\d+)\(sp\)\s*", inst)
            if not m:
                raise ValueError(f"unexpected stack use: {line}")
            size = max(size, (int(m[1]) + 4 + 15) & ~15)
        elif re.match(r"\s*s[bhw]\s", inst):
            raise ValueError("read-only function wrote outside its spill frame")
    if size > 512:
        raise ValueError("spill frame too large")
    return size


def link(directory: Path, checked: bool) -> None:
    code = (directory / "compact").read_bytes()
    slots = [4 + off for off in struct.unpack_from(f"<{SLOTS}I", code, 4)]
    site = call_site(code, slots)
    asm = (directory / "routine.s").read_text()
    size = spill_frame(asm)
    steps = "lw t2,68(sp)\nadd t2,t2,t1\nsw t2,68(sp)" if checked else ""
    # Only the selected incoming call changes. The original implementation
    # remains reachable on a budget or address miss. Both paths use JIT RTS.
    # Check all specializations before LLVM touches guest registers.
    # Eight back edges maximum. Each word costs at most eight clocks.
    glue = f"""
.text
.option push
.option norvc
.option norelax
.incbin "compact", 0, {site}
j bridge
.incbin "compact", {site + 4}, {slots[ENTRY // 2] - site - 4}
original:
.incbin "compact", {slots[ENTRY // 2]}, {slots[RTS // 2] - slots[ENTRY // 2]}
resume:
.incbin "compact", {slots[RTS // 2]}
bridge:
or t1,a7,s2
slli t1,t1,16
srli t1,t1,24
bnez t1,retry
sub t1,t3,t0
addi t1,t1,-128
addi t2,a5,-391
bgeu t1,t2,retry
addi sp,sp,-{size}
jal ra,direct
addi sp,sp,{size}
beqz t1,retry
{steps}
j resume
retry:
j original
.option pop
"""
    (directory / "linked.s").write_text(glue + asm)
    subprocess.run(
        [
            "llvm-mc",
            "-triple=riscv32",
            "-mattr=+m,+f,+d,+c,+zba,+zbb,+zbs",
            "-filetype=obj",
            "linked.s",
            "-o",
            "linked.o",
        ],
        cwd=directory,
        check=True,
    )
    subprocess.run(
        [
            "ld.lld",
            "--no-relax",
            "--oformat=binary",
            "--image-base=0",
            "-Ttext=0",
            "linked.o",
            "-o",
            "direct.bin",
        ],
        cwd=directory,
        check=True,
    )
    image = (directory / "direct.bin").read_bytes()
    if image[:site] != code[:site] or image[site + 4 : len(code)] != code[site + 4 :]:
        raise ValueError("link changed unrelated code")
    print(f"Added {len(image) - len(code)} bytes, stack {size} bytes, call site {site:#x}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--training", type=Path)
    parser.add_argument("--checked", action="store_true")
    parser.add_argument("--unweighted", action="store_true")
    args = parser.parse_args()
    directory = args.directory
    profile = Counter() if args.unweighted else edges(args.training or directory)
    function = Function(directory, profile, args.checked)
    (directory / "routine.ll").write_text(function.generate())
    print(f"Profiled {len(function.metadata)} branches")
    subprocess.run(["opt", "-O3", "routine.ll", "-o", "routine.bc"], cwd=directory, check=True)
    subprocess.run(
        [
            "llc",
            "-O3",
            "-mattr=+m,+f,+d,+c,+zba,+zbb,+zbs,+reserve-x1",
            "routine.bc",
            "-o",
            "routine.s",
        ],
        cwd=directory,
        check=True,
    )
    link(directory, args.checked)


if __name__ == "__main__":
    main()
