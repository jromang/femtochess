### 0.2.3

**The desktop simulator can now record a USB connection attempt.**

- [Download for Windows x64](https://github.com/jromang/femtochess/releases/download/v{{version}}/FemtoChess-Windows-x64.zip)
- [Download for macOS (Apple silicon and Intel)](https://github.com/jromang/femtochess/releases/download/v{{version}}/FemtoChess-macOS-universal.zip)

If your chessboard does not connect, try the following steps.

1. Extract the ZIP, open FemtoChess and select the port for your chessboard.
2. Check **Log USB traffic**, click **Connect USB board** and wait at least 20 seconds.
3. Quit and reopen FemtoChess, then click **Open logs folder**. Review the newest
   `FemtoChess-*.log` before sharing it. Only share that file.

The simulator keeps five local logs of up to 2 MiB each. Normal logs show connection
events, serial settings and errors. Optional USB tracing includes bytes exchanged with
the selected board, which can include moves and device identifiers. It is off by default.
Nothing is uploaded automatically.

Saitek OSA Link support remains experimental. These logs help diagnose connection
failures on physical boards. Selecting **Saitek OSA** manually uses 1200 baud.

The packages have no publisher signature or Apple notarization. Your system may warn
you or block launch. You can also choose **Play on the virtual board** to play offline.

This release includes CoreP4X optimizations for the Fidelity V11 and Tasc R40.
The [vintage catalogue](https://jromang.github.io/femtochess/vintage/) now includes
machine histories in six languages. Vintage ROMs are supplied by the user.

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
