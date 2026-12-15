# femtochess-m68k

The Motorola 68k family's integer units (68000, 68008, 68010, 68020, 68030, 68040) that the
vintage chess computers of FemtoChess run on: **rc-m68k 0.4.2**, from
[retroclawd-core](https://github.com/elpapimango/retroclawd-core) (crate `rc-m68k`, commit
086d36c9), by its authors, under the **GNU General Public License, version 3 or later**. It was
brought into this repository on 2026-12-15 to be made faster on the ESP32-P4 (issue #130).

Two engines behind one `Bus`: `m68000::Cpu`, exact to the bus cycle (the 68000 machines), and
`Cpu`, every model, exact to the instruction (the 68020, 68030 and 68040 machines); `Processor`
holds either. The library is still called `m68k`.

## Changes from rc-m68k 0.4.2

- 2026-12-15: serde removed (the cores' state is copied, never saved); the tests of its
  serialized layout removed, the instruction cache's copied instead.
- 2026-12-15: `no_std` (with `alloc`); the 68000 engine's decode table built when the crate is
  compiled (read-only data, not 192 KB on the heap built at the first instruction).
- 2026-12-15: `tests/against_upstream.rs`: every change must keep the cores doing what rc-m68k
  0.4.2 does, step by step (registers, clocks, every bus transaction, memory).
- 2026-12-15: the family engine's fast path (`src/fast.rs`), for the 68020, 68030 and 68040 with
  timing off, as the machines run them: each opcode word decoded once for all, when the crate is
  compiled (a table of 64 KB in read-only data, a handler for each word), and dispatched by one
  `match`; handlers of their own for the common instructions, the others to the general code.
  The registers the 68030 and 68040 restore after a refused access are no longer copied before
  every instruction (a `memcpy` for each one, even on the 68020): the fast path keeps the status
  register and logs the address registers it changes; the general code gets the full copy.
  MOVEM and the shifts and rotates have handlers of their own too. Every bus cycle (instruction
  words included), register, flag, clock and exception as before; `tests/against_upstream_faults.rs`
  compares the refused accesses with rc-m68k 0.4.2 too. `Cpu::step` is inlined into the caller's
  loop; `Processor::step` calls it out of line (`Cpu::step_out_of_line`), so that it stays small
  enough to be inlined itself for the 68000 engine. On the ESP32-P4's instruction set (RV32IMAFC,
  counted under qemu, a move generator): 509 RISC-V instructions per 68020 instruction before, 163
  through `Processor::step`, 118 with `Cpu::step` in the caller's loop (as `run_slice` has it).

## Tests

    cargo test --release -p femtochess-m68k

The SingleStepTests suite of the 68000 engine runs when its files are fetched (see
`tests/m68000_singlestep.rs`); without them its tests pass with a note.
