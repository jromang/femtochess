# Register use across branches on CoreP4X

## Physical board on 2026-12-20

Each cell gives guest seconds divided by wall seconds during search
on a 400 MHz CoreP4X. The [previous run](llvm-68k.csv) and the [new
run](block-flow.csv) used the same four sets and openings. There was
one trial per opening in each build. Small differences can include
variation in firmware layout and scheduling.

| Set | 1.Na3 before | After | 1.g4 before | After |
|---|---:|---:|---:|---:|
| V5 | 0.4905× | 0.4877× | 1.1089× | 1.1368× |
| V11 | 0.7129× | 0.7248× | 8.2162× | 8.2179× |
| V10 | 1.6997× | 1.7262× | 8.0003× | 7.7324× |
| Kasparov SPARC | 1.0216× | 1.0246× | 1.6716× | 1.7020× |

All eight replies and all 24 guest durations matched. The eight
searches took 45.519 s in total, down from 45.791 s. On 1.Na3 the V11
saved 166 ms but still exceeded its 7.2 s budget by 2.734 s. SPARC
finished with 240 ms to spare. V10 took 10 ms longer on 1.g4.

The V5 spent 15.789 s on 7.700 s of 1.Na3 search, 91 ms longer than
before. Fewer RV32 instructions in the serial test did not translate
into a measurable speedup here. Both emulated CPUs exchange their
latch state every 64 guest clocks. A useful next measurement is the
time each physical core spends waiting at those exchanges, separately
from native execution and interpreter fallback. V5 needs about 2.05×
its current throughput on this opening and V11 about 1.38×.

The diagnostic image was 10,953,344 bytes
(SHA-256 `6dd46819060a3950beb9f4750ecf68f4e0c6c42b48b7eb0281347d96972f326a`).
The new regular game candidate was 10,900,864 bytes
(SHA-256 `4c1b0abee2587ec2fe7bdb913897889de102aabca728eb2a314d7957431dd0e1`).
It passed image and bootloader compatibility checks and grew by 2,080
bytes. The installed 10,837,952-byte game was verified before testing,
then restored and verified after the diagnostic. It confirmed startup
after 77 s. Both boots logged a failed panel I²C transaction before
detecting the CST3530 touch controller. Three additional touch reads
failed on the restored game. [Issue #228](https://github.com/jromang/femtochess/issues/228)
tracks these errors. The benchmark does not exercise touch input.

## RV32 execution counts

The [phase counts](../block-flow.csv) compare the same RV32 Linux
harness with the engine at `d21790c` and the new implementation. Each
number below is in millions of RV32 instructions per guest second of
search. QEMU uses the serial V5 scheduler. The board runs both CPUs
on separate cores.

| Set | 1.Na3 before | After | Reduction | 1.g4 before | After | Reduction |
|---|---:|---:|---:|---:|---:|---:|
| V5 | 298.816 | 280.201 | 6.23% | 285.231 | 264.662 | 7.21% |
| V11 | 321.237 | 315.720 | 1.72% | 30.055 | 30.066 | −0.04% |
| V10 | 129.039 | 127.229 | 1.40% | 28.140 | 28.153 | −0.05% |
| V4 | 62.805 | 62.451 | 0.56% | 192.397 | 191.074 | 0.69% |

* The 68000 scheduler can enter a live register frame and finish a
  short time slice without entering the interpreter loop. An early
  return still handles a display scan or a single interpreted step.
  Inlining that step matters for the V4. Without it, the 1.g4 count
  rose to 223.776 million.
* The 68k emitter retains both operands of a comparison for an adjacent
  conditional branch. Direct entry at the branch uses the guest flags.
  Rebuilding the A6 frame pointer invalidates the operands.
* The shared RV32 pass propagates register use backwards through forward
  branches. It can discard a calculation only if both paths overwrite
  its result before any use. It preserves memory accesses and treats
  calls, indirect jumps and unresolved backward edges conservatively.
  The live masks reuse the relocation buffer.

One V11 block ran 678,853 times in both 1.Na3 profiles. The first six
instructions decrement a byte and preserve X. The remaining instructions
compare that byte with 15 and branch on unsigned greater than. The block
went from 19 to 14 instructions, saving 3,394,265 executions. The branch
tests the operands directly while NZ and CV remain available on exit.

```asm
# Before                      # After
li      t2,15                 sext.b  s0,s2
sext.b  s0,s2                 sltiu   a4,s0,15
sext.b  ra,t2                 addi    t2,s0,-15
sltu    a4,s0,ra              sext.b  a0,t2
sub     t2,s0,ra              slt     t2,s0,a0
sext.b  a0,t2                 sh1add  a4,t2,a4
xor     s0,t2,a0              li      ra,15
snez    s0,s0                 bltu    ra,s0,target
sh1add  a4,s0,a4
andi    s0,a4,1
seqz    t2,a0
or      s0,s0,t2
beqz    s0,target
```

In the two regular game ELFs, `llvm-objdump -dC` shows that the
`Classic::run` prologue reserves 80 bytes on the stack, down from
128. It saves ra and s0 through s9. The old prologue saved ra and
s0 through s11. Calls that reach the interpreter can allocate another
frame in `resume`.

## Validation and reproduction

Checked RV32 replay covered 1,178,026,290 guest instructions across
the eight searches and their setup. The V5 used the serial scheduler
in those runs. A separate two-thread V5 test checked 4,617,649 main
CPU instructions with `NA3_MS=600`. The two-thread run without replay
returned 1...d5 after 1.Na3 with the same guest durations.

The opcode checks covered 33,814 MC68000 forms, 33,881 later 68k
forms, 55,979 H8, 46,949 H8S, 58,369 AVR and 6,324 SPARClite cases.
Additional replay exercises all 14 conditional branches after compares
and tests, including independent entry at Bcc, signed overflow and A6
postincrement. All 84 release host test binaries passed with 902 tests
run and 25 ignored.

Use the [previous reproduction commands](llvm-68k.md#reproduction)
with `d21790c` as the archive revision. For the [physical test](../../../../tools/vintage/rv32/corep4x/README.md#reproduction),
select `FEMTOCHESS_BENCH_SETS="feagv5 osa_sparc feagv11 feagv10"`.
