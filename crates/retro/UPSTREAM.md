# Upstream: MAME and the other sources of the vintage machines

The emulators of `crates/retro`, and of `crates/retro-cpu` and `crates/retro-devices` under it,
follow [MAME](https://github.com/mamedev/mame): its processor cores, its
device models and its drivers of chess computers. Every MAME file named here carries the header
`license:BSD-3-Clause` and the copyright holders listed beside it. The licence's text is in
[LICENSES/BSD-3-Clause.txt](../../LICENSES/BSD-3-Clause.txt).

No ROM is part of this repository.

## What the revisions mean

The commits that added these files did not record the MAME revision they were written from. The
revision given is MAME's last commit to that file on the day its Rust counterpart was first
committed here (13 to 22 December 2026): the newest version its author can have read, not proof of
the one read. The documents under `tools/vintage` link to two MAME revisions, `acc0aff7` (18
December 2026) and `e26608f1` (21 December 2026).

A new file that follows MAME names the MAME file, its revision and its copyright holders in its
header, and gets its line here. Our files are named from `crates/` on.

## Processor cores

| Rust file | MAME files and revisions | Copyright holders |
|---|---|---|
| `retro-cpu/src/avr8/` | `devices/cpu/avr8/avr8.cpp` a8e7c6b6bc, `avr8ops.hxx` 2f0201f77a | Ryan Holtz, Sandro Ronco, Felipe Sanches |
| `retro-cpu/src/cosmac/` | `devices/cpu/cosmac/cosmac.cpp` e1ff15862c | Curt Coder |
| `retro-cpu/src/f8/` | `devices/cpu/f8/f8.cpp` 8089ec90d3, `devices/machine/f3853.cpp` 0baa5b7fdd | Juergen Buchmueller, Wilbert Pol, hap |
| `retro-cpu/src/hd6301/` | `devices/cpu/m6800/m6801.cpp` 2eb40cf6c6, `m6800.cpp` f7daafde0f, `6800ops.hxx` 035b34aa99 | Aaron Giles |
| `retro-cpu/src/i8080/` | `devices/cpu/i8085/i8085.cpp` 48f2c99365 | Juergen Buchmueller, Roberto Fresca, Grull Osgo |
| `retro-cpu/src/i86/` | `devices/cpu/i86/i86.cpp` 1bc2ebe1a3, `i86inline.h` fa9419ba91, `devices/cpu/nec/nec.cpp` 58f90f43e7, `necinstr.hxx` 8be362219b, `necmacro.h` 58f90f43e7, `necea.h` 6caef2579a | Carl, Bryan McPhail |
| `retro-cpu/src/m65/` | `devices/cpu/m6502/om6502.lst` e59c49eb85, `ow65c02.lst` 370d8dffb7, `ow65c02s.lst` 370d8dffb7, `dm6502.lst` 0409e04151, `dw65c02.lst` af66ca419b, `dr65c02.lst` 29eb0038ad, `dw65c02s.lst` 3f690ce5ee, `m6502.cpp` e59c49eb85, `w65c02.cpp` e59c49eb85 | Olivier Galibert |
| `retro-cpu/src/mcs48/` | `devices/cpu/mcs48/mcs48.cpp` 90c0a195dc | Dan Boris, Mirko Buffoni, Aaron Giles, Couriersud |
| `retro-cpu/src/t11/` | `devices/cpu/t11/t11.cpp` edbffa754e, `t11ops.hxx` 8f9b0e3517, `t11table.hxx` edbffa754e | Aaron Giles |
| `retro-cpu/src/z80/` | `devices/cpu/z80/z80.cpp` 2b4bd12bbc, `z80.lst` 47d7645d81 | Juergen Buchmueller, Andrei I. Holub |
| `retro-cpu/src/h8/` | `devices/cpu/h8/h8.cpp` acdfcf74a2, `h8.lst` c45ff20be5, `h8325.cpp` df8be62800, `h83217.cpp` 49de3de4b0 | Olivier Galibert, hap |
| `retro-cpu/src/h8/peripherals.rs` | `devices/cpu/h8/h8_intc.cpp` e26608f19f | Olivier Galibert |
| `retro-cpu/src/h8s/` | `devices/cpu/h8/h8.cpp` acdfcf74a2, `h8.lst` c45ff20be5, `h8s2000.cpp` 3bb9487dfc, `h8s2319.cpp` 49de3de4b0 | Olivier Galibert, hap |
| `retro-cpu/src/hmcs40/` | `devices/cpu/hmcs40/hmcs40.cpp` b1181f8602, `hmcs40op.cpp` 9ca21b386b | hap |
| `retro-cpu/src/hmcs400/` | `devices/cpu/hmcs400/hmcs400.cpp` b76d72b20c, `hmcs400op.cpp` 10a4b1a6ce | hap |
| `retro-cpu/src/z8/` | `devices/cpu/z8/z8.cpp` 8089ec90d3, `z8ops.hxx` c91b3755d7 | Curt Coder, AJR |

`retro-cpu/src/arm/` was written from ARM's public documentation, says the owner of this project; it follows
no MAME file.

The translators (`arm/jit.rs`, `avr8/jit*`, `h8/jit*`, `h8_jit*`, `h8s/jit.rs`, `sparclite/jit*`,
`jit68k*` and `rv32*`) name no upstream source. MAME's own recompilers target other
hosts and were not compared.

### Port or independent work

Each core was compared on 25 December 2026 with the files of the tag `mame0289`: shared runs of six
words in comments, of twelve numbers in the code, shared names, and some functions side by side.
The comparison covers samples, not every line. Every core is laid out for Rust, one `match` over
the opcodes and a bus as a type parameter; none looks like a line-by-line translation of a whole
file.

| Core | What it says of itself | What the comparison shows |
|---|---|---|
| `avr8/` | "Follows MAME's `src/devices/cpu/avr8/`" | **Adapted.** Timer 2's control is MAME's `update_timer_clock_source`, step for step, with its divisor table and its 0xffff for a stopped timer. The header lists MAME's departures from the data sheet that are kept |
| `f8/` | "Follows MAME's `f8.cpp` and `f3853.cpp`" | **Adapted.** The timer's count table is built as `f3853.cpp` builds it: the same shift register, the same start at 0xfe, the same 0xff that stops it |
| `hd6301/` | "Follows MAME's `src/devices/cpu/m6800/`" | **Adapted.** The cycle table equals `cycles_63701` in all 256 entries, the filler value of undefined opcodes included. Fourteen of MAME's names recur (`pending_tcsr`, `port2_written`, `clear_pending_isf`…) |
| `hmcs40/` | "Follows MAME's `src/devices/cpu/hmcs40/`" | **Adapted.** The program counter's successor is `increment_pc`, line for line; `clock_timer`, `take_interrupt`, `ram_r`, `ram_w`, `read_r`, `write_d` are MAME's functions |
| `hmcs400/` | "following MAME's devices/cpu/hmcs400" | **Adapted.** MAME's two divisor tables, port direction masks (0x16affe, 0xffc00) and prescaler logic |
| `i8080/` | "as MAME's `i8085` core runs it in 8080 mode" | **Adapted.** The cycles its tests expect equal `lut_cycles_8080` in all 256 entries |
| `i86/` | "Follows MAME's `src/devices/cpu/i86/` … and `src/devices/cpu/nec/`" | **Adapted.** MAME's `m_i8086_timing` and `m_i8086_ea_timing` are reproduced under the names of the table's entries, their departures from the data sheet included. DAA, DAS, AAA, AAS, AAM, IMUL's flags, and the V20's ENTER, INS, ROL4, ROR4, ADD4S, SUB4S, CMP4S, REPC and FPO2 follow recordings of real chips instead |
| `m65/` | "Follows MAME's `src/devices/cpu/m6502/`" | **Adapted.** The decimal ADC, SBC and ARR are `do_adc_d`, `do_sbc_d` and `do_arr_d`, statement for statement on unpacked flags. The tests hold a second copy of MAME's arithmetic as their reference (`m65/tests/flags.rs`), and commit `ebf7034` checked the core against MAME's microcode made into an interpreter |
| `mcs48/` | "as MAME models them" | **Adapted.** The cycle table equals the cycles of MAME's 256 handlers; the decimal adjustment is MAME's `da_a`; seven of MAME's names recur |
| `t11/` | "as MAME models it" | **Adapted.** The interrupt table is MAME's `irq_table`, entry for entry; nine of MAME's names recur |
| `cosmac/` | "Follows MAME's `cosmac.cpp`" | **Written after MAME's**, by its header and commit `c37f21f`. The interrupt cycle does the same steps in the same order. No shared table or comment in the sample |
| `z80/` | "as MAME models the NMOS part" | **Written after MAME's**, by its header and commit `a61fd56`. It has MAME's flag details (Q, WZ, the block instructions). No shared table or comment in the sample; the functions compared are built differently |
| `h8/`, `h8s/` | encodings, timings and peripheral maps "follow MAME's H8 core" | **The facts are credited to MAME, the code is its own** in the sample: another decoder, flags computed another way, whole instructions where MAME steps through microcode. `tools/vintage/h8s.md` also names Renesas's manual |
| `z8/` | "References: Zilog Z8 CPU User Manual UM0016 and MAME src/devices/cpu/z8" | **The code is its own** in the sample: one function for the arithmetic, timers counted another way, only what the machine needs |
| `sparclite/` | Fujitsu's manual for the processor, MAME's `sparc.cpp` of the OSA bus for the board only | **The processor names no MAME source.** Nothing in common with MAME's `src/devices/cpu/sparc/sparc.cpp` (Ryan Holtz): another way to keep the register windows and to test conditions |
| `arm/` | nothing | **Origin not recorded.** See below |

### `arm/`

The ARM2 and ARM60 core and its translator arrived together in commit `f47d698` (20 December 2026),
whose message names no source, and no later commit does. `tools/vintage/rv32/arm.md` lists the
hardware references of that work: MAME's drivers of the machines and an
[ARM instruction and timing reference](https://wss.co.uk/pinknoise/ARMinstrs/ARMinstrs.html). MAME's
core, `src/devices/cpu/arm/arm.cpp` (BSD-3-Clause, Bryan McPhail, Phil Stroffolino), is not in the
list. Compared with it at `mame0289`, `arm/` shares no comment, table or name, banks the registers
by copy where MAME maps them through a table, keeps the program counter apart from the flags, and
reads it 12 bytes ahead in register-specified shifts, which MAME's source leaves to do.

## Chips

| Rust file | MAME files and revisions | Copyright holders |
|---|---|---|
| `retro-devices/src/board.rs` | `devices/machine/sensorboard.cpp` 04d2fb8cd4 | hap |
| `retro-devices/src/gantry.rs` | `devices/machine/gmboard.cpp` e26608f19f | hap |
| `retro-devices/src/hd44780.rs` | `devices/video/hd44780.cpp` f1d3b05aac | Sandro Ronco |
| `retro-devices/src/i8255.rs` | `devices/machine/i8255.cpp` eeb9e57858 | Curt Coder |
| `retro-devices/src/leds.rs`, `retro-devices/src/steady_leds.rs` | `devices/video/pwm.cpp` 04d2fb8cd4 | hap |
| `retro-devices/src/pcf2112.rs` | `devices/video/pcf2100.cpp` 202c33d5e4 | hap |
| `retro-devices/src/pia6821.rs` | `devices/machine/6821pia.cpp` e9c1f4a42a | Aaron Giles, Nathan Woods |
| `retro-devices/src/riot6530.rs` | `mame/commodore/chessmate.cpp` 5f4e3730d9 | Peter Trauner, hap |
| `retro-devices/src/via6522.rs` | `devices/machine/6522via.cpp` b4d7ff30e2 | Peter Trauner, Mathis Rosenhauer |
| `retro-devices/src/z80pio.rs` | `devices/machine/z80pio.cpp` c92ee7270b | Curt Coder |

The machines wire these chips and hold no model of their own of them. The field names of
`via6522.rs` and `pia6821.rs` are MAME's members (`ddr_a`, `out_b`, `t2_active`…).

## Machines

Memory maps, clocks, the wiring of keys, boards, LEDs and displays, and the timing of the sensors
come from these drivers. Runs of ten shared numbers were searched in every file: `robotadv.rs`,
`ggm.rs`, `master.rs` and `h8pressure.rs` have some in common with their driver. Two were read beside
theirs. `constellation.rs` takes the facts of `const.cpp` (addresses, clocks, the meaning of each bit) and
is built differently. The arm of `robotadv.rs` is adapted from the simulation in `robotadv.cpp`
(`update_clawpos`, `update_limits`), dimensions included. The others were not read side by side.

| Rust file | MAME files and revisions | Copyright holders |
|---|---|---|
| `retro/src/machines/other/arb.rs` | `mame/chess/ave_arb.cpp` 5f4e3730d9 | hap |
| `retro/src/machines/other/avrmax.rs` | `mame/elektor/avrmax.cpp` 3b42f66ac4 | hap |
| `retro/src/machines/saitek/blitz.rs` | `mame/saitek/blitz.cpp` 774a180df2 | hap |
| `retro/src/machines/applied_concepts/boris.rs` | `mame/appliedconcepts/boris.cpp` e04ef105c5, `borisdpl.cpp` e04ef105c5 | hap, Sandro Ronco |
| `retro/src/machines/mephisto/brikett.rs` | `mame/hegenerglaser/brikett.cpp` c1b0c8ddac, `mdisplay1.cpp` f4f6f34f2a | hap |
| `retro/src/machines/fidelity/cc1.rs` | `mame/fidelity/cc1.cpp` b76d72b20c | hap |
| `retro/src/machines/novag/cexpert.rs` | `mame/novag/cexpert.cpp` 1fe6970e71, `cforte.cpp` dc3e63cc20, `devices/video/hlcd0538.cpp` 3ef17e1306 | hap |
| `retro/src/machines/fidelity/challenger.rs` | `mame/fidelity/cc10.cpp` bba14ec7ba, `cc7.cpp` bdc96c8ea5, `vcc.cpp` 5f4e3730d9 | Jonathan Gevaryahu, Sandro Ronco, hap, Kevin Horton |
| `retro/src/machines/cxg/chess3008.rs` | `mame/newcrest/chess3008.cpp` 5a9161c8cd | hap |
| `retro/src/machines/other/chessking.rs` | `mame/handheld/chessking.cpp` 8cbf055b65 | David Haywood, hap |
| `retro/src/machines/other/chessmate.rs` | `mame/commodore/chessmate.cpp` 5f4e3730d9 | Peter Trauner, hap |
| `retro/src/machines/gdr/chessmst.rs` | `mame/ddr/chessmst.cpp` 1ac5dc155e, `chessmstdm.cpp` f4f6f34f2a | Sandro Ronco, hap |
| `retro/src/machines/fidelity/chesster.rs` | `mame/fidelity/chesster.cpp` 07a5efec72 | hap |
| `retro/src/machines/saitek/chesstrv.rs` | `mame/saitek/chesstrv.cpp` 774a180df2 | Sandro Ronco, hap |
| `retro/src/machines/saitek/companion.rs` | `mame/saitek/companion.cpp` bdc96c8ea5 | hap |
| `retro/src/machines/saitek/companion2.rs` | `mame/saitek/companion2.cpp` bba14ec7ba | hap |
| `retro/src/machines/other/compuchess.rs` | `mame/chess/compuchess.cpp` e04ef105c5 | Peter Trauner, Wilbert Pol, hap |
| `retro/src/machines/cxg/computachess.rs` | `mame/newcrest/computachess.cpp` bba14ec7ba, `computachess2.cpp` bba14ec7ba, `mame/saitek/electrio.cpp` f4f6f34f2a | hap |
| `retro/src/machines/other/conchess.rs` | `mame/chess/conchess.cpp` 59bf5f40e7 | hap |
| `retro/src/machines/other/conic.rs` | `mame/chess/conic_cchess2.cpp` 5f4e3730d9 | hap |
| `retro/src/machines/saitek/cp2000.rs` | `mame/saitek/cp2000.cpp` e04ef105c5 | hap |
| `retro/src/machines/fidelity/csc.rs` | `mame/fidelity/csc.cpp` a864c848c9 | Kevin Horton, Jonathan Gevaryahu, Sandro Ronco, hap |
| `retro/src/machines/other/cyrus.rs` | `mame/chess/regence.cpp` 5f4e3730d9, `mame/newcrest/chess2001.cpp` 6c7b612426 | hap |
| `retro/src/machines/soviet/debut.rs` | `mame/ussr/debut.cpp` 8cbf055b65 | hap |
| `retro/src/machines/saitek/delta1.rs` | `mame/saitek/delta1.cpp` e04ef105c5 | hap |
| `retro/src/machines/fidelity/desdis.rs` | `mame/fidelity/desdis.cpp` af66ca419b | hap |
| `retro/src/machines/novag/diablo.rs` | `mame/novag/diablo.cpp` 774a180df2 | hap |
| `retro/src/machines/cxg/dominator.rs` | `mame/newcrest/dominator.cpp` 5a9161c8cd | hap |
| `retro/src/machines/fidelity/eag68k.rs` | `mame/fidelity/eag68k.cpp` 19e0c0c760 | hap |
| `retro/src/machines/fidelity/elegance.rs` | `mame/fidelity/elegance.cpp` ead01ec367, `clockdiv.cpp` 9aa8a793f9 | hap |
| `retro/src/machines/fidelity/elite.rs` | `mame/fidelity/elite.cpp` ead01ec367, `clockdiv.cpp` 9aa8a793f9 | hap |
| `retro/src/machines/mephisto/europa.rs` | `mame/hegenerglaser/europa.cpp` 5f4e3730d9, `mame/newcrest/professor.cpp` 774a180df2, `mame/yeno/416xl.cpp` 5f4e3730d9, `devices/video/lc7580.cpp` 202c33d5e4 | hap |
| `retro/src/machines/mephisto/excalibur.rs` | `mame/hegenerglaser/excalibur.cpp` a8a155d33a | hap |
| `retro/src/machines/saitek/exechess.rs` | `mame/saitek/exechess.cpp` 774a180df2, `devices/video/hlcd0538.cpp` 3ef17e1306 | hap |
| `retro/src/machines/fidelity/shared.rs` | `mame/fidelity/clockdiv.cpp` 9aa8a793f9 | hap |
| `retro/src/machines/fidelity/excellence.rs` | `mame/fidelity/excel.cpp` 56081bce92 | hap |
| `retro/src/machines/applied_concepts/ggm.rs` | `mame/appliedconcepts/ggm.cpp` f4f6f34f2a | hap |
| `retro/src/machines/saitek/gk2000.rs` | `mame/saitek/gk2000.cpp` 774a180df2, `tatrain.cpp` 9c56c134fc | hap |
| `retro/src/machines/saitek/h8pressure.rs` | `mame/newcrest/legend.cpp` 774a180df2, `mame/saitek/prisma.cpp` 774a180df2, `chessac.cpp` 774a180df2 | hap |
| `retro/src/machines/other/hmcs_keypad.rs` | `mame/newcrest/pchess.cpp` 774a180df2, `mame/chessking/pmicrodx.cpp` 774a180df2 | hap |
| `retro/src/machines/soviet/im01.rs` | `mame/ussr/im01.cpp` bdc96c8ea5 | hap |
| `retro/src/machines/saitek/intchess.rs` | `mame/saitek/intchess.cpp` 774a180df2 | hap |
| `retro/src/machines/soviet/intel02.rs` | `mame/ussr/intellect02.cpp` b76d72b20c | hap |
| `retro/src/machines/other/ivan.rs` | `mame/excalibur/ivant.cpp` d45679cd8c, `ivanto.cpp` d45679cd8c, `grandmaster.cpp` 476fc5d60d | hap |
| `retro/src/machines/other/korchnoi.rs` | `mame/chess/conic_cchess3.cpp` 7a755b7d73 | hap |
| `retro/src/machines/saitek/leonardo.rs` | `mame/saitek/leonardo.cpp` e64983d9ab, `renaissance.cpp` 774a180df2, `turbos24k.cpp` f4f6f34f2a | hap |
| `retro/src/machines/saitek/mark5.rs` | `mame/saitek/mark5.cpp` 774a180df2 | hap |
| `retro/src/machines/other/master.rs` | `mame/chessking/master.cpp` 788f1c7586 | hap |
| `retro/src/machines/other/mattel.rs` | `mame/mattel/chess.cpp` 774a180df2, `devices/video/hlcd0515.cpp` 1615b8551a | hap |
| `retro/src/machines/mephisto/mm2.rs` | `mame/hegenerglaser/mm2.cpp` a48dbd277a, `mboard.cpp` f4f6f34f2a, `mdisplay1.cpp` f4f6f34f2a | Dirk Verwiebe, Cowering, hap, Sandro Ronco |
| `retro/src/machines/mephisto/mephisto68k.rs` | `mame/hegenerglaser/amsterdam.cpp` a8a155d33a, `glasgow.cpp` a8a155d33a, `mboard.cpp` f4f6f34f2a, `mdisplay1.cpp` f4f6f34f2a | Dirk Verwiebe, Cowering, hap, Sandro Ronco |
| `retro/src/machines/saitek/minichess.rs` | `mame/saitek/minichess.cpp` 774a180df2 | hap |
| `retro/src/machines/mephisto/mm1.rs` | `mame/hegenerglaser/mm1.cpp` a8a155d33a, `mboard.cpp` f4f6f34f2a, `mdisplay1.cpp` f4f6f34f2a | hap, Sandro Ronco |
| `retro/src/machines/mephisto/mm6.rs` | `mame/hegenerglaser/mm6.cpp` a48dbd277a, `mboard.cpp` f4f6f34f2a, `mdisplay3.cpp` 774a180df2 | hap, Sandro Ronco |
| `retro/src/machines/mephisto/modular.rs` | `mame/hegenerglaser/modular.cpp` a8a155d33a, `modular_tm.cpp` a8a155d33a, `berlin.cpp` a8a155d33a, `mboard.cpp` f4f6f34f2a, `mdisplay2.cpp` 774a180df2 | Dirk Verwiebe, Cowering, Sandro Ronco, hap |
| `retro/src/machines/mephisto/mondial.rs` | `mame/hegenerglaser/mondial.cpp` ef8fcfeb11, `mondial2.cpp` ef8fcfeb11, `smondial.cpp` f4f6f34f2a, `modena.cpp` a8a155d33a, `mdisplay1.cpp` f4f6f34f2a | Sandro Ronco, hap |
| `retro/src/machines/mephisto/mondial68k.rs` | `mame/hegenerglaser/mondial68k.cpp` f4f6f34f2a | Sandro Ronco, hap |
| `retro/src/machines/mephisto/montec.rs` | `mame/hegenerglaser/montec.cpp` f4f6f34f2a, `mboard.cpp` f4f6f34f2a | Sandro Ronco, hap |
| `retro/src/machines/novag/nmicro.rs` | `mame/novag/micro.cpp` bdc96c8ea5 | hap |
| `retro/src/machines/motorised/drive65.rs` | `mame/miltonbradley/grandmaster.cpp` e26608f19f, `mame/fidelity/phantom.cpp` e26608f19f | hap, Sandro Ronco |
| `retro/src/machines/motorised/mirage.rs` | `mame/excalibur/mirage.cpp` e26608f19f | hap |
| `retro/src/machines/novag/constellation.rs` | `mame/novag/const.cpp` 6e5d00aba2 | hap |
| `retro/src/machines/novag/novag6301.rs` | `mame/novag/constjr.cpp` 5f4e3730d9, `accord.cpp` 6d7a895423, `mentor16.cpp` f4f6f34f2a | hap |
| `retro/src/machines/novag/novagh8.rs` | `mame/novag/diamond.cpp` 774a180df2, `sapphire.cpp` 3872a4f548, `emerclp.cpp` 774a180df2, `zircon2.cpp` f4f6f34f2a | hap |
| `retro/src/machines/mephisto/polgar.rs` | `mame/hegenerglaser/polgar.cpp` a8a155d33a, `academy.cpp` a8a155d33a, `milano.cpp` a8a155d33a, `mboard.cpp` f4f6f34f2a, `mdisplay2.cpp` 774a180df2 | Sandro Ronco, hap |
| `retro/src/machines/mephisto/polgar/risc.rs` | `mame/hegenerglaser/risc.cpp` a8a155d33a, `devices/machine/chessmachine.cpp` 6d6264e0ed | Sandro Ronco, hap |
| `retro/src/machines/novag/primo.rs` | `mame/novag/primo.cpp` 774a180df2 | hap |
| `retro/src/machines/applied_concepts/prodigy.rs` | `mame/appliedconcepts/prodigy.cpp` bdc96c8ea5 | hap, Joakim Larsson Edstrom |
| `retro/src/machines/tasc/risc.rs` | `mame/saitek/risc2500.cpp` 3b6f9ee255, `devices/machine/smartboard.cpp` 04d2fb8cd4, `mame/chess/tasc.cpp` 3b6f9ee255 | Sandro Ronco, hap |
| `retro/src/machines/novag/robotadv.rs` | `mame/novag/robotadv.cpp` f4f6f34f2a | hap |
| `retro/src/machines/mephisto/roma2.rs` | `mame/hegenerglaser/roma2.cpp` a8a155d33a, `mboard.cpp` f4f6f34f2a, `mdisplay1.cpp` f4f6f34f2a | hap, Sandro Ronco |
| `retro/src/machines/novag/savant.rs` | `mame/novag/savant.cpp` 774a180df2 | hap |
| `retro/src/machines/fidelity/sc12.rs` | `mame/fidelity/sc12.cpp` ead01ec367, `clockdiv.cpp` 9aa8a793f9 | hap |
| `retro/src/machines/gdr/sc2.rs` | `mame/ddr/sc2.cpp` 5f4e3730d9, `slc1.cpp` f4f6f34f2a | Sandro Ronco, hap, Robbbert |
| `retro/src/machines/gdr/sc2/trainer.rs` | `mame/ddr/lc80.cpp` f4f6f34f2a, `poly880.cpp` d3b3c54845 | Curt Coder, hap |
| `retro/src/machines/fidelity/sc9.rs` | `mame/fidelity/sc9.cpp` fd542d66d7 | hap |
| `retro/src/machines/fidelity/scc.rs` | `mame/fidelity/sc8.cpp` bdc96c8ea5, `vsc.cpp` ead01ec367 | hap, Kevin Horton, Jonathan Gevaryahu, Sandro Ronco |
| `retro/src/machines/saitek/scisys.rs` | `mame/saitek/prschess.cpp` bdc96c8ea5, `schess.cpp` bcf9f42e29 | hap |
| `retro/src/machines/novag/sdiamond.rs` | `mame/novag/sdiamond.cpp` 774a180df2 | hap |
| `retro/src/machines/fidelity/sensory48.rs` | `mame/fidelity/sc6.cpp` dd1f5e032a, `eldorado.cpp` bdc96c8ea5, `mame/novag/micro2.cpp` 07a5efec72, `mame/fidelity/msc.cpp` bdc96c8ea5 | hap |
| `retro/src/machines/cxg/senterprise.rs` | `mame/newcrest/senterprise.cpp` 5a9161c8cd | hap |
| `retro/src/machines/novag/sexpert.rs` | `mame/novag/sexpert.cpp` dc3e63cc20 | hap |
| `retro/src/machines/cxg/sphinx40.rs` | `mame/newcrest/sphinx40.cpp` d066f16134 | hap |
| `retro/src/machines/cxg/sphinx400.rs` | `mame/newcrest/junior.cpp` 774a180df2, `royal.cpp` f4f6f34f2a | hap |
| `retro/src/machines/saitek/ssystem3.rs` | `mame/saitek/ssystem3.cpp` 774a180df2 | hap |
| `retro/src/machines/saitek/stratos.rs` | `mame/saitek/stratos.cpp` a5191aeddb, `corona.cpp` af66ca419b, `simultano.cpp` 774a180df2 | Olivier Galibert, hap |
| `retro/src/machines/saitek/superstar.rs` | `mame/saitek/superstar.cpp` 6e5d00aba2 | hap |
| `retro/src/machines/other/triomphe.rs` | `mame/chessking/triomphe.cpp` bdc96c8ea5 | hap |
| `retro/src/machines/other/tryom.rs` | `mame/tryom/chess.cpp` 0baa5b7fdd | hap |
| `retro/src/machines/saitek/tschess.rs` | `mame/saitek/tschess.cpp` bba14ec7ba | hap |
| `retro/src/machines/saitek/turbo16k.rs` | `mame/saitek/turbo16k.cpp` f4f6f34f2a | hap |
| `retro/src/machines/novag/vip.rs` | `mame/novag/vip.cpp` 774a180df2 | hap |
| `retro/src/machines/yeno/y301xl.rs` | `mame/yeno/301xl.cpp` 5f4e3730d9 | hap |
| `retro/src/machines/yeno/y532xl.rs` | `mame/yeno/532xl.cpp` d066f16134, `devices/video/hd61603.cpp` 7410d18d46 | hap |
| `retro/src/machines/saitek/osa.rs` | `devices/bus/saitek_osa/bruteforce.cpp` d39e7ca85f, `expansion.cpp` 774a180df2, `maestro.cpp` 891eebbd29, `maestroa.cpp` 891eebbd29, `sparc.cpp` 891eebbd29 | hap, Dirk Best |
| `retro-cpu/src/sparclite/` | `devices/bus/saitek_osa/sparc.cpp` 891eebbd29 | hap |

Two machines name no MAME driver in their source, but their documentation does:
`tools/vintage/rv32/corep4x/chesscard.md` and `tools/vintage/ssapphire.md`.

| Rust file | MAME files and revisions | Copyright holders |
|---|---|---|
| `retro/src/machines/tasc/chesscard.rs` | `devices/bus/isa/finalchs.cpp` b7853755e4, `devices/bus/c64/fcc.cpp` b7853755e4 | hap, Curt Coder |
| `retro/src/machines/novag/ssapphire.rs` | `mame/novag/ssapphire.cpp` 3f84b32e98 | hap |

## How the machines are played

Key sequences, and how a move is read on LEDs and displays, follow the interfaces of Sandro Ronco's
[mame-chessengine](https://github.com/sronco/mame-chessengine) plugin (`license:BSD-3-Clause` in its
files; the repository has no licence file). The files that do so say it in their header. Its last
commit before this work is `628819752af0228aecf5dd54343c3b9d0c0dab17` (30 April 2021).

## Names, levels and ratings

- ROM file names, sizes and hashes (`catalogue/roms.toml`): MAME's drivers, and
  its software lists `hash/ggm.xml`, `hash/intellect02.xml` and `hash/fidel_msc.xml` (CC0-1.0), read
  by `tools/vintage/fetch.sh` from MAME's main branch.
- Levels and Elo ratings: `retro.ini` of
  [RandyR99/mame_for_picochess](https://github.com/RandyR99/mame_for_picochess) (GPL-3.0), whose last
  commit before this work is `e0c57ef6968ec8375579ae768ac1a4d7e5bcacda` (11 November 2026).

## Turochamp and MicroChess

- `src/turochamp.rs` is a port of [PyTuroChamp](https://github.com/mdoege/PyTuroChamp) at
  `8a605e3fdaf7c1f605115306c30e3433b39ff8c8`, which its README puts in the public domain (the opening
  book, under the GPL, is not used). `tests/it/turochamp.tsv` is what that revision plays, written by
  `tools/turochamp/golden.py`.
- `src/microchess/microchess.h65` is Peter Jennings's program (MIT), unchanged; its origin and the
  author's statement are in [src/microchess/LICENSE](src/microchess/LICENSE).
