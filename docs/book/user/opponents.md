# Choose your opponent

<p align="center">
  <img src="../../screenshots/maia.png" width="31%" alt="Choosing Maia's rating, colour and time control">
  <img src="../../screenshots/gaia.png" width="31%" alt="Gaia selected as the full-strength opponent">
  <img src="../../screenshots/vintage.png" width="31%" alt="Vintage chess computers sorted by playing strength">
</p>

## Maia-3 · Human-like

Want to practise against someone around your own strength? Choose **Human-like** and
set Maia's rating anywhere from **600 to 2600 Elo**.

[Maia-3](https://github.com/CSSLab/maia3) learned from games between human players.
It considers both players' ratings and estimates how likely a person is to play each
move. It then picks from those possibilities, right from the opening. Play the same
line twice and you may get a different reply, including the occasional very human
mistake.

Your games also give **your own rating**. It moves after each game that counts, keeps a
question mark for the first ten or so, and Maia can follow it from one game to the next.
Games with a hint or a takeback don't count, nor do a guest's: turn on **A guest plays**
in the game's menu.

## Gaia · Strong

Choose **Strong** to play [Gaia](https://github.com/jromang/gaiachess) at full strength.
David Rabel and I wrote Gaia, and I've adapted it to run directly on the ESP32-P4.
It searches ahead and evaluates positions with **GaiaNet P4-B**, a 3.2 MB neural
network (NNUE) small enough to run alongside Maia-3.

Gaia is also the engine behind the tutor, hints and position analysis. If you think
a sacrifice works, set up the position and let Gaia defend it. Afterwards, open
**Analyse** to see which replies it considered.

## Vintage · Classic chess computers

Remember waiting for a Mephisto to make its move? Choose **Vintage** to play the
original programs on emulated hardware. Browse by manufacturer or playing strength,
pick a version and select one of the machine's original levels. The menu shows the
typical thinking time, time control or fixed search depth for each level.

[Explore the Vintage Collection](https://jromang.github.io/femtochess/vintage/) to compare
machines, browse their history, filter by Elo and check the SHA-256 of each required file.

There are **503 opponents** to explore, counting different program versions.
Alan Turing and David Champernowne's *Turochamp* (1948) and Peter Jennings's
*MicroChess* (1976) come built in. With your own ROMs you can play **501 more**,
including the Mephisto MM V, Fidelity Chess Challenger, Novag Super Constellation
and machines from SciSys and Saitek. Star your favourites to find them again.

**To respect the copyrights of the original authors and publishers, FemtoChess
does not distribute vintage ROMs.** Use the [installer](https://github.com/jromang/femtochess/blob/main/tools/installer/README.md#the-users-roms)
to import your own copies of ROMs you have permission to use.

### Can a microcontroller keep up with a vintage chess computer?

One of the hardest parts of FemtoChess has been getting the timing right. If a
machine spends 30 seconds looking for a move, I want you to wait 30 seconds too.
In that time the ESP32-P4 has to run the original program, keep its timers and
interrupts in sync and reproduce the electronics that scan the board and drive
the display. The Fidelity Elite Avant Garde V5 even has **two Motorola 68000s**
that need to stay in step.

For many machines, interpreting the original instructions one at a time is fast
enough. For the more demanding ones, FemtoChess uses **just-in-time compilation
(JIT)**. As the game runs, it translates blocks of the original program into
native RISC-V code and caches them. When the chess program returns to the same
search loop thousands of times, the P4 can jump straight from one translated
block to the next.

How close are we? In the [23 December 2026 test on a physical CoreP4X](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/README.md#vintage),
**all 492 ROM profiles** kept pace with the original machines while searching
for a reply to both 1.Na3 and 1.g4. All 984 replies matched the reference moves.
Even counting startup and move entry, 490 profiles kept pace at every stage.
Genius v4.00 at 66 MHz and MM IV TurboKit fell slightly behind at startup.

On 27 December, the CoreP4X ran [nine more profiles](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/p4-364-repeat.csv)
on the same two openings. The slowest search was Almeria 16 Bit v0.121
after 1.Na3, at 1.76×. Across [nine continuous games](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/p4-364-games.csv),
the slowest of 57 replies ran at 1.74×.

The [four Almeria profiles and four motorised machines](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/additions364.md)
also exceeded 1.2× during startup and move entry. The [Tasc ChessMachine DR](https://github.com/jromang/femtochess/blob/main/tools/vintage/chessmachine.md#corep4x-results)
spent most of its startup time compiling ARM code. At depth 3, The King 2.2
searched at **4.24× after 1.Na3** and **4.35× after 1.g4**. Including startup
and move entry, the first replies took 455 ms and 476 ms respectively.

For example, after **1.Na3** the P4 took **3.78 seconds** to emulate 7.70 seconds
of the [Fidelity V5](https://jromang.github.io/femtochess/vintage/#feagv5) thinking.
The [catalogue](https://jromang.github.io/femtochess/vintage/) shows both searches
for each machine. These opening moves tell us little about the speed of a full game.
