### 0.2.5

**Learn your openings on the board, hurry the engine, and switch sides.**

- [Download for Windows x64](https://github.com/jromang/femtochess/releases/download/v{{version}}/FemtoChess-Windows-x64.zip)
- [Download for macOS (Apple silicon and Intel)](https://github.com/jromang/femtochess/releases/download/v{{version}}/FemtoChess-macOS-universal.zip)

**Openings.** A new tile on Home asks you for your own repertoire, line by line. Copy a PGN file
with its variations (an exported Lichess study, for example) into a `repertoires/` folder on the
microSD card, or train with one of the opening books. FemtoChess plays the other side. The lines
you miss come back first, and the next one starts where it leaves the line you just played, so
there is little to set up. You can also have the moves shown to learn them, and play on against
the engine from a line's end.

**Move now, and switch sides.** While your opponent thinks, **Move now** makes it play the best
move it has found. In the game's new **…** menu, **Switch sides** gives it your side and you the
other; the pieces stay where they are. Both work with Gaia, with Maia and with most vintage
programs: we played all 492 on their ROMs, 380 of them switch sides and 294 move at once. The
others do not show the buttons. **Set up a position** is in the same menu now.

**CoreP4X.** The first screen comes in about 7.5 seconds, instead of 22.

**Saitek OSA Link** (still experimental). Captures and castling no longer wait several seconds on
the Renaissance, and a draw it declares ends the game.

This version starts on a physical CoreP4X. The openings and the new buttons were tested in the
simulator, **not yet with a chessboard on the CoreP4X**: please
[tell us](https://github.com/jromang/femtochess/issues) if something goes wrong.

The desktop packages have no publisher signature or Apple notarization. Your system may warn
you or block launch. Vintage ROMs are supplied by the user.

**CoreP4X** · [Install in Chrome or Edge](https://jromang.github.io/femtochess/) · [Source at {{short}}](https://github.com/jromang/femtochess/tree/{{commit}})

Use **Settings › Updates** on 0.2.1 or later. The board still loads networks, books and
voices from its microSD card. The simulator downloads are for computers only.
The USB installer writes the full image and can erase settings. Never flash the
versioned OTA application at address zero.

## Signed update

`latest.json` is FemtoChess's card manifest (schema 2): the `release`; the `firmware` (its board,
version, URL, size and SHA-256); and the `items` of the card, each file with its path on the card,
URL, size and SHA-256. `latest.json.sig` is the Ed25519 signature, 64 raw bytes, of
`latest.json`'s exact bytes.

The release key, Ed25519, public half (hexadecimal):

```
{{public_key}}
```

FemtoChess's own tool checks a release as the boards do, with that key:
`femtochess-pack verify latest.json` (`sim/src/bin/pack.rs` in the repository).

## Files

Release {{version}}, built on {{date}} from commit `{{short}}` of FemtoChess
(`{{commit}}`) using the CoreP4X build and GitHub Actions.
The signed manifest points to this application image:
`{{firmware_url}}`.

{{files}}

## Licence and source

FemtoChess is free software under the GNU General Public License, version 3 or later, like
PicoChess. The firmware includes FemtoChess's port of Maia-3, which follows its reference
implementation, CSSLab's [maia3](https://github.com/CSSLab/maia3), under the GNU Affero General
Public License 3.0 or later: the image is therefore distributed under the AGPL's terms as a
whole, as section 13 of both licences allows. Its source is FemtoChess's repository,
[github.com/jromang/femtochess](https://github.com/jromang/femtochess), at commit `{{commit}}`.

The firmware is built on Espressif's ESP-IDF and components (Apache-2.0), draws its screens with
Slint (GPL-3.0), plays with Maia-3 (CSSLab, University of Toronto) and Gaia
([gaiachess](https://github.com/jromang/gaiachess), GPL-3.0), runs M5Stack's drivers for the
CoreP4X (MIT, Apache-2.0), reads the e-boards' protocols ported from
[PicoChess](https://github.com/JohanSjoblom/picochess) (GPL-3.0), and emulates the vintage chess
computers after MAME's drivers (BSD-3-Clause). Each keeps its own terms; the repository's README
lists them all.
