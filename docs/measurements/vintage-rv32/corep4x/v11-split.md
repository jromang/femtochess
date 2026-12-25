# Keeping infrequent 68040 paths out of the instruction cache

The [subsequent V11 and R40 runs](../../../../tools/vintage/rv32/corep4x/v11-r40.md) cover the promotion of
Cluster to the default Fidelity 68040 layout.

On 2026-12-21, both Islands and Cluster beat the [Multi](v11-returns.md)
control on all nine long V11 searches on CoreP4X. Cluster reduced
median search time by 72.7 ms on 1.Na3, 87.3 ms on 1.c3 and 28.4 ms
on 1.h3. On 1.g4 the median fell by 1.6 ms, within the variation
between boots. These are fresh first replies in Fast mode. Application
defaults are unchanged.

Use Cluster as the next experimental reference. It had the lowest
median on 1.c3 and 1.h3. Islands was 4.1 ms faster on 1.Na3. No gap
between their medians exceeded 6.5 ms, and the fixed mode order and
three boots limit the precision of small differences. Moving the
interpreter recovery code by itself accounts for most of the gain.
Cluster still needs to cut search time by about 11% to 13% on the
long openings to reach 1.20×.

## Physical results

Each boot ran all four modes in the order shown at 400 MHz with
256 KiB L2 and the engine stack in PSRAM. All [48 games and 144
phases](p4-229-split.csv) matched the reference replies and guest
durations within one microsecond. The table shows medians. L1 reads
count instruction requests from core 1 to L2. L2 reads count instruction
requests to external memory. Both percentages compare with Multi.
The complete call includes startup, input and diagnostics.

| Move | Mode | Search (s) | Speed | Time change | L1 reads | Read change | L2 reads | Whole call (s) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| 1.Na3 | multi | 6.7911 | 1.060× | — | 51,371,101 | — | 94,114 | 8.6061 |
| 1.Na3 | split | 6.7567 | 1.066× | -0.51% | 50,058,245 | -2.56% | 93,743 | 8.5705 |
| 1.Na3 | islands | 6.7143 | 1.072× | -1.13% | 48,425,823 | -5.73% | 94,282 | 8.5268 |
| 1.Na3 | cluster | 6.7184 | 1.072× | -1.07% | 48,577,078 | -5.44% | 93,815 | 8.5339 |
| 1.c3 | multi | 6.8352 | 1.053× | — | 53,038,925 | — | 91,485 | 8.6587 |
| 1.c3 | split | 6.7923 | 1.060× | -0.63% | 51,826,217 | -2.29% | 88,374 | 8.6095 |
| 1.c3 | islands | 6.7544 | 1.066× | -1.18% | 50,090,520 | -5.56% | 89,210 | 8.5692 |
| 1.c3 | cluster | 6.7479 | 1.067× | -1.28% | 50,009,470 | -5.71% | 89,727 | 8.5642 |
| 1.h3 | multi | 2.1339 | 1.031× | — | 15,250,291 | — | 35,847 | 4.0114 |
| 1.h3 | split | 2.1255 | 1.035× | -0.39% | 14,937,643 | -2.05% | 35,933 | 4.0000 |
| 1.h3 | islands | 2.1068 | 1.044× | -1.27% | 14,413,708 | -5.49% | 35,674 | 3.9815 |
| 1.h3 | cluster | 2.1055 | 1.045× | -1.33% | 14,382,982 | -5.69% | 35,654 | 3.9783 |
| 1.g4 | multi | 0.2295 | 9.584× | — | 738,283 | — | 3,171 | 1.7420 |
| 1.g4 | split | 0.2280 | 9.651× | -0.69% | 741,352 | +0.42% | 2,968 | 1.7350 |
| 1.g4 | islands | 0.2277 | 9.663× | -0.81% | 746,480 | +1.11% | 2,978 | 1.7377 |
| 1.g4 | cluster | 0.2279 | 9.653× | -0.71% | 741,608 | +0.45% | 2,975 | 1.7392 |

The linked regions occupied 466,792, 467,860, 470,104 and 471,188 bytes
respectively. Cluster produced the largest image. Its frequently used
blocks generated 5.44% to 5.71% fewer instruction requests to L2 on
the three long searches. Traffic from L2 to external memory changed
much less. The board reported 94 KiB of free internal RAM at benchmark
startup on each boot.

## Code placement

All modes start from [Multi](v11-returns.md). They use the same
destination hints, 75% threshold for sharing clock checks, register
assignment and indexed byte checks. Only diagnostic builds expose
the new modes.

* **Split** moves the generic path for a mispredicted RTS or JMP to a
  separate copy of the instruction. A miss at the last comparison
  refunds that instruction and enters the ordinary translation with
  prediction disabled. An RTS still checks the stack and reads the
  full return address before testing a candidate. The miss path reads
  it again from private RAM. Only a successful return pops the stack.
* **Islands** replaces the local code for restoring guest state before
  returning to the interpreter with a jump to the end of the linear
  scan. Conditional branches still target nearby stubs. A possible
  retry from ROM stays local. Only the failure path after that retry
  needs the distant recovery code. Each stub retains its original
  register, flag, clock, step and guest PC information.
* **Cluster** applies both changes.

The checked opcode tests include a predicted JMP, a miss and an
invalid target. In a separate block a MOVEQ changes a data register
and the flags before an RTS. A failed return must preserve the MOVEQ,
refund the RTS and leave the stack pointer unchanged.

All three new modes passed the checked opcode suite under QEMU. The
five modes including Baseline produced identical moves and guest phase
durations within each table policy. Cancellation occurred at poll
4,333. With the shared table, the original 1...e6 became 1...e5 on
replay and after cancellation. With isolation the reply remained
1...e6. These tests cover cancellation, replay and alternative second
moves under QEMU. Physical measurements cover fresh first moves only.

For both Islands and Cluster, the checked build matched the interpreter
on 314,621 region calls and 798,756,353 guest instructions per mode
across the four board openings. A host test also checks that each
placement strategy reduces the size of the ordered prefix for a
synthetic program with predicted returns.

## RV32 tests

All 160 QEMU games reproduced the replies and all three guest durations
from [the reference](../../../../tools/vintage/rv32/fidelity-exits.csv) exactly. Search instruction
totals include all 20 legal first moves per machine.

| Mode | V11 1.Na3 | V11 total | V10 total |
|---|---:|---:|---:|
| multi | 1,868,185,127 | 9,509,743,962 | 3,971,737,894 |
| split | 1,869,603,172 | 9,516,438,618 | 3,973,914,654 |
| islands | 1,868,193,507 | 9,509,831,659 | 3,971,902,871 |
| cluster | 1,869,612,216 | 9,516,556,580 | 3,974,089,195 |

The [cache model](../../../../tools/vintage/rv32/icache.c) counts executed bytes and simulated
misses for a 16 KiB, four-way cache with 64-byte lines and LRU
replacement. The model and the physical counters measure different
events. In particular, Split has more simulated misses on all three
long searches even though its measured instruction requests to L2
decrease.

| Move | Mode | RV32 instructions | Executed bytes | Simulated misses | Change vs Multi |
|---|---|---:|---:|---:|---:|
| 1.Na3 | multi | 1,868,185,127 | 6,404,147,178 | 38,212,243 | — |
| 1.Na3 | split | 1,869,603,172 | 6,408,663,186 | 38,634,190 | +1.10% |
| 1.Na3 | islands | 1,868,193,507 | 6,396,991,944 | 36,657,222 | -4.07% |
| 1.Na3 | cluster | 1,869,612,216 | 6,400,786,418 | 37,401,785 | -2.12% |
| 1.c3 | multi | 1,870,282,276 | 6,411,495,226 | 40,050,993 | — |
| 1.c3 | split | 1,871,716,186 | 6,416,184,002 | 40,559,036 | +1.27% |
| 1.c3 | islands | 1,870,304,291 | 6,404,749,236 | 38,086,660 | -4.90% |
| 1.c3 | cluster | 1,871,739,983 | 6,408,654,952 | 39,029,905 | -2.55% |
| 1.h3 | multi | 588,983,355 | 2,018,822,112 | 11,361,419 | — |
| 1.h3 | split | 589,529,346 | 2,020,507,430 | 11,541,974 | +1.59% |
| 1.h3 | islands | 588,987,590 | 2,016,461,542 | 10,856,505 | -4.44% |
| 1.h3 | cluster | 589,533,895 | 2,017,903,296 | 11,064,239 | -2.62% |

## Reproduction

Use the [RV32 procedure](../../../../tools/vintage/rv32/corep4x/v11-icache.md#rv32-checks-and-cache-model)
with V11_TRACES set to `multi`, `split`, `islands` and `cluster`.
Repeat the cache simulation for FIRST_MOVE values `b1a3`, `c2c3`
and `h2h3`. Use the [state replay procedure](v11-bytes.md) with
these four modes plus `baseline` for both search table policies.

Follow the [board build procedure](../../../../tools/vintage/rv32/corep4x/v11-icache.md#reproduction-on-the-board)
with `FEMTOCHESS_BENCH_TRACES=7`, 256 KiB L2, the V11 set and the
same four openings. Collect one complete log per boot.

```sh
python -B tools/vintage/rv32/cache_trials.py --split \
  --out target/split.csv target/corep4x-bench/split-{1,2,3}.log
```

The measured diagnostic was 10,912,448 bytes with SHA-256
`bf377ab4e73154263e6fdddac7bd990bf2ffad83e1bc7c80c21cb5bd9ba1504b`.
After measurement, the extra early flush of pending branches was
restricted to images with deferred recovery code. For Multi and Split
the existing fallback pass already performs that flush immediately
after the empty loop. Islands and Cluster keep the early flush.
