### 0.2.8

**Tabutronic Bauerino USB support on desktop and new analysis and training tools in FemtoChess Web.**

- [Download for Windows x64](https://github.com/jromang/femtochess/releases/download/v{{version}}/FemtoChess-Windows-x64.zip)
- [Download for macOS (Apple silicon and Intel)](https://github.com/jromang/femtochess/releases/download/v{{version}}/FemtoChess-macOS-universal.zip)

**Tabutronic Bauerino.** The desktop simulator now recognises the board’s USB
reports and follows moves from the occupied squares. On the Bauerino, select
**Settings › Board › Input › v1**, open **eBoard** and disconnect any Bluetooth
app. In FemtoChess, choose the board’s port and leave **Automatic** selected.
**Certabo** also works with this port. Wait for the starting position before
moving. This release uses classic v1 lights. eBoard Pro requires v2.

Thanks to Eric (Tibono2) for the four USB logs. In both recordings with board data,
the simulator now recognises 1. e4 and Turochamp responds 1… e6. We still need a test
on the physical board to confirm the USB connection and lights.

**FemtoChess Web.** Explore variations while a local game is paused. Review
a finished game with an evaluation graph, save turning points as exercises
and practise missed moves on screen or on a physical board. Open **Games › Results**
to compare results by player, opponent or opening and follow rating and puzzle progress.
[Read the Web guide](https://github.com/jromang/femtochess/blob/v{{version}}/crates/web/README.md).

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
`release-tool verify latest.json` (`crates/release-tool` in the repository).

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
computers after MAME's drivers (BSD-3-Clause). Each keeps its own terms; the repository's
[THIRD_PARTY.md](https://github.com/jromang/femtochess/blob/{{commit}}/THIRD_PARTY.md) lists them all.
