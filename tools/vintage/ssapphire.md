# Novag Star Sapphire V1.01 touchscreen and LCD protocol

The H8S/2312 program can reach New Game and play chess with a high-level
model of the panel MCU. These observations come from running the original
program under emulation and varying its inputs. No physical bus capture or
MCU firmware was available. All addresses and byte values below are hex
in the H8S view, after loading the flash in CPU word order.

The [MAME driver](https://github.com/mamedev/mame/blob/e26608f19f9c8bf268453f40ec58982c82cb5cdc/src/mame/novag/ssapphire.cpp)
identifies the hardware and the program (`39vf400a.ic6`, CRC32 `3854c8cb`).
It holds port 3 inputs high, which leaves this program polling at reset.
The observations apply to `ssapphire`, model 1003. The Star Diamond uses
a different board interface.

The [MAMEdev discussion](https://github.com/orgs/mamedev/discussions/332) summarizes the protocol.

## Reset sequence

The reset vector points to 0001C4. The program calls 005232 and initially
sets P3's direction mask to 23. Supply the following input levels, leaving
other input bits high. Preserve the CPU's output bits when reading the port.

| Read PC | Input | H8S response observed at P3DR (FFFF62), masked by 23 |
|---|---|---|
| 0001D4, 0001DC | P3 inputs high | 02, 02 |
| 0001E4 | PF0 high | Start the first exchange |
| 0001EC, 0001F8 | P34 low, high | 22, 02 at 0001F2, 0001FE |
| 0001EC, 0001F8 | P34 low, high | 22, 02 again |
| 00020A, 000216 | P32 low, high | 03, 02 at 000210, 00021C |
| 00020A, 000216 | P32 low, high | 03, 02 again |
| 000226 | PF0 low | Boot continues |

Use the output transitions as observations for debugging. The read PCs
are breakpoints for this ROM. The model supplies the input sequence in
read order and keeps PF0 low afterwards. It makes no claim about the
physical function of PF0. The input registers are FFFF52 and FFFF5E.

## SCI0 at the byte boundary

The H8S writes 83 to SMR0, 0D to BRR0 and 72 to SCR0. This is synchronous
mode with an external clock. RXI0 (vector 81 decimal) enters at 005834
and reads RDR0 (FFFF7D) at 005840. Watch TDR0 (FFFF7B) at 0058EE and
SSR0 (FFFF7C) at 0058F2. The program primes TDR0 with 5A. A write queues
a byte. Completing the transfer requires clocks from the panel, including
when the H8S has nothing new to display. Disabling TE resets the pending
transmitter state.

### Display request

After reset the H8S raises P35 at 005998 to request a frame. Clock in AA
on SCI0. The first transfer shifts out the previously queued 5A. The
receive handler queues the first frame byte. Clock in AA again for each
subsequent transfer until the H8S lowers P35 at 0058F6. The ROM primes
5A again for the next transaction.

Invert the bits of each frame byte after the initial 5A. The first
decoded byte counts the remaining bytes. For example, the startup
display test gives the following TDR0 writes while P35 is high.

```text
raw       F5 FF F5 8B 9A 8C 8B F5 FF FF FF
inverted  0A 00 0A 74 65 73 74 0A 00 00 00
```

A sweep from identical CPU snapshots tried all 256 possible input bytes
before each of these 11 TDR0 writes. Only AA advanced the frame at each
position. This checks the bytes that solicit output. The final transfer
to shift out the last queued byte also uses AA in the model.

### Touch input

While P35 is low, clock in the touch code. The H8S queues its one's
complement. Clock that value back in. For example, e2 sends 64 then 9B.
At the display test, only 7F out of 256 possible second bytes following
80 produced `New Game \r\n` on SCI1 in the observation window. SCI1 is the
external serial port, separate from the panel.

The model waits 1,000 guest clocks between display exchanges, 10,000
between the two bytes of a touch and 200 ms after the pair, at 25 MHz.
These are working emulation parameters. At 100 ms some touches were lost.
The oscillator frequency on the panel does not establish its bit rate.

* Squares have the row in the high nibble and file in the low nibble.
  From the White side, a8 is 00, h8 is 07, a1 is 70 and h1 is 77.
* Leave the display test with 80, then allow one guest second for startup.
  To select B2, send 80, 83, 61, 87 as four touches. The decoded level
  frame is `0A 07 41 76 3A 20 35 73 2F 6D 76` (five seconds per move).
* A further 87 (Go) starts the machine as White. Two A0 touches after
  setting the level enable referee mode. The confirmation appears on SCI1.
* Promotion uses 81, 82, 83 or 84 for knight, bishop, rook or queen.

## Move frames and a test game

At B2, enter 1.e4, wait for the machine reply, then enter 2.Nf3.
Each input must be echoed before treating a new frame as the reply.
The table omits separate alphanumeric display frames.

| Move | Touch codes | Raw TDR0 writes during P35 high | Inverted frame |
|---|---|---|---|
| e2e4 | 64, 44 | FA 7E 9B BB FE F2 | 05 81 64 44 01 0D |
| e7e5 | ROM reply | FA 7E EB CB FE F2 | 05 81 14 34 01 0D |
| g1f3 | 76, 55 | FA 7E 89 AA FD FB | 05 81 76 55 02 04 |
| b8c6 | ROM reply | FA 7E FE DD FD FD | 05 81 01 22 02 02 |

After 05 81 the first two fields are the source and destination, masked
with 77. The low three bits of the next field give the piece, including
the chosen promotion. In referee mode we observed `05 81 B4 23 09 02`
for e5xd6 en passant, `05 81 74 76 0E 03` for White castling kingside,
and `05 81 91 00 5A 02` for b7xa8=N. The remaining flags and last field
are only partly understood. A full panel implementation still needs the
other display commands, icons, power states and electrical timing.

## Reproduction in FemtoChess

Use a local `ssapphire.zip`. The [panel implementation and tests](../../crates/retro/src/machines/novag/ssapphire.rs)
exercise the byte sweeps, the eleven level displays, playing as White,
and both colours promoting in a referee game. The [game tests](../../crates/retro/tests/it/machines.rs)
read replies through the normal engine interface. The [H8S notes](h8s.md)
cover the CPU model and RV32 checks.

```sh
export FEMTOCHESS_ROMS="$PWD/rom"
python3 tools/vintage/h8s.py "$FEMTOCHESS_ROMS" --set ssapphire
cargo test --release -p femtochess-retro --lib --test machines -- star_sapphire --include-ignored
```
