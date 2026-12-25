# CoreP4X search profiles and RV32 library checks

On 2026-12-19 we measured nine machines on the same dual-core ESP32-P4
at 400 MHz. All 18 fresh replies matched the independent references.
The 36 replays matched their original moves and guest times. Boot, input
and search guest times also agreed with the previous selective run.

**Search-only profiling did not bring another machine to real time.**
Each mode met the target on 15 of the 18 opening searches. These
ratios divide guest search time by wall time. Each opening has a fresh search,
a warm replay and a replay on the first tier alone.

| Set | 1.Na3 cold | warm | first | 1.g4 cold | warm | first |
|---|---:|---:|---:|---:|---:|---:|
| OSA Brute Force | 1.154× | 1.161× | 1.172× | 1.513× | 1.528× | 1.542× |
| Elite Avant Garde V5 | 0.460× | 0.461× | 0.456× | 1.083× | 1.111× | 1.143× |
| Kasparov SPARC | 0.647× | 0.650× | 0.657× | 1.093× | 1.103× | 1.115× |
| Elite Avant Garde V11 | 0.683× | 0.687× | 0.688× | 6.608× | 7.563× | 7.601× |
| feagv10 | 1.582× | 1.602× | 1.602× | 6.537× | 7.626× | 7.729× |
| fdes2265 | 4.498× | 4.575× | 4.779× | 1.633× | 1.655× | 1.696× |
| premiere | 2.317× | 2.338× | 2.356× | 2.939× | 3.024× | 3.048× |
| sdiamond | 1.435× | 1.455× | 1.460× | 1.435× | 1.455× | 1.459× |
| avrmax | 4.895× | 5.221× | 5.688× | 5.495× | 5.979× | 6.477× |

[The 54 searches](../../../../docs/measurements/vintage-rv32/corep4x/search.csv) total 82.065 s cold, 81.321 s warm and
80.862 s on the first tier alone. All 21 optimizations placed their
bodies in SRAM. Summed promotion time was 539.756 ms. The warm replay
took 0.57% longer overall than the first tier alone, with higher times
in 17 cells. Differences this small warrant repeat runs. On SPARC after
1.Na3, promotion took 21.704 ms of a 15.452 s search. Removing the
entire promotion cost cannot close the 5.452 s gap. The warm replay
had 2.4% more core 1 instruction cache misses than the first-only replay.
V5 had 5.7% fewer on this opening and saved 183 ms. That gain reversed
after 1.g4.

[Fresh timing data](../../../../docs/measurements/vintage-rv32/corep4x/search-timing.csv) include reset and input.
Across the 14 games comparable with [the earlier V5 SRAM build](../../../../docs/measurements/vintage-rv32/corep4x/sram.md),
total time through the first reply went from 145.567 s to 151.475 s.
The previous [selective build](tier2.md) took 151.798 s. The faster game
image remains the reference. The [follow-up](../../../../docs/measurements/vintage-rv32/corep4x/chains.md) measures guest instructions
between exits and identifies frequent returns to the interpreter.

The diagnostic image occupied 10,932,352 bytes, SHA-256
`eaed103a8492e78ff43fad54cb31c1498c3b6ec6fe47ec9860cf835f8f2ffeeb`.
The corresponding game candidate occupied 10,879,312 bytes, SHA-256
`d6c1b56cb2ab9e7ea66eb11b7f4b24984b7dd37a61bbdcdf0eb1468526482f96`.

We restored the 10,837,952-byte game image from before the experiment
and verified the flash hash. Startup was confirmed at 77.355 s with
the 128 GB SD card, DGT board, Gaia, 415 vintage programs, 290 endgame
files and 41 opening books. The existing boot diagnostics about I2C
initialization and MAC types appeared again.

## Protocol

[The old sampler](tier2.md) could finish before the first move. The
new [search scope](../../../../crates/retro/src/rv32/tier.rs) starts
after move entry and ends when the machine answers or stops.
A global count skips thread-local lookups while every engine is idle.
Only a thread inside the scope may contribute samples. The second V5
processor inherits the scope when its worker starts. Previously published
code stays active during input and idle. An image that never gets enough
search samples retains its uncompressed compilation seed until dropped.

The physical [board bench](../../../../boards/corep4x/src/board_bench.rs)
runs three searches from the same pre-reply position.

1. `cold` runs the normal search, including profiling, optimization,
   placement and publication. The initial JIT has already run at boot.
2. `warm` uses published translations and freezes any unfinished profiles.
3. `first` forces the original mapping for both processors in this same
   diagnostic binary. It skips promotion and the second mapping lookup.

The order of the last two is reversed for 1.g4. All three include any
ordinary first-tier translations the machine has to regenerate. The two
replays exclude boot and move entry. The first-only control still uses
the JIT. The earlier V5 baseline had a separate static SRAM placement
and different firmware layout. Compare `warm` with `first` to evaluate
the current dispatch policy.

Normal takeback deliberately keeps recent transposition entries. Our
first attempt at replay changed replies on SPARC, V10 and V11 and
altered some other guest times. We discarded it. In this experiment,
the bench retains the full SPARC memory before the reply and gives
each 68k search an independent copy of the pre-reply hash table. This
happens outside the search timer. Normal play keeps the existing
memory-sharing policy.

The [decoder](../board.py) checks matching replies and guest durations
across all three modes. It rejects missing replays, failed promotions
and recompilation during a replay. `compile_us_sum` counts elapsed
microseconds per promotion, including publication and diagnostic output.
Concurrent compilations can overlap. It excludes sampling. Cache counters
include other tasks on each core and the cycle counter wraps in 10.74 s.
Use wall time for speed. Each cell has one observation. The harness
does not measure the contribution of any one jump or cache miss.

### Reproduce the board and differential checks

Follow the [hardware procedure](README.md#reproduction) with these
variables set before the diagnostic build. Use a fresh output directory.

```sh
export FEMTOCHESS_BENCH_REPLAY=1
export FEMTOCHESS_BENCH_SETS="feagv5 osa_bforce osa_sparc feagv11 feagv10 fdes2265 premiere sdiamond avrmax"
# After capturing USB output from the physical board
python3 tools/vintage/rv32/board.py --replay --sets "$FEMTOCHESS_BENCH_SETS" --out "$results" "$results/test.log"

BENCH_FEATURES=sparc-check,h8-check,avr-check bash tools/vintage/rv32/build.sh "$out"
for m in b1a3 g2g4; do
    for set in $FEMTOCHESS_BENCH_SETS; do
        FIRST_MOVE="$m" qemu-riscv32 "$out/bench" "$set" < "$ROM/$set.zip" > "$out/$set-$m.log" 2>&1
    done
done
```

The Linux RV32 harness repeats each answer with the translations active.
Both replies and both guest durations agreed for all 18 positions.
The interpreter cross-check covered 2,367,985,262 guest instructions
and observed 7,739,966 direct entries into optimized code. The V5 used
serial scheduling under QEMU and both cores on the board. The additional
parallel V5 check covered 4,655,956 instructions on the reporting thread.
Both fallback tests covered 6,688,911 each. The 894 active host tests
passed and 25 were marked ignored.
The original [opcode sweeps and fallback controls](tier2.md#reproducing-the-differential-checks)
remain available. Unset `FEMTOCHESS_BENCH_REPLAY` before making a normal
diagnostic build.

## RV32 code generation libraries

A usable back end must **emit** RV32 on a 32-bit host. An RV32 guest
decoder alone cannot do this job. We tried two independent generators
outside the firmware dependency graph.

* [SLJIT](https://github.com/zherczeg/sljit/tree/901c3dc5d3d8c3636d445b8e787d4a2115f981a0)
  accepts low-level operations in C. The [caller-provided buffer API](https://github.com/zherczeg/sljit/blob/901c3dc5d3d8c3636d445b8e787d4a2115f981a0/sljit_src/sljitLir.h)
  lets the application retain control of the storage. The existing
  two-core publication and instruction-cache synchronization would
  still be needed. We cross-compiled the library with the Espressif
  compiler. With the optional stack and executable allocator disabled,
  the unlinked object had 26,466 bytes in the text column and 4 B BSS.
  Link-time removal of unused functions can change the final size.
* [asmkit](https://github.com/playX18/asmkit/tree/361000f463bf0e1f68b61f2447bdad5a42f84cae)
  has a Rust `no_std` assembler. Its RISC-V encoder worked on an RV32
  host with just the `riscv` feature, using a code buffer. We selected
  compressed operations explicitly. The optional executable allocator
  was disabled. We also built the library for the ESP-IDF target with
  only core and alloc. This is a useful independent encoder for testing.
* [Biscuit](https://github.com/lioncash/biscuit) also exposes a RISC-V
  assembler over a caller's buffer. We reviewed its C++ API only.

The probes compute `(a + (b << 2)) ^ mask` in wrapping 32-bit arithmetic.
SLJIT's normal function entry and return produced 18 bytes. With the
same leaf convention as asmkit, SLJIT used an explicit compressed return.
Both then produced `33 c5 a5 20 31 8d 82 80` for `sh2add`, `c.xor`,
`c.jr ra`. The [firmware packer test](../../../../crates/retro/src/rv32/compact.rs)
checks the same bytes. QEMU executed the generated block on 65,536
input triples. This checks one instruction sequence. It provides no
estimate of full game speed.

The pinned SLJIT revision reports 16 bytes for that 8-byte block and
36 bytes for the 18-byte function. In the [RISC-V generator](https://github.com/zherczeg/sljit/blob/901c3dc5d3d8c3636d445b8e787d4a2115f981a0/sljit_src/sljitNativeRISCV_common.c#L1069)
the pointer difference counts 16-bit units and the multiplier is the
size of a 32-bit instruction. The probe uses an end label to establish
the actual byte count.

Keep the firmware emitter for now. Neither library implements the guest
decoders, clock accounting, interrupt boundaries, guard exits or profile
selection. They would fit below those pieces. The most useful idea from
[QEMU's direct block chaining](https://www.qemu.org/docs/master/devel/tcg.html)
is to avoid a return through the generic dispatcher for a known successor.
Our hot-to-cold jumps already use this for static targets. Any extension
must keep the deadline checks and invalidate writable text correctly.

### Reproduce the library checks

Use disposable directories outside the firmware workspace. From the
repository root, set `work` to an empty absolute path. Use the same
Zig, QEMU and Rust nightly as the [RV32 bench](../README.md).

```sh
set -eu
src="$PWD/tools/vintage/rv32"
mkdir -p "$work/asm-probe/src"
cd "$work"
git clone https://github.com/zherczeg/sljit.git
git -C sljit checkout --detach 901c3dc5d3d8c3636d445b8e787d4a2115f981a0
git clone https://github.com/playX18/asmkit.git
git -C asmkit checkout --detach 361000f463bf0e1f68b61f2447bdad5a42f84cae
set -- -DSLJIT_EXECUTABLE_ALLOCATOR=0 '-DSLJIT_MALLOC_EXEC(size,data)=NULL' \
    '-DSLJIT_FREE_EXEC(ptr,data)=((void)0)' -DSLJIT_UTIL_STACK=0 \
    -DSLJIT_DEBUG=0 -DSLJIT_VERBOSE=0
zig cc -target riscv32-linux-musl -mcpu=baseline+zba+zbb+zbs -Os -static \
    "$@" -ffunction-sections -Wl,--gc-sections -Isljit/sljit_src \
    "$src/sljit-probe.c" sljit/sljit_src/sljitLir.c -o sljit-probe
qemu-riscv32 ./sljit-probe standard
qemu-riscv32 ./sljit-probe
# With the CoreP4X toolchain on PATH
riscv32-esp-elf-gcc -c -Os -march=rv32imafc_zicsr_zifencei_zba_zbb_zbs \
    -mabi=ilp32f -ffunction-sections -fdata-sections "$@" \
    -o sljit-esp.o sljit/sljit_src/sljitLir.c
riscv32-esp-elf-size sljit-esp.o
riscv32-esp-elf-objdump -D -b binary -m riscv:rv32 -M max block.bin

cd asm-probe
cp "$src/asmkit-probe.rs" src/main.rs
cat > Cargo.toml <<'EOF'
[workspace]
[package]
name = "asm-probe"
version = "0.0.0"
edition = "2024"
[dependencies]
asmkit = { package = "asmkit-rs", path = "../asmkit", default-features = false, features = ["riscv"] }
[profile.release]
opt-level = "s"
lto = true
panic = "abort"
codegen-units = 1
EOF
printf '%s\n' '#!/bin/sh' 'exec zig cc -target riscv32-linux-musl "$@"' > linker
chmod +x linker
export RUSTFLAGS="-C target-feature=+zba,+zbb,+zbs,+crt-static -C linker=$PWD/linker -C link-self-contained=no"
cargo +nightly-2026-10-19 build --release -Zbuild-std=std,panic_abort --target riscv32gc-unknown-linux-musl
qemu-riscv32 target/riscv32gc-unknown-linux-musl/release/asm-probe
cmp ../block.bin leaf.bin
RUSTFLAGS="-C target-feature=+zba,+zbb,+zbs" cargo +nightly-2026-10-19 build \
    --release -p asmkit-rs -Zbuild-std=core,alloc,panic_abort --target riscv32imafc-esp-espidf
```
