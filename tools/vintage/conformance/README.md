# Vectors recorded from MAME

`crates/retro-cpu/src` is checked against oracles that were not written with it. The processors with
a public suite use it (`crates/xtask/test-data.toml`). For the others, `record.py` runs single
instructions on MAME's processors and writes the state before and after each to
`crates/retro-cpu/tests/vectors/`, which the tests read (`crates/retro-cpu/src/tests/`).

```sh
python3 tools/vintage/conformance/record.py --roms rom            # every processor
python3 tools/vintage/conformance/record.py --roms rom z8 mcs48   # some of them
```

`--mame` names MAME's program if it is not `mame`. The vectors in the tree were recorded with MAME
0.289, as its command line says for one of them:

```sh
mame compan2 -rompath rom -debug -debugger none -video none -sound none -nothrottle \
  -skip_gameinfo -noreadconfig -noplugins -autoboot_delay 0 \
  -autoboot_script tools/vintage/conformance/record.lua
```

- `case.py` says what a case and a processor are; `small.py`, `hitachi4.py`, `wide.py` and `risc.py`
  give each processor's machine, its registers and the instructions to run, at random from a fixed
  seed; `cores.py` lists them.
- `record.lua` runs in MAME. It takes the place of the processor's memory: what an instruction reads
  is what the case gives, or a made-up byte that it writes down. **No byte of a machine's ROM is read
  by the processor or reaches the vectors**: the machine is there only because MAME has no processor
  without one.

MAME starts a machine only when its ROM set is whole: `compan2`, `classic`, `boris`, `avrmax`, `im01`,
`gk2000`, `sdiamond`, `miniscco`, `mm1`, `tschess`, `cpchess2`, `sjunior`, `risc2500`, and `leonardo`
with `osa_sparc`. The picture of a display (`.svg`) and the two `palce16v8h` files count in it, though
no vector depends on them. If your sets lack them, a folder of stand-ins, given as
`--roms "stand-ins;rom"`, is enough: `<set>/<name>.svg` with any SVG picture, and an empty line in each
`.jed`. MAME warns of their checksums and goes on.

An opcode that MAME's processor does not have can stop it for good; `record.py` then gives up after
`--timeout` seconds and names the case.

## What the vectors leave out

- Interrupts, timers, ports, and the instructions that only wait for one.
- What MAME 0.289 does not have: DIVScc and SCAN of the SPARClite, and most of what the CDP1806 adds
  to the CDP1802 (its development version has it: record them again with the release that follows).
- What MAME does otherwise than the data sheet in a way that would hide the rest: some uses of R15 on
  the ARM. The generators' comments name each one.
- The clocks of the ARM and the SPARClite, which count their boards' memory, and those of the CDP1806.

What the cores do otherwise than the vectors is written in their tests, each with its reason.
