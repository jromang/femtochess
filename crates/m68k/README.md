# femtochess-m68k

The Motorola 68k family's integer units (68000, 68008, 68010, 68020, 68030, 68040) that the
vintage chess computers of FemtoChess run on: **rc-m68k 0.4.2**, from
[retroclawd-core](https://github.com/elpapimango/retroclawd-core) (crate `rc-m68k`, commit
086d36c9), by Mattias Holmertz, under the **GNU General Public License, version 3 or later**. It was
brought into this repository on 2026-12-15 to be made faster on the ESP32-P4 (issue #130).

Two engines behind one `Bus`: `m68000::Cpu`, exact to the bus cycle (the 68000 machines), and
`Cpu`, every model, exact to the instruction (the 68020, 68030 and 68040 machines); `Processor`
holds either. The library is still called `m68k`.

## Changes from rc-m68k 0.4.2

[UPSTREAM.md](UPSTREAM.md) records the base commit and each divergence since.

## Tests

    cargo test --release -p femtochess-m68k

The SingleStepTests suite of the 68000 engine is ignored unless asked for: it needs its files
(`cargo xtask data`, then `cargo xtask test --data`; see `tests/m68000_singlestep.rs`).
