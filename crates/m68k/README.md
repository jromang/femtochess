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
- 2026-12-15: `tests/m68000_against_upstream_faults.rs`: the 68000 engine against rc-m68k 0.4.2
  where `tests/against_upstream.rs` does not go: traces, bus errors and double faults, a level 7
  request held, a PC at an odd address; the exceptions taken and why the CPU halted.

## Tests

    cargo test --release -p femtochess-m68k

The SingleStepTests suite of the 68000 engine runs when its files are fetched (see
`tests/m68000_singlestep.rs`); without them its tests pass with a note.
