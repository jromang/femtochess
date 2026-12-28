# Web installer

Open the [web installer](https://jromang.github.io/femtochess/) in Chrome or Edge on a computer.

1. **Firmware.** [ESP Web Tools](https://esphome.github.io/esp-web-tools/) (esptool-js over
   WebSerial) writes one image from address 0 through the CoreP4X's USB-C debug port: ESP-IDF's
   bootloader, the partition table at 0x9000 and the application in its first slot. The P4 boots
   from its own flash, not from the card, so this is done once; later updates come from the card
   or over Ethernet or Wi-Fi.
2. **SD card.** Use a FAT32 or exFAT microSD card in the computer's reader. The installer
   keeps the existing file system. The page downloads each file from its own source at a pinned version, checks its
   SHA-256 against `sd-pack.json`, and writes it to the folder the user picks (the File System
   Access API), keeping files that are already right. Other browsers get the same files as a ZIP
   to unpack at the card's root.

   Last, once every file is there, the page writes the card's record, `femtochess/pack.json`: the
   manifest it filled the card from, with `"installed": [item ids]`. FemtoChess's updates compare
   it with a new release (`crates/sdpack`). When the card already has one, the items it lists are
   brought up to date with the chosen ones and kept in `installed`, each from the newer of the two
   manifests (a release's is newer than none), which the record keeps: a card updated by
   FemtoChess is never set back by an older page. A ZIP carries the record of its own items, which
   replaces the card's when it is unpacked.

| On the card | From |
|---|---|
| `engines/maia3/maia3-5m-int8.safetensors` | [jromanghf/femtochess-maia3](https://huggingface.co/jromanghf/femtochess-maia3): CSSLab's Maia-3 5M in 8-bit integers, the board's (its PIE computes it, #155), made by `femtochess-maia3 quantize` (`crates/maia3/README.md`) |
| `engines/maia3/maia3-5m.safetensors`, off by default | the same repository: Maia-3 5M in 32-bit floats, converted by `tools/maia3/convert.py`; the simulator's and the reference's (the board, without the int8 file, quantizes it while it reads it) |
| `engines/gaia/gaianet-p4b-n3200.bin` | [jromanghf/femtochess-gaia](https://huggingface.co/jromanghf/femtochess-gaia): Gaia's network, gaiachess's GaiaNet P4-B, the one sized for the board, which `crates/gaia` reads on the board as in the simulator (the strong opponent, the analysis, the hints) |
| `books/openings.tsv` | [lichess-org/chess-openings](https://github.com/lichess-org/chess-openings), `a.tsv`…`e.tsv` joined under one header (`joinTsv`) |
| `books/engine/*.bin`, `books.ini` | [jromanghf/femtochess-books](https://huggingface.co/datasets/jromanghf/femtochess-books): PicoChess's 40 books and its empty no-book file, from its release v4.2.0 (a web page cannot fetch a GitHub release asset) |
| `books/tree/lichess.otree` | [jromanghf/femtochess-opening-tree](https://huggingface.co/datasets/jromanghf/femtochess-opening-tree): the opening tree of 13.5 million Lichess games (September 2025, CC0), built by `tools/otree/parquet_to_pgn.py` and `femtochess-otree` |
| `puzzles/lichess.puzzles` | [jromanghf/femtochess-puzzles](https://huggingface.co/datasets/jromanghf/femtochess-puzzles): 399,729 puzzles of the Lichess puzzle database (1 December 2026, CC0), chosen by `femtochess-puzzles` |
| `voices/<language>-<voice>.{opus,json}` | [jromanghf/femtochess-voices](https://huggingface.co/datasets/jromanghf/femtochess-voices): PicoChess's voices (`talker/voices/`), recorded by its contributors, made into packs by `tools/voices/convert.py`; English, French and German by default, Dutch, Spanish and Italian to choose |
| `voice-commands/<language>.bin` | [jromanghf/femtochess-voice-commands](https://huggingface.co/jromanghf/femtochess-voice-commands): the networks that understand the moves and orders said aloud, trained by `tools/voice-commands/train.py` |

[`provenance.toml`](provenance.toml) says how each item was made: the command and its inputs, or what
was not recorded. A new version of an item needs a new record (`test_provenance.py`).

About 186 MB in all (160 MB by default), 84 MB of them books, 40 MB the opening tree, 17 MB the
puzzles, 13 MB the
voices, 5.4 MB Maia in int8, 3.2 MB Gaia's network, 2.5 MB the voice commands and 21 MB Maia in f32 (off by default).

## Use it

For a local build, run these commands from the repository root.

```sh
tools/installer/build-firmware.sh                  # builds boards/corep4x, writes firmware/
python3 -m http.server 8642 -d tools/installer     # then http://localhost:8642
```

WebSerial needs a secure page: `localhost` or HTTPS. Without
`firmware/` (it is not in git), the page offers only the card.

## Language and support

The page follows the browser’s preferred languages and falls back to English. Choose a language
from the menu to save an override in this browser. Select the first option to restore automatic
detection. The [Forum](https://femtochess.discourse.group/) opens in a separate tab.

The installer strings live in `i18n.js`. Tests check them against the board’s language list.
Changes to the page on `main` redeploy the interface with the latest stable USB image, SD and ROM
catalogues and signed OTA files. This workflow has no signing key.

## Releases

Publishing a stable [GitHub release](https://github.com/jromang/femtochess/releases)
deploys this page from the same tag. The browser reads `firmware/manifest.json` and
writes `femtochess-corep4x.bin`, including the bootloader, partition table and application.

From version 0.2.1, **Settings › Updates** reads the signed manifest from
[GitHub Pages](https://jromang.github.io/femtochess/updates/latest.json) and fetches the
versioned application from GitHub Releases. The SD files keep their original sources.
See [release instructions](../../docs/book/board/updates.md#releases-how-a-board-finds-them-how-one-is-made-58).

## The user's ROMs

The vintage machines' ROMs are not in the pack: the page finds them in a file or a folder the
user chooses (a folder's ROM-sized files and zips), or downloads a link they paste (when its site
lets a web page download it). It reads each file in slices, through zips within zips, keeps only the programs of [`roms.json`](roms.json) (size,
CRC-32, then SHA-256), and writes each as MAME's set `engines/retro/<set>.zip`, with the rest of
the card or in its ZIP. Local files are scanned on the computer and never shared. `crates/retro`'s `rom::KNOWN` is the same
table (a test checks it), and `femtochess-roms` does the same from the command line.

### Download a file over HTTPS or IPFS

Paste a direct HTTPS URL into the same field as a magnet. The host must allow browser
downloads from the installer's origin (CORS). For IPFS, paste a bare file CID (`Qm…`
or `bafy…`, for example), `ipfs://CID/archive.zip` or `/ipfs/CID/archive.zip`.
Include the file path when the CID refers to a directory. A regular HTTPS gateway URL
uses the ordinary HTTPS downloader. Use the CID form for IPFS block verification.

On an IPFS download, the page loads [Helia Verified Fetch](https://github.com/ipfs/helia-verified-fetch)
from this site. It can contact both Pinata and Filebase over HTTPS. Both gateways can
see the reader's IP address and requested block identifiers. The browser verifies the
blocks against the supplied CID and does not discover peers, seed or pin files.
The publisher must keep the content available. A CID alone cannot establish authorship.
If the gateways are unavailable or rate-limited, choose a local copy.

All remote downloads have a 2 GiB limit and support cancellation. Progress shows the
bytes received and speed, plus a percentage when the size is known. Every source goes
through the same ROM checks before any files can be included on the card.

### Import a ZIP with WebTorrent

Paste a magnet in the ROM link field and click **Download via P2P**. Only use trusted links
for files you can redistribute. Peers and trackers can see your IP address, and other peers
can receive pieces of the ZIP during the transfer. The browser loads
[WebTorrent](https://webtorrent.io/) from this site only after the click. Cancel stops the
transfer. The client also closes on success, error or 90 seconds without progress.

To share an archive:

1. Create a BitTorrent v1 torrent for one nonempty ZIP of at most 2 GiB. Put any nested sets
   inside that ZIP. Include at least one secure WebSocket tracker (`wss://`).
2. Keep the ZIP available from a WebRTC-capable peer using the same tracker. A working
   desktop torrent download alone does not establish browser compatibility. Test with a
   small synthetic ZIP from a separate network first.
3. Copy the magnet including its `tr` parameters. Only the v1 info hash and secure WebSocket
   trackers are used. You can also generate a link from the installer page in JavaScript:

   ```js
   const link = location.href.split("#")[0] + "#magnet=" + encodeURIComponent(magnet);
   ```

Opening that link fills the field and removes the fragment from the address bar. It does
not start the transfer. If no peers connect, check the tracker and WebRTC support or use
a separate client and choose the downloaded ZIP. The same ROM checks apply to all inputs.

## Libraries and content security policy

The page gets the serial port and the card's files, so the site serves the libraries it runs:
[`vendor/`](vendor) holds the browser builds of ESP Web Tools, WebTorrent and Helia as npm publishes
them, with their licences. [`vendor/vendor.json`](vendor/vendor.json) gives each one's version, source and
licence, and the SHA-256 of every file. WebTorrent and Helia load when a link needs them.

The policy in the head of `index.html`, `vintage/index.html` and `voice/index.html` refuses any other
script. The inline script of `index.html` is allowed by its hash: when it changes, the failing test
prints the new one.

To update a library, compare its npm tarball with `dist.integrity` (`npm view <name>@<version> dist`),
replace the files and their entries in the manifest, collect the licences of what it bundles in
`THIRD-PARTY.txt`, then check them against npm:

```sh
FEMTOCHESS_ONLINE=1 node --test tools/installer/integrity.test.mjs
```

`test.mjs` runs these checks without the network, and checks that both publishing workflows copy
every file the pages load.

## Change the pack

Pin the new version's URL in `sd-pack.json` with its size and SHA-256 (`sha256sum`), then check
every small file against its source:

```sh
node --test tools/installer/test.mjs                       # the page's functions
FEMTOCHESS_ONLINE=1 node --test tools/installer/test.mjs   # and the pack's small files
cargo test -p femtochess-sdpack                            # read as the boards read it
```

Item ids are never renamed: a card's record names its items by them. No file goes in the folders
updates never touch (`config/`, `games/`, `repertoires/`, `tablebases/`, `engines/retro/`, and the
updater's `femtochess/` and `update/`). A release's signed manifest, `latest.json`, is made from this file
and the firmware's image by `release-tool release` (`crates/release-tool`).

## Vintage Collection

The [collection](https://jromang.github.io/femtochess/vintage/) uses the same release tag
as the installer for programs, names, descriptions, hashes, archive aliases and cartridges,
which it reads from the [manifest](../../catalogue/machines.toml) (from the sources of a release made
before it, see `vintage/before_manifest.py`). The page also lists IDs added on `main` since
that tag, marked **In development**. These profiles have no installation link. The release
filter separates them from the stable machines, and the cartridge filter lists compatible
machines for each module. The installer's own `roms.json` still comes from the tag.
The language picker follows the firmware language list. A `?lang=fr` link takes priority
over the saved installer preference and browser languages. Choosing a language in the
picker saves it for both pages.

Each file in `vintage/locales/` contains interface text and machine histories for one
language. Each line in `vintage/history.txt` groups models that share a history.
Use the first ID on that line as the translation key in each locale file.
A profile-specific entry overrides its family entry. Sources include the machine descriptions
in [the emulator](../../crates/retro/src) and the [Computer History Museum](https://www.computerhistory.org/chess/early-microcomputer-chess/).
The browser displays remote Wikimedia Commons thumbnails with credits from
`vintage/photos.json`. The output contains no ROMs or local photographs.

The [23 December 2026 survey](../vintage/rv32/corep4x/README.md#vintage) supplies both
opening searches for the original 494 profiles. The [27 December measurements](../vintage/rv32/corep4x/p4-364-repeat.csv)
cover nine more, including the Tasc ChessMachine DR. The catalogue divides emulated search time by
wall time before rounding for display. Turochamp has no reference processor clock,
so its profile gives the elapsed call times in milliseconds. The build copies the
two CSV files to `vintage/measurements.csv` and `vintage/additional.csv` for download.

To preview from the repository root, run

```sh
python3 tools/installer/vintage/test_catalogue.py
python3 tools/installer/vintage/build.py --tag "$(gh release view --json tagName --jq .tagName)"
cp tools/installer/favicon.svg target/site/
python3 -m http.server 8000 --directory target/site
```

Open <http://localhost:8000/vintage/>. Append `?lang=fr#mm4` for the French MM IV profile.
