# V11 instruction placement on CoreP4X

The [L2 measurements](../../../../docs/measurements/vintage-rv32/corep4x/v11-cache.md) left about 66 million instruction
requests from core 1 to L2 during the search after 1.Na3. This experiment
uses one diagnostic firmware to separate two ways of reducing that traffic.

## Physical results

On three boots of the same CoreP4X, Combined reduced the median
1.Na3 search by 68.7 ms. The time ranged from 7.658 to 7.671 s
versus 7.727 to 7.736 s for Baseline. Reaching 7.2 s still requires
another 462.6 ms or 6.04% of the current time. Combined was fastest
on each of the three long searches on every boot. The short control
1.g4 took 0.6 ms longer at the median, within the variation across boots.

All [48 games and 144 phases](../../../../docs/measurements/vintage-rv32/corep4x/p4-229-icache.csv) matched the RV32
replies and guest times within one microsecond. The board ran at 400 MHz
with a 256 KiB L2. Each row gives medians. L1 reads are instruction
requests to L2 from core 1. L2 reads are instruction requests to external
memory. Both percentages compare the given metric with Baseline.
The last column includes boot, input, search and diagnostic output.

| Move | Mode | Search (s) | Speed | Time change | L1 reads | Read change | L2 reads | Whole call (s) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| 1.Na3 | baseline | 7.7313 | 0.931× | — | 66,256,550 | — | 82,144 | 9.5250 |
| 1.Na3 | chains | 7.7342 | 0.931× | +0.04% | 62,974,668 | -4.95% | 80,838 | 9.5322 |
| 1.Na3 | dense | 7.7216 | 0.932× | -0.13% | 67,440,080 | +1.79% | 82,783 | 9.5397 |
| 1.Na3 | combined | 7.6626 | 0.940× | -0.89% | 61,542,526 | -7.11% | 79,544 | 9.4709 |
| 1.c3 | baseline | 7.8460 | 0.918× | — | 69,902,142 | — | 83,254 | 9.6601 |
| 1.c3 | chains | 7.8137 | 0.921× | -0.41% | 65,992,290 | -5.59% | 78,058 | 9.6180 |
| 1.c3 | dense | 7.7933 | 0.924× | -0.67% | 70,090,380 | +0.27% | 80,703 | 9.6213 |
| 1.c3 | combined | 7.7335 | 0.931× | -1.43% | 64,105,680 | -8.29% | 75,784 | 9.5462 |
| 1.h3 | baseline | 2.4189 | 0.910× | — | 19,632,230 | — | 32,297 | 4.2711 |
| 1.h3 | chains | 2.4098 | 0.913× | -0.38% | 18,675,626 | -4.87% | 31,000 | 4.2576 |
| 1.h3 | dense | 2.4116 | 0.912× | -0.30% | 19,982,027 | +1.78% | 32,199 | 4.2759 |
| 1.h3 | combined | 2.3867 | 0.922× | -1.33% | 18,226,467 | -7.16% | 29,476 | 4.2458 |
| 1.g4 | baseline | 0.2296 | 9.584× | — | 769,744 | — | 2,944 | 1.6862 |
| 1.g4 | chains | 0.2301 | 9.560× | +0.24% | 778,627 | +1.15% | 3,000 | 1.6829 |
| 1.g4 | dense | 0.2306 | 9.540× | +0.46% | 779,078 | +1.21% | 2,972 | 1.7023 |
| 1.g4 | combined | 0.2302 | 9.559× | +0.26% | 765,569 | -0.54% | 2,984 | 1.6997 |

The four linked images occupied 435,628, 438,448, 431,304 and 434,124
bytes respectively, consistent across boots. The smallest image (Dense)
actually increased instruction requests to L2 on the three long searches.
Chains alone reduced those requests but changed the time on 1.Na3 by
only 0.04%. Combining them cut requests by 7.11% there, much less than
the 23.13% reduction in simulated misses. These counters and the model
measure different events. Use the actual wall times for the speed target.

The fixed mode order and three boots limit the precision of small
comparisons. Keep this profile experimental. The application still
uses the ordinary translator. The next experiment should reduce
dynamic work in the hot blocks while retaining the deadline and
memory checks. Placement alone leaves almost all that work intact.

## Engine stack and Ethernet

The first boot on the source tree of 96e34b1 with the local changes stopped before any
game. The Ethernet driver reported 15,360 bytes of DMA buffers and a
drop from 82,871 to 60,775 available DMA heap bytes. The engine's
64 KiB internal stack allocation then failed. The earlier L2 comparison
predated Ethernet.

With 256 KiB L2 the engine now uses a 64 KiB PSRAM stack, on core 1
at the original priority. The V5 worker already uses PSRAM with this
setting. The 128 KiB L2 configuration retains internal stacks. The
decoder checks the engine stack marker and rejects failed task creation.
Use this experiment's own baseline to account for the stack change.
Each successful boot reported 94 KiB free internally with a largest
block of 46 KiB when the engine started. Application stress tests with
network clients, audio and connected boards remain outstanding.
The measured release diagnostic had SHA-256
`64adbb4cf513b1f01a8cf85a00ef8517909bea9218fd3458abc87c9ac2eb9e75`.

## Four variants

* Baseline uses the ordinary translator.
* Chains changes the emission order of 745 blocks in the first linear
  pass. It decodes the blocks from the loaded image, keeps each original
  debit and memory check, and records the actual next PC. For a final
  conditional branch whose target comes next in the new layout, it
  reverses the condition and directs the jump to the old fallthrough.
  It links other displaced fallthroughs explicitly. A linear scan fills
  the gaps, skipping each block already emitted. Dispatch still has an
  entry for every even PC.
* Dense puts the base, effective address, value and D3 in registers
  x14, x15, x13 and x9 so more operations can use 16-bit RV32C forms.
  The old occupants take their places. Only register fields change.
  The caller argument handling, saved registers, restores and tier
  handoff registers keep their original ABI.
* Combined applies both changes to the same image.

Only the benchmark features expose the variants. Selection requires a
16 KiB region at 0x1018000 with the 0x101cce0 A5 anchor and direct ROM.
The order contains relative addresses only. The profile supplies neither
guest operations nor destinations for indirect transfers.

## Training

The [generator](../block_order.py) uses the local 1.Na3 search profile
from the [trace study](v11-traces.md). Sort labels by native address and
stop at the first return to a lower guest offset, where standalone entries
start. Attribute QEMU translation blocks to the closest preceding label in
that range. The profile estimates density as dynamic instruction count
divided by the sum of observed translation block lengths. Overlap and
out-of-line recovery code can affect this estimate.

Keep labels with density at least 1,000. Visit directed edges in descending
order of transfer count, with at least 1,000 transfers. Join a tail to a
head if they belong to different chains. Sort the resulting 175 chains
by decreasing density. Training used only 1.Na3. The other openings test
how well the same ordering transfers.

To reproduce the order, supply the three private files described by
`block_order.py --help`. Each file contains whitespace-separated fields
without a header. Keep the raw data outside version control.

```sh
python -B tools/vintage/rv32/block_order.py "$profile.labels" "$profile.blocks" "$profile.edges" \
  > target/order.rs
rustfmt --edition 2024 target/order.rs
```

The result is `ORDER` and `SHARES` in `crates/retro-cpu/src/jit68k/profile/eag.rs`.

## Reproduction on the board

Use the [CoreP4X setup](README.md) with the 256 KiB L2 and 64-byte lines.
All four modes run in a fixed order on each boot with a fresh game per
opening. Compare the search phase separately from the whole engine call,
which includes startup, input, translation and diagnostic output.

```sh
export FEMTOCHESS_GAIA_FENS="$PWD/target/corep4x-bench/positions.txt"
export FEMTOCHESS_BENCH_SETS=feagv11
export FEMTOCHESS_BENCH_OPENINGS="b1a3 c2c3 h2h3 g2g4"
export FEMTOCHESS_BENCH_TRACES=3
unset FEMTOCHESS_BENCH_REPLAY
(cd boards/corep4x && ESP_IDF_SDKCONFIG_DEFAULTS='sdkconfig.defaults;sdkconfig.l2-256' \
  cargo build --release --locked --features board-bench)
# Install the app and record three complete USB logs.
python -B tools/vintage/rv32/cache_trials.py --locality \
  --out target/icache.csv target/corep4x-bench/icache-psram-{1,2,3}.log
```

## RV32 checks and cache model

The four modes ran all 20 legal first moves on V11 and V10 under
QEMU. All 160 replies and all three guest phase durations per game
matched [the RV32 references](../fidelity-exits.csv) exactly. The total
RV32 search instructions across the 20 V11 games changed from
10,168,824,398 to 10,200,112,940 with both changes (+0.31%).

The [QEMU plugin](../icache.c) counts executed bytes and models
a 16 KiB four-way LRU instruction cache with 64-byte lines. The
cache starts empty on the first search block. Count one access per
line spanned by each executed QEMU translation block, including code
outside the JIT. This model omits speculative fetch, the P4 replacement
policy and interference from other tasks. Mapping addresses can also
change conflict rates. Compare hardware wall time to decide which
configuration helps.

| Mode on V11 1.Na3 | RV32 instructions | Executed bytes | Simulated L1 misses |
|---|---:|---:|---:|
| Baseline | 2,009,695,653 | 6,923,040,702 | 48,413,244 |
| Chains | 2,016,648,159 | 6,906,093,358 | 38,493,966 |
| Dense | 2,009,610,295 | 6,770,323,886 | 51,810,226 |
| Combined | 2,016,562,759 | 6,753,376,416 | 37,216,803 |

Use a single emulated CPU and the first-move bench. The plugin
identifies the search with the same stdout markers as phases.c.

```sh
d=target/rv32-icache
BENCH_FEATURES=h8 bash tools/vintage/rv32/build.sh "$d"
cc -O3 -shared -fPIC $(pkg-config --cflags glib-2.0) tools/vintage/rv32/icache.c -o "$d/icache.so"
for mode in baseline chains dense combined; do
    V11_TRACES="$mode" FIRST_MOVE=b1a3 qemu-riscv32 -plugin "$d/icache.so" \
      "$d/bench" feagv11 < rom/feagv11.zip
done
```

To check the first moves against the CSV, use the same build and the
phase counter plugin installed by the build script.

```sh
PYTHONPATH=tools/vintage/rv32 python -B - "$d" <<'PY'
import csv
import os
from pathlib import Path
import sys
from openings import PHASES, measure_phases

with open("tools/vintage/rv32/fidelity-exits.csv") as source:
    games = [row for row in csv.DictReader(source) if row["set"] in ("feagv11", "feagv10")]
assert len(games) == 40
for game in games:
    for mode in ("baseline", "chains", "dense", "combined"):
        env = dict(os.environ, V11_TRACES=mode, FIRST_MOVE=game["played"])
        times, reply = measure_phases(Path(sys.argv[1]), Path("rom", game["set"] + ".zip"), PHASES, env)
        assert reply == game["reply"]
        assert [s for _, s in times] == [float(game[p + "_s"]) for p in ("boot", "input", "search")]
PY
```

All three experimental modes passed the checked RV32 suite covering
33,815 classic and 33,897 later native opcode forms and the synthetic
budget, branch and memory guard cases. These are counts for the whole
suite. The new layouts are only selected on matching 68040 mappings.
The combined build also replayed 798,756,353 guest instructions
across 314,621 linked region calls against the interpreter on all four
hardware openings. Replies and guest phase durations matched.

```sh
BENCH_FEATURES=h8-check bash tools/vintage/rv32/build.sh "$d"
for mode in chains dense combined; do
    V11_TRACES="$mode" JIT_OPCODES=1 qemu-riscv32 "$d/bench"
done
for move in b1a3 c2c3 h2h3 g2g4; do
    V11_TRACES=combined FIRST_MOVE="$move" qemu-riscv32 "$d/bench" feagv11 < rom/feagv11.zip
done
```
