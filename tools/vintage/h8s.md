# Novag Star Diamond and Star Sapphire feasibility

Start with Star Diamond. Both machines need a new H8S/2000 execution
model. Star Sapphire also depends on a separate controller connected to
SCI0. Its firmware is undumped and MAME marks the machine as non-working.
Neither set is registered as playable.

## Reproduce the startup inspection

Run `python3 tools/vintage/h8s.py "$FEMTOCHESS_ROMS"` with local
`sdiamond.zip` and `ssapphire.zip`. Only the reviewed 512 KiB program chips
are selected by size and CRC. The probe swaps each byte pair and reads
the big-endian vectors, the stack and status setup, the first transfer
and the I/O initialization table. This is static analysis. It gives
checkpoints for a future interpreter without running either ROM.

| Checkpoint (hex addresses) | Star Diamond V1.04 | Star Sapphire V1.01 |
|---|---|---|
| Program CRC32 | ee9a4fee | 3854c8cb |
| Reset PC, initial ER7 | 0001c4, fffc00 | 0001c4, fffc00 |
| First transfer | JMP 001758 | JSR 005232 |
| I/O routine | 005004 | 005232 |
| I/O table | 0050c8, 20 distinct destinations | 005344, 20 distinct destinations |
| Timer channels 4, 5 (vectors 56, 60) | 005158, 005210 | 005410, 00542e |
| SCI0 handlers other than immediate RTE | 80, 81, 82 | 80, 81 |
| SCI1 handlers other than immediate RTE | none | 84, 85, 86 |

Both programs immediately set ER7, EXR and CCR. The existing H8/300
core has 16-bit registers, PC, board addresses and reset vectors. The
first 32-bit instruction and the first stack access already require the
new model. Simply widening the ROM slice would also leave the old
translator's direct access guards incorrect.

## Implementation order

1. Build an H8S interpreter with eight 32-bit ER registers, byte and word
   aliases, CCR, EXR, a 24-bit PC and four-byte vectors. Test big-endian
   loads, effective address wrapping, JSR/RTS, interrupt entry and RTE
   on synthetic ROMs. Reuse arithmetic and flag helpers only where
   differential tests agree with the H8/300.
2. Model the 25 MHz H8S/2312 bus with external program at 000000–07ffff,
   256 KiB of battery-backed RAM at 400000–43ffff and 8 KiB of on-chip
   RAM at ffdc00–fffbff. Check the first 20 I/O writes against the tables.
   Implement port direction, data and pin reads independently. Schedule
   timer and serial events at instruction boundaries.
3. For Diamond, model power NMI, P1/P2/P3/P4/PF/PG wiring, sensors
   and LCD multiplexing. Compare the cold start, 1.e4, 1.Na3, 1.g4,
   takeback and a complete special-move sequence to the MAME driver.
   Reuse the common board follower and snapshot lifecycle.
4. Measure boot, input and search separately. At 25 MHz, a 400 MHz P4
   core has a nominal 16 host clocks per guest clock before cache and
   application costs. There is no measured x1 result. Profile basic
   blocks before choosing hot ROM pages. Reuse the shared RV32 publisher
   and checked call interface with an H8S-specific register layout and
   guarded memory map. Keep peripheral accesses in the interpreter.
5. For Sapphire, validate SCI0 exchanges against traces from a working
   machine or a documented controller protocol before adding a menu
   entry. The second serial channel is the external serial interface.

## References

The [Renesas H8S/2000 CPU description, section 2.4](https://www.renesas.com/en/document/mah/h8s2218-group-h8s2212-group-hardware-manual#page=95)
covers the register model. The part-specific map and vector assignments
come from [MAME's H8S/2312 implementation](https://github.com/mamedev/mame/blob/master/src/devices/cpu/h8/h8s2319.cpp).
The [Star Diamond](https://github.com/mamedev/mame/blob/master/src/mame/novag/sdiamond.cpp)
and [Star Sapphire](https://github.com/mamedev/mame/blob/master/src/mame/novag/ssapphire.cpp)
drivers document the hardware, chip layout and remaining controller gap.
