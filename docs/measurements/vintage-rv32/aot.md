# LLVM ahead-of-time experiment on Fidelity V11

## Direct 68040 to LLVM IR checkpoint, 2026-12-20

Local branch `feature/v11-llvm-aot`, based on `0d4b2b1`. Work paused
after the Linux RV32 tests. No board connection, firmware change or
physical speed measurement was involved. The previous CoreP4X figure
for 1.Na3 remains 0.725× with the JIT.

[direct.py](../../../tools/vintage/rv32/direct.py) translates one complete read-only routine in the
local V11 RAM engine (offsets 0xbf4 through 0xc80) from 68040 words to
LLVM IR. The benchmark redirects one incoming BSR to the compiled routine
and reuses the JIT's checked RTS. Other callers keep their original code.
The LLVM object uses the JIT register layout and a small assembly bridge.
Fourteen branch weights came from a 1.Na3 trace.

| 1.Na3 search | Millions of RV32 instructions per guest second | Change from paired JIT |
|---|---:|---:|
| JIT | 315.720 | — |
| First direct IR with individual clock checks | 317.353 | +0.52% |
| Grouped clock checks | 315.774 | +0.02% |
| Final direct IR without branch weights | 314.877 | −0.27% |
| Final direct IR with branch weights | 314.560 | −0.37% |

The final release image adds 938 bytes to the linked region and uses
32 extra stack bytes. The bridge ran 442,866 times in the 1.Na3 run.
441,036 calls completed in LLVM and 1,830 returned to the original JIT.
1.g4 never entered this function.

The [paired first-move results](aot-openings.csv) cover all 20 legal
openings. Replies and guest durations matched throughout. Excluding
1.Na3, the 19 searches went from 9,081,649,648 to 9,053,366,450 RV32
instructions in total, a reduction of 0.311%. Five of those openings
showed a material reduction. The remaining fourteen differed by only
50 instructions each. Interpreter replay passed for 1.Na3 (337,010,417
guest instructions), 1.g4 (6,900,401) and 1.h3 (114,315,240), across
all tiers.

### Guard assumptions and outstanding work

The code generator checks the exact routine digest, base and A5 value.
The harness checks the full guest text and native layout. D1.W and
D2.W must be byte indices at entry. D5.W inherits one of them. The
indexed D6 and D7 reads follow zero tests that clear their upper byte.
A4 must cover all byte reads from A4−128 through A4+263. Other bases
are constant. Any failed entry guard goes to the JIT.

The only loop subtracts a nonzero byte from D5.B until the 0x88 mask
is nonzero or another exit fires. For a step with lowest set bit k,
a power-of-two number of steps flips bit 3 if k is below 4, or bit 7
otherwise. This takes at most eight steps. Exhaustive enumeration of
all 256 starting bytes and 255 nonzero steps confirmed at most nine
iterations. There are at most eight backward edges. The reserve of
2,416 clocks covers a full traversal and eight extra loop bodies at
four clocks per byte. The emitted code charges only the path taken.

An intermediate variant crashed under QEMU when LLVM hoisted a write
to the RAM register before the fixed-register inputs. It was discarded.
The final build keeps the clock guard in IR and checks the assembly for
unexpected live-in writes, live-out changes and stack accesses.
Dedicated regression tests for these checks and the loop bound are
still to be added. The next performance experiment would be a second
hot routine and a fresh paired campaign. No physical test is pending
in the background.

To reproduce with the local ROM directory and the LLVM tools below,
use the following commands. The first run prints its temporary directory.
Substitute that directory for `$work` in the paired run. The two-opening
replay option covers 1.Na3 and 1.g4. The additional 1.h3 check was run
separately.

```sh
AOT_BACKEND=direct AOT_CHECK=1 bash tools/vintage/rv32/aot.sh "$FEMTOCHESS_ROMS"
python3 -B tools/vintage/rv32/aot_openings.py "$work/release/build" "$FEMTOCHESS_ROMS/feagv11.zip"
FIRST_MOVE=h2h3 AOT_REQUIRE=1 qemu-riscv32 "$work/check/build/bench" feagv11 < "$FEMTOCHESS_ROMS/feagv11.zip"
AOT_BACKEND=direct AOT_PGO=0 bash tools/vintage/rv32/aot.sh "$FEMTOCHESS_ROMS"
```

## Earlier experiment using lifted RV32 regions

Keep the current JIT on the board. In the 2026-12-20 Linux RV32
experiment based on `0d4b2b1`, every LLVM variant executed more instructions
during both searches. The best variant increased the count by 0.85% on
1.Na3 and 4.80% on 1.g4. The last [CoreP4X measurement](corep4x/block-flow.md)
was 0.725× on 1.Na3 with the JIT. This experiment ran only under QEMU.
Instruction counts alone cannot predict cache behavior or board speed.

Search costs below are millions of RV32 instructions per guest second.
Both modes of each executable share the normal tier 2 policy. The baseline
disables only the LLVM entry. The training opening was 1.Na3. All variants
also ran the unseen 1.g4 opening and returned the same moves and guest
durations as the baseline, 1...e6 in 7.200000134 guest seconds and 1...d5
in 2.2 guest seconds.

| LLVM entries | Dispatch share | Object .text bytes | Stack bytes | 1.Na3 | 1.g4 |
|---|---:|---:|---:|---:|---:|
| JIT | | | 80 | 315.736 | 30.072 |
| 8 at -O3 | 49.2% | 35,020 | 416 | 318.410 | 31.517 |
| 32 at -O3 | 89.0% | 164,940 | 800 | 320.587 | 32.693 |
| 100 at -O3 | 98.8% | 178,986 | 928 | 320.602 | 32.561 |
| 100 at -Os | 98.8% | 189,446 | 1,232 | 322.408 | 33.486 |
| 100 at -Oz | 98.8% | 192,240 | 1,440 | 324.421 | 35.323 |

The profile counts destinations of the dispatcher's indirect jump during
boot, input and search with tier 2 disabled. Direct edges are followed
statically. The share describes those jumps alone. The 100-entry object
reaches 37,115 of 128,086 uncompressed words. Its LLVM function reserves
928 stack bytes in the prologue. A large control-flow graph, spills, switch
dispatch and transfers back to the JIT are candidates for profiling. The
experiment does not isolate a single cause. With tier 2 disabled the
100-entry -O3 variant also loses on 1.Na3, 324.256 versus 315.568.

## Scope and safeguards

1. The emulator loads the local V11 ROM set and observes the 16 KiB
   executable region in guest RAM. The Linux benchmark saves the
   translator's uncompressed RV32 words, compact table and layout.
2. A QEMU plugin counts destinations. The Python generator follows the
   selected entries and direct edges, lifting the existing emitter's
   integer operations, memory guards, cycle accounting and exits to C.
   Clang compiles that function on the host before the measured run.
3. The benchmark links the object statically. It checks the entire
   uncompressed image byte for byte before using the function. An
   unknown dispatch saves the guest frame and continues in the JIT.
   The normal JIT still builds the region. The object also contains a
   545,116-byte reference copy for matching in the release experiment.
   These costs preclude using this prototype to estimate startup savings.
4. The separate replay build has instruction counters and needs its own
   object. For each of the 8-entry and 100-entry -O3 variants, the
   interpreter checked 337,010,417 guest instructions on 1.Na3 and
   6,900,401 on 1.g4 across all tiers. All four runs matched their AOT
   images and passed replay. On the local V10 set, the
   pre-relaxation image and compact image also matched the V11 captures
   byte for byte, and the same executable returned 1...e6 after 1.Na3.

No LLVM runtime, native file loader or ROM data goes into the firmware.
Only use trusted local builds. The generated C, image files, object and
bench executable contain ROM-derived material. Keep them private.

## Reproduce

Use the [RV32 bench prerequisites](../../../tools/vintage/rv32/README.md) plus a C23 Clang with
`#embed` and LLVM tools. Tested with Clang 23.1.5 and QEMU 11.1.3.
The benchmark uses the Linux RV32GC double-float ABI with Zba, Zbb and Zbs.
The generated operations are integer-only. A board build would need
the ESP32-P4 target ABI and a separate hardware campaign.

```sh
AOT_ENTRIES=8 AOT_OPT=O3 bash tools/vintage/rv32/aot.sh "$FEMTOCHESS_ROMS"
AOT_CHECK=1 bash tools/vintage/rv32/aot.sh "$FEMTOCHESS_ROMS"
```

The script prints the private temporary directory and the phase counts.
The default is 100 entries with -O3. Set `AOT_OPT=Os` or `AOT_OPT=Oz`
to try the size profiles. Inspect the object with
`llvm-objdump -d "$work/release/region.o"` using the printed directory.
