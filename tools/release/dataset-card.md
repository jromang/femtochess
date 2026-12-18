---
license: agpl-3.0
pretty_name: FemtoChess releases
tags:
  - chess
  - firmware
  - esp32-p4
---

# FemtoChess releases

The signed releases of [FemtoChess](https://github.com/jromang/femtochess), a chess computer for
electronic chessboards built on an ESP32-P4 microcontroller (an M5Stack CoreP4X with its
Stamp-AddOn C6 radio module): each release's firmware and the manifest that FemtoChess's boards
read to update themselves over Wi-Fi. FemtoChess is in early development.

## How a board uses it

- **It looks** for a release once a day with Wi-Fi up, never during a game, and when asked
  (Settings › Updates): it reads `latest.json` and `latest.json.sig` from
  `https://huggingface.co/datasets/jromanghf/femtochess-releases/resolve/main/`.
- **It checks** the signature with the release key compiled into its firmware, and compares the
  manifest with the record of what its SD card holds (`femtochess/pack.json`, written by the web
  installer). It offers a newer firmware for its board, the changed files of the items its card
  has, and new items to choose; it never touches the player's ROMs, endgame tables, games or
  settings.
- **With the player's yes**, it downloads each file to its card, checks its size and SHA-256, and
  only then puts it in place, the card's record last. The firmware goes to `update/femtochess.bin`
  with the manifest and its signature beside it.
- **At the next start** the board checks the image again (the signature, its SHA-256, that its
  bootloader would start it), writes it over its application from memory, restarts and says it
  was updated. If a new firmware fails to start three times in a row, the board puts the previous
  one back. A power cut while it writes (about a minute) leaves the board to be reflashed over
  USB with the web installer.

The card's files are not here: each comes from its own source, pinned to a commit with its
SHA-256 (Maia-3's weights, Gaia's network, the opening books, the opening tree, the voices on
[jromanghf](https://huggingface.co/jromanghf)'s repositories; the opening names from
[lichess-org/chess-openings](https://github.com/lichess-org/chess-openings)), the same as the web
installer's.

## The manifest and its signature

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

A firmware's image is named by its version and never replaced; `latest.json` and its signature
are replaced by each release. The image is the application alone, as the board's single
application partition holds it, not an image to flash from address 0: a board is first installed
with FemtoChess's web installer.

## Releases

### 0.2.0

The first release published here. It brings the updates themselves: Settings › Updates, the
download of the firmware and of the card's changed files, the install at the next start and the
rescue. Boards installed earlier with the web installer run 0.1.0, whose HTTPS client cannot read
this dataset (it refused Hugging Face's redirects to a path, which 0.2.0 follows): install 0.2.0
once over USB with the web installer; the releases after it come over Wi-Fi.

Its card content is the web installer's: Maia-3 5M in int8, Gaia's network GaiaNet P4-B n800,
PicoChess's opening books, the opening tree of 13.5 million Lichess games, the opening names, and
the voices in English, French and German (Dutch, Spanish, Italian and Maia-3 in float32 to
choose).

## Files

Release {{version}}, built on {{date}} from commit `{{short}}` of FemtoChess
(`{{commit}}`) by `tools/release.sh`; its firmware's URL:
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
