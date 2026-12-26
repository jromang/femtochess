# Upstream: rc-m68k

| | |
|---|---|
| Source | [retroclawd-core](https://github.com/elpapimango/retroclawd-core), `crates/m68k`, published as [`rc-m68k`](https://crates.io/crates/rc-m68k) |
| Base | version 0.4.2, commit [`086d36c90343dd9ddbd4153c0ef7bfd072617ebe`](https://github.com/elpapimango/retroclawd-core/tree/086d36c90343dd9ddbd4153c0ef7bfd072617ebe/crates/m68k) (10 December 2026) |
| Author | Mattias Holmertz (elpapimango), by the repository's commits and crates.io. The files carry no copyright notice, upstream or here |
| Licence | GPL-3.0-or-later (upstream's `Cargo.toml` and `LICENSE`) |
| Brought in | 15 December 2026, commit `8d32903`, to be made faster on the ESP32-P4 (#130) |

Later upstream versions have not been merged. rc-m68k 0.4.2 as published stays a development
dependency (`m68k_ref`): `tests/against_upstream.rs` and the two `*_against_upstream_faults.rs`
compare this crate with it, step by step.

## Divergences

Each commit that touches `crates/m68k` adds its line here. `git log --oneline -- crates/m68k` lists
them.

- 2026-12-15, `8d32903`: serde removed (the cores' state is copied, never saved); the tests of its
  serialized layout removed, the instruction cache's copied instead; `OpPattern`'s `Debug` written
  by hand. The sources are otherwise upstream's at the base commit.
- 2026-12-15, `845f17b`: `no_std` (with `alloc`); the 68000 engine's decode table built when the
  crate is compiled (read-only data, not 192 KB on the heap built at the first instruction).
- 2026-12-15, `8d32903`: `tests/against_upstream.rs`: every change must keep the cores doing what
  rc-m68k 0.4.2 does, step by step (registers, clocks, every bus transaction, memory).
- 2026-12-15, `f5d979d`: the 68000 engine dispatches once per instruction (`m68000/dispatch.rs`):
  the decode table gives each opcode word a row (its form) and a class (where its operand is: a
  data or address register, an immediate, `(An)`, `(An)+`, `(d16,An)`, `(d8,An,Xn)` or another
  memory mode; MOVE's destination; a branch's condition and displacement), and each row and class
  has a handler of its own in a table of functions, built from the same instruction code with all
  that known when it is compiled. The rarer forms (from histograms of the 68000 chess programs)
  get four classes only, to keep the code smaller. An exception travels as a marker of no size
  (what it is stays in the CPU); each handler knows its clocks and the internal clocks it owes
  `Bus::sync`, so they cost nothing until the bus is called; the flags are computed without
  branches, the conditions from a table, the shifts and rotates in closed form (ROXL and ROXR keep
  their loop), DIVS on 32 bits. Measured under `qemu-riscv32` on the ESP32-P4's instruction set (a
  move generator with a periodic interrupt): 225.8 → 95.9 RISC-V instructions per emulated
  instruction. The price is code: about 170 KB per bus type the engine runs on (about 36 KB
  before), with the decode table now 128 KB (192 KB before).
- 2026-12-15, `c2678a7`: `tests/m68000_against_upstream_faults.rs`: the 68000 engine against
  rc-m68k 0.4.2 where `tests/against_upstream.rs` does not go: traces, bus errors and double
  faults, a level 7 request held, a PC at an odd address; the exceptions taken and why the CPU
  halted.
- 2026-12-15, `cf27e0c`, `b6ababd`, `f763e25`, `8afc9bd`: the family engine's fast path
  (`src/fast.rs`), for the 68020, 68030 and 68040 with timing off, as the machines run them: each
  opcode word decoded once for all, when the crate is compiled (a table of 64 KB in read-only
  data, a handler for each word), and dispatched by one `match`; handlers of their own for the
  common instructions, the others to the general code. The registers the 68030 and 68040 restore
  after a refused access are no longer copied before every instruction (a `memcpy` for each one,
  even on the 68020): the fast path keeps the status register and logs the address registers it
  changes; the general code gets the full copy. MOVEM and the shifts and rotates have handlers of
  their own too. Every bus cycle (instruction words included), register, flag, clock and exception
  as before; `tests/against_upstream_faults.rs` compares the refused accesses with rc-m68k 0.4.2
  too. `Cpu::step` is inlined into the caller's loop; `Processor::step` calls it out of line
  (`Cpu::step_out_of_line`), so that it stays small enough to be inlined itself for the 68000
  engine. On the ESP32-P4's instruction set (RV32IMAFC, counted under qemu, a move generator): 509
  RISC-V instructions per 68020 instruction before, 163 through `Processor::step`, 118 with
  `Cpu::step` in the caller's loop (as `run_slice` has it).
- 2026-12-18, `0ab0067`: two additions to `Bus`, each with a default that keeps upstream's
  behaviour: `CAN_FAULT` (a bus that never refuses an access can opt out of the 68030's and 68040's register
  log) and `fetch_word` (an aligned program word). `interrupt_due` returns at once at level 0.
- 2026-12-19, `d4b24eb`: the family engine's table gives the most frequent register and memory forms
  a handler with their addressing mode built in. `fast/ram.rs` is new: `run_ram` runs code from
  zero-wait RAM and `scatter_words` a loop of indirect stores. For the translator in
  `crates/retro-cpu`, `can_batch` is new and `set_ccr` is public.
- 2026-12-19, `ac04b75`: `Cpu`, its snapshot and the instruction cache can be compared (`PartialEq`,
  `Eq`).
- 2026-12-19, `caaa5c4`: `m68000::Cpu::clear_nmi_latch`, for the 68000's translator.
- 2026-12-25, `78872b7`: line endings, CRLF to LF. Compare with upstream using
  `diff --strip-trailing-cr`.
- 2026-12-25, `363eb12`: the workspace's lints: `From` in place of widening `as` casts, `#[expect]`
  with a reason in place of `#[allow]`, explicit imports, redundant conditions simplified. The tests
  that need vectors are ignored without them.
- 2026-12-26, #298: the disassemblers behind the `disassemble` feature, which the machines leave
  out. The documentation of `lib.rs`, `processor.rs` and `m68000/mod.rs` says what this crate is.
