# Optional vintage cartridges

Install your own machine and cartridge ROMs with the [SD installer](../installer/README.md).
It identifies chips by their hashes, even inside nested ZIPs, and writes complete
sets to `engines/retro/<set>.zip`. Restart the board after changing the card.

Choose **New game → Vintage** and select a machine. If at least one compatible
cartridge verifies, a button appears below the level. Tap it to cycle through the
installed cartridges and **No module**. Start the game to save the selection.
Changing machines restores the new machine's default. An absent or damaged
cartridge leaves the base program playable.

The `[game]` setting `vintage_module` accepts `none`, a set name from the table,
or `auto` (the default for older settings). Automatic loading applies to the
HG 440 on MM IV and the HG 550 on MM V only. Other machines start with an empty
slot until you choose a cartridge. The machine runs its own code to read the
cartridge. The effect depends on the position, program revision and level.

| Machine | Cartridge sets | Purpose |
| --- | --- | --- |
| Mephisto MM I, II, IV, V | `hg170`, `hg240`, `hg440`, `hg550` respectively | Opening libraries |
| Conchess standard, Amsterdam | `l`, `l16` respectively | Opening libraries |
| Saitek TurboStar 432, Maestro A | `kso`, `ksoa` | Kasparov Selected Openings |
| Saitek Stratos, Turbo King | `egr`, `egra`, `egr2`, `egr2a` | Endgame ROM I or II |
| Saitek Maestro B, Analyst B | `egr`, `egra` | Endgame ROM I |
| Saitek Corona, Simultano, Maestro C/D, Analyst C/D | `egr2`, `egr2a` | Endgame ROM II |
| Chess-Master Diamond | `pm10`, `pm11` | Openings or endings |
| Mephisto Super Mondial II | `college` | College ROM in the original slot |
| Fidelity Mini Sensory II (MCS-48) | `cbo` | Challenger Book Openings |
| Fidelity Sensory 9 and 12, Prestige, Elite A/S and 65C02 Avant Garde | `cb9`, `cb16`, `cb16a`, `dvc` | Book Openings 1 and 2, Sicilian Variation |
| Fidelity Sensory 9 and 12 | `eoa`, `eob`, `eoc`, `eod`, `eoe` | Chess Encyclopedia A–E |

[The compatibility list](../../crates/retro/src/cartridge.rs) covers individual
revisions. Older EGR I archives named `egr1` and `egr1a` contain the same chips
as `egr` and `egra`. The Z8 version of Challenger Book Openings is already a
separate opponent. Several Encyclopedia volumes stop responding on the Elite
family, so only the Sensory machines offer them.

The selector configures one slot before startup. It does not swap cartridges
during play, provide a College lessons screen or emulate the Novag printer.
The Great Game Machine cartridges that require a live changeover are separate
from these options.

## Checking a local collection

Run from the repository root with your installed archives in `rom/`.

```sh
FEMTOCHESS_ROMS="$PWD/rom" cargo test -p femtochess-retro --features m68k-jit --test cartridges -- --nocapture
```

The test skips missing archives. With a full collection it checks a legal reply
to 1.e4 for each offered combination. It also compares six openings with and
without a cartridge. For example, MM I switches from 1…c5 to 1…e5 with HG 170.
MM II answers 1.e4 e5 2.Nf3 with 2…Nf6 instead of 2…Nc6 with HG 240.
The bank tests in `osa.rs` and `stratos.rs` exercise endgame ROM addressing.
An opening reply alone cannot establish that a specific ending or lesson works.
