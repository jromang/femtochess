# Short SPARC deadlines, 68k display scans and V5 handoffs

**Kasparov SPARC reached real time after 1.Na3 in three consecutive
runs of the final diagnostic image.** For 10.000015 guest seconds,
the board took 9.997156, 9.997216 and 9.996822 seconds. The smallest
margin was 2.799 ms (0.028%). On 1.g4 it reached 1.660×. Treat the
first result as borderline. Small changes to firmware layout or other
activity could erase the margin. V5 and V11 remain below real time
on 1.Na3.

These runs used the 400 MHz CoreP4X on 2026-12-20. The baseline is
`de0c719`, with [SPARC measured separately](sparc-chains.csv) after
the [nine-machine campaign](chains.csv). The [board timings](../../../../tools/vintage/rv32/corep4x/deadlines.csv)
use guest seconds divided by wall seconds. Each opening starts a fresh
game. The [exit counters](deadline-exits.csv) come from checked RV32
Linux executions with JIT_EXITS enabled, following the [same procedure](chains.md#reproducing-the-counters).

## Changes

* SPARC subtracts the full cost of a fused group once. A negative
  balance transfers to a separate entry that refunds the debit and runs
  the instructions individually. It observes the original time limit
  and can leave an indivisible branch and delay slot to the interpreter.
  The original dispatch table still enters the fast group.
* The 68k backends recognize a MOVE.B / LSR.B / ADDQ.W / DBRA loop on
  a dedicated display port. The CPU adapter submits only complete
  iterations whose last instruction starts before the deadline. The
  device receives each output byte at the original timestamp. A register
  alias, an unsupported port or an out-of-range scan triggers the normal
  fallback before the first write. The original 68000 retains its
  prefetch queue and its longer final DBRA timing.
* V5 can include a guarantee of another full 64-clock interval in the
  previous final message. Only the main CPU can make that guarantee,
  after accounting for the actual last instruction, cancellation, timer,
  IRQ and input boundaries. The worker keeps its results private until
  the next final message. A quiet worker continues to coalesce requests.
  The serial-versus-parallel host test avoided 113,563 of 116,764
  preliminary requests. It still checks both CPUs, latch state, RAM,
  hash contents, reset and timer clocks. The main CPU still synchronizes
  after each active slice.

## Board campaigns

Each row here identifies a diagnostic build in the CSV. The two
four-machine builds ran SPARC, V5, V10 and V11. Subsequent runs
isolate differences in code generation or storage. Different firmware
layouts and single runs per opening limit conclusions about small gains.

* `deadline2` introduced the short-budget entry, display loop and
  pipelined handoff. Two 64-byte communication lines occupied internal
  RAM. The ELF placed them at 0x4ff433c0.
* `deadline3` writes SPARC arithmetic and window loads directly to
  resident registers. A single aligned 64 KiB page covers the compiled
  text. Generic stores in that page use the checked bus, including the
  unused tail. Both four-machine builds produced the expected replies
  and guest timings.
* `deadline4` keeps the SPARC RAM page tag in x31 across direct
  branches. Indirect jumps temporarily need x31 for their target, so
  their memory delay slots use the original explicit comparison. The
  dispatcher reinstates the tag before entering the destination.
* `deadline5` moves separate copies of delay slots out of the hot
  instruction stream when the branch already handles them and no
  direct transfer targets them. It also uses ADDI for encodable
  subtractions. V5 returned to ordinary heap allocation because the
  two internal cache lines did not show a repeatable benefit.
* `deadline6` folds non-annulled one-cycle delay slots that leave the
  condition codes unchanged. It removes the redundant entry test on
  calls and indirect jumps that already test the slot deadline. Builds
  labelled `deadline6b` and `deadline6c` are repeat runs of exactly the
  same diagnostic binary after a USB reset.

### Search speed on the P4

Each cell gives the speed after 1.Na3 followed by the speed after 1.g4.
A dash indicates a machine absent from that build.

| Build | SPARC | V5 | V10 | V11 |
|---|---:|---:|---:|---:|
| baseline | 0.917× / 1.609× | 0.479× / 1.073× | 1.526× / 6.302× | 0.669× / 6.355× |
| deadline2 | 0.950× / 1.640× | 0.479× / 1.069× | 1.592× / 7.144× | 0.681× / 8.126× |
| deadline3 | 0.976× / 1.641× | 0.468× / 1.069× | 1.588× / 7.844× | 0.682× / 7.750× |
| deadline4 | 0.983× / 1.650× | — | — | — |
| deadline5 | 0.972× / 1.655× | 0.478× / 1.073× | — | — |
| deadline6 | 1.000× / 1.660× | — | — | — |
| deadline6b | 1.000× / 1.660× | — | — | — |
| deadline6c | 1.000× / 1.660× | — | — | — |

Both four-machine runs returned all eight expected replies. Search
time summed over those openings fell from 48.770 s to 47.841 s and
47.910 s respectively. The three other builds and two repeat runs
added twelve replies.
All 28 replies and all 84 phase durations in guest time agreed with
the reference. These are two opening probes per machine. They give
no lower bound for speed during an entire game.

V11 after 1.Na3 needed 104,122 interpreter steps on early returns,
down from 169,058. A small change in wall time despite that reduction
points to the cost of the 318 million guest instructions already
running as native code in its main region. For V5, interpreter steps
fell from 280,850 to 238,267. Both cores still exchange a final message
at each active handoff. The measured search time was essentially
unchanged in the build without reserved communication lines.

### Reproduction

Use the [board procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction) with
`FEMTOCHESS_BENCH_SETS="feagv5 osa_sparc feagv11 feagv10"` for the
four-machine run, `"feagv5 osa_sparc"` for the two-machine run and
`"osa_sparc"` for the SPARC measurements. Leave replay disabled. Pass
the same sets to the log decoder. The final code combines the SPARC
changes through deadline6, the V5 protocol without dedicated cache lines
and the display loop used in both four-machine runs. The CSV records
the individual diagnostic builds.

Run the V5 handoff test with the ROM directory available to see the
number of preliminary requests avoided.

```sh
FEMTOCHESS_ROMS="$ROM" cargo test --release -p femtochess-retro --features m68k-jit --lib v5_parallel_matches_serial -- --nocapture
```

### Validation

The display tests compare instruction clocks, write order, timestamps,
addresses, data, final registers and flags against both CPU interpreters
for 301 budgets and five input bytes. They also check rejection without
partial writes. The RV32 opcode sweeps covered 33,814 classic 68000 and
33,881 later 68k forms. The separate parallel V5 replay checked
4,617,649 instructions on the main CPU. Both openings on all four
machines checked 1,178,026,290 instructions under QEMU including startup
and move entry. The three-reply SPARC test separately checked 574,698,017.
The final SPARC sweep covered 6,324 cases including jumps with a load
in the delay slot. The 84 release host binaries passed 899 tests with
25 ignored. The game image passed the image and bootloader compatibility
checks at 10,891,904 bytes. Its SHA-256 was
`f740f8213077005f3a8f1393daa5c20f83fdcdfd80811b8bd0709a0d67014295`.

| Diagnostic image | Application bytes | SHA-256 |
|---|---:|---|
| deadline2 | 10,942,912 | `07c8334e511553e66f7a5ccacc64cbe22807b375a9bb22cbeb0146bf217af500` |
| deadline3 | 10,942,912 | `ff3bcdb99ef197784b8f936bfcb7e2e32a360c5a42271b5a0022d999c21688a2` |
| deadline4 | 10,942,896 | `37f8c92a83766d7be4cec95deb8731dd4a0ab1995752dc6df0fe840ae40c02bc` |
| deadline5 | 10,943,088 | `9d1a0e431e92d94eba96439e5c2b779d3685853840d3c83e775f4f9a7d8c46d9` |
| deadline6 | 10,944,224 | `b6ca3b07a425bd76d5ac896116a6ca164b9a3fb46ea628033acfe67785fa0207` |

We restored the original 10,837,952-byte game image and verified its
flash hash. The firmware confirmed startup at 77.353 s. The SD card,
DGT, Gaia, 415 vintage programs, 290 endgame files and 41 opening
books were detected. The 98 s capture contained three transient CST3XX
read errors on the restored image. Touch input was not physically tested.
