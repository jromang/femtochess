### 0.2.4

**Solve puzzles on your board, and replay your games.**

- [Download for Windows x64](https://github.com/jromang/femtochess/releases/download/v{{version}}/FemtoChess-Windows-x64.zip)
- [Download for macOS (Apple silicon and Intel)](https://github.com/jromang/femtochess/releases/download/v{{version}}/FemtoChess-macOS-universal.zip)

**Puzzles.** 399,729 Lichess puzzles, offline, by theme and level, with a rating of your own.
Set up the position, find the move and play it on the board, then play the reply FemtoChess
shows. The next puzzle is chosen close to the pieces already standing there, so there is less to
set up. On the CoreP4X the puzzles are a new 17 MB file for the microSD card: tick **Puzzles**
in **Settings › Updates**, or add it with the web installer. The desktop simulator includes them.

**Games.** The new tile on Home lists the games saved on the card and the PGN files you copy into
its `games/` folder. Step through a game with the tutor's comments, replay it on the board move
by move, take over from any position, or ask Gaia about it without touching the pieces.

**Boards.**

- A DGT board that shows up as a plain FTDI adapter is now detected automatically.
- **Saitek OSA Link:** choose the speed set on the board (1200, 2400, 4800 or 9600 baud), and
  play Black on the Renaissance. Still experimental.

**CoreP4X.** The microSD card is read at 40 MHz when the card allows it, for faster loading, and
at 20 MHz if a check at startup finds any error. This was tested in Espressif's emulator, **not
yet on a physical board**: if you see card errors, please
[tell us](https://github.com/jromang/femtochess/issues/48). The startup screen now shows the
firmware's version.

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
