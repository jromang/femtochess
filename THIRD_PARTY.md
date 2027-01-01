# Third-party code and data

FemtoChess's own code is under the GNU GPL, version 3 or later. The programs that include Maia-3 are
handed out under the AGPL as a whole (see the [README](README.md#license)). This file records what comes from elsewhere: where from, at which
revision, under which licence, and what was changed.

- [LICENSES/](LICENSES) holds the text of every licence that applies to a file of this repository,
  and [REUSE.toml](REUSE.toml) says which files each one covers.
  `uvx --from reuse==6.3.0 reuse lint` checks that no file is left out.
- Two sources have a record of their own: [crates/retro/UPSTREAM.md](crates/retro/UPSTREAM.md) (the
  vintage machines) and [crates/m68k/UPSTREAM.md](crates/m68k/UPSTREAM.md) (the 68000 family).
- **Bringing something in** adds its entry here and its licence's text, in the same commit.

"Current on" a date means that the revision used was not recorded: the one given is the source's
last commit on the day the work was committed here.

## In this repository

### Opening practice

The English keys in [the opening catalogues](crates/i18n/locales/openings) are the family names
in [Lichess chess-openings, 48a8c0e7](https://github.com/lichess-org/chess-openings/tree/48a8c0e733facfdc9a3723fe882e51ec28014074)
(CC0-1.0). The generic prefix `Formation` is omitted so that each of those positions keeps its full name.

The other catalogues use names from [Lucas Chess, b3ab7678](https://github.com/lukasmonk/lucaschessR2/tree/b3ab7678077d6433e45d85f55acac2102e13e82e/Resources/Locale)
(`lcopenings.mo`, GPL-2.0-or-later, used under GPL-3.0-or-later) and selected entries from
[PyChess, c3efe1b9](https://github.com/pychess/pychess/tree/c3efe1b92c524175de4bb33754c8f9a156e58972/lang)
(`eco.pgn`, GPL-3.0-or-later). Comments identify the PyChess entries and the Lucas Chess entries
whose names differ beyond spelling or possessives. Where a translation includes a variation,
alternative names or an explanation, the display can use just the relevant name, capitalised.
Missing translations keep the English family name.

### The vintage machines

| What | From, and revision | Licence and holders | Changes |
|---|---|---|---|
| The processor cores, chips and machines (`crates/retro-cpu`, `crates/retro-devices`, `crates/retro`) | [MAME](https://github.com/mamedev/mame): [a revision for each file](crates/retro/UPSTREAM.md) | BSD-3-Clause; the holders are named in each file's header | Written in Rust. [What is adapted and what is independent](crates/retro/UPSTREAM.md#port-or-independent-work) |
| How the machines are played (`crates/retro`: `follow`, `keypad`, `pressure`, `sensors` and the machines) | [sronco/mame-chessengine](https://github.com/sronco/mame-chessengine), `62881975`, current on 14 December 2026 | BSD-3-Clause, Sandro Ronco | Written in Rust from its Lua interfaces |
| The machines' levels and Elo ratings (`catalogue/levels.toml`, `catalogue/machines.toml`) | [RandyR99/mame_for_picochess](https://github.com/RandyR99/mame_for_picochess), `retro.ini`, `e0c57ef6`, current on 14 December 2026 | GPL-3.0, RandyR99 | Kept as TOML; measured on the emulator instead where a comment says so |
| The 68000 family (`crates/m68k`) | [rc-m68k](https://github.com/elpapimango/retroclawd-core) 0.4.2, `086d36c9` | GPL-3.0-or-later, Mattias Holmertz | [Every divergence](crates/m68k/UPSTREAM.md) |
| Turochamp (`crates/retro/src/turochamp.rs`) | [mdoege/PyTuroChamp](https://github.com/mdoege/PyTuroChamp), `8a605e3f` | Public domain, by its README | Port to Rust |
| MicroChess (`crates/retro/src/microchess/microchess.h65`) | [benlo.com](https://benlo.com/microchess/), through [gbraad/Microchess](https://github.com/gbraad/Microchess), `68abb085` | MIT, Copyright 1976 Peter Jennings, by the [author's statement](crates/retro/src/microchess/LICENSE) | None |

### The engines

| What | From, and revision | Licence and holders | Changes |
|---|---|---|---|
| Maia-3's network and move encoding (`crates/maia3`) | [CSSLab/maia3](https://github.com/CSSLab/maia3), `1e13597c42d4858b7cfd7cfdae01e297263364b2` | AGPL-3.0, CSSLab, University of Toronto ([LICENSE](crates/maia3/LICENSE)) | Port to Rust, then an int8 version |
| Its golden data (`tools/maia3/golden/*.jsonl.gz`) | The output of that code with the published weights, by `tools/maia3/golden.py` | No terms are stated for the model's output; kept here under the crate's AGPL-3.0-or-later | None: positions, moves and logits |

### The e-boards

The revisions are those current on 16 December 2026, but for the Pegasus, 12 December.

| What | From, and revision | Licence and holders | Changes |
|---|---|---|---|
| The Certabo, ChessLink and Chessnut protocols (`crates/eboard-proto`), the move debouncer and the occupancy-only boards' game (`crates/eboard-reader`: `debounce`, `sentio`) | [PicoChess](https://github.com/JohanSjoblom/picochess), `eboard/`, `827653a1` | GPL-3.0-or-later, PicoChess's authors | Ported to Rust. Each file names the Python files it follows |
| The ChessLink protocol, through PicoChess | [domschl/python-mchess](https://github.com/domschl/python-mchess), `74ccfd40`; its `magic-board.md`, by Dave Woodfield, was read too | MIT, Copyright 2018 Dominik Schlösser | As above |
| The recordings of Certabo and Chessnut boards in the tests (`certabo/recordings.rs`, `chessnut.rs`) | PicoChess, `tests/test_certabo_parser.py`, `tests/test_certabo_rgb_led_command_translator.py`, `tests/test_chessnut_parser.py`, `827653a1` | GPL-3.0-or-later, PicoChess's authors | None |
| The Chessnut transport, piece codes, lights and USB IDs (`chessnut.rs`, `crates/platform/src/usb.rs`) | [chessnutech/EasyLinkSDK](https://github.com/chessnutech/EasyLinkSDK), `4554d17b` | MIT, Chessnut | Values checked or taken, no code |
| The Chessnut boards' Bluetooth names and characteristics | [chessnutech/Chessnut_eBoards](https://github.com/chessnutech/Chessnut_eBoards), `eb2a1da1` | The maker's documentation, no licence stated | Values taken |
| The ChessLink's USB IDs and serial settings (`usb.rs`) | [gkalab/cer2nut](https://github.com/gkalab/cer2nut), `80ce6c8c`; HIARCS's ChessLink driver page | GPL-3.0; none stated | Values taken |
| The Pegasus's Bluetooth protocol (`pegasus.rs`) | [DGTCentaurMods](https://dgtcentaurmods.github.io/pegasus-protocol), `accefe23`, and its emulator `game/pegasus.py`, `37ca9c25` | GPL-3.0 | Written from their description |

### The CoreP4X (`boards/corep4x`)

M5Stack's factory firmware is
[M5CoreP4X-UserDemo](https://github.com/m5stack/M5CoreP4X-UserDemo) at
`2bd4c4435ccb2d9deebe5783bf3b4fb3aed80923`. The files marked *none* were compared with their source
on 25 December 2026 and are the same. [The board's notes](docs/book/board/drivers.md#sources) say how
each is used.

| What | From, and revision | Licence and holders | Changes |
|---|---|---|---|
| Power management chip (`components/m5stack_chips/M5PM1`) | [m5stack/M5PM1](https://github.com/m5stack/M5PM1) 1.0.7, `315d2899c863ae34b59197392b9f4c59490751ef` | MIT, M5Stack Technology CO LTD | None. `i2c_timeouts.h` changes its time-outs from outside |
| I/O expander (`components/m5stack_chips/M5IOE1`) | [m5stack/M5IOE1](https://github.com/m5stack/M5IOE1) 1.0.9, `8401119bf171cb8f906fbe22e7490989077bbee8` | MIT, M5Stack Technology CO LTD | As above |
| I2C bus tools (`components/m5stack_tools/otool_i2c_bus`) | The factory firmware, `components/otool_esp_component` | MIT, exia | None |
| Clock (`components/m5stack_tools/otool_ic_rx8130`) | The same | MIT, ESP-IDF Community | None |
| LCD (`components/m5stack_display/esp_lcd_st7102`) | The factory firmware, `components/m5_corep4_component/third_party_component` | Apache-2.0, Espressif Systems (Shanghai) CO LTD | None |
| Touch panel (`components/m5stack_display/esp_lcd_touch_cst3xx`) | The same | Apache-2.0, Espressif Systems (Shanghai) CO LTD, Waveshare | Transfers checked and failures reported (`cst3xx_io.h`, new); the chip's firmware updater left out |
| The bring-up and set-up sequences (`src/board.rs`; `shim.c` of `femtochess_display`, `femtochess_audio`, `femtochess_net` and `femtochess_usb`) | The factory firmware: `main/`, `m5_corep4_component`, `otool_audio` | MIT, M5Stack Technology CO LTD; exia (audio) | Written for FemtoChess after its order, pins, delays and values |
| Opening a serial device (`femtochess_usb/shim.c`) | ESP-IDF v6.1's CDC host example, `example_cdc_open()` | Apache-2.0, Espressif | Written after it |
| Starting Bluetooth (`femtochess_ble/shim.c`) | ESP-Hosted's example `host_nimble_bleprph_host_only_vhci`; PicoChess's `eboard/ble_transport.py`, `827653a1` | Apache-2.0, Espressif; GPL-3.0-or-later, PicoChess's authors | Written after them |
| The cache arbiter's workaround (`components/femtochess_cache`: `arbiter.c`, `arbiter.h`, `stall.S.inc`) | Espressif's [fourth draft](https://github.com/espressif/esp-idf/issues/19369#issuecomment-7470582230), `cache-arbiter-livelock-last-4` | Apache-2.0, Espressif Systems (Shanghai) CO LTD | Adapted to ESP-IDF 6.1.1, the L1 data arbiter only |
| The patches to ESP-IDF (`patches/*.patch`) | [ESP-IDF](https://github.com/espressif/esp-idf) 6.1.1; 0001 and 0002 after Espressif's fourth draft, as above; 0004 changes FatFs R0.16 | Apache-2.0, Espressif Systems (Shanghai) CO LTD; FatFs, ChaN (its own one-clause licence) | They are the changes: [patches/README.md](boards/corep4x/patches/README.md) |

### FemtoChess Web (`crates/web/assets`)

| What | From, and revision | Licence and holders | Changes |
|---|---|---|---|
| `chess.js` | [jhlywa/chess.js](https://github.com/jhlywa/chess.js) 1.4.0 | [BSD-2-Clause](crates/web/assets/chess.LICENSE), Jeff Hlywa | Bundled and minified; exports `Chess`, and the package's PGN parser as `parsePgn` |
| `hash.min.js` | [@noble/hashes](https://github.com/paulmillr/noble-hashes) 2.5.1 | [MIT](crates/web/assets/hash.LICENSE), Paul Miller | Bundled and minified, SHA-256 only |
| `simple.min.css` | [Simple.css](https://github.com/kevquirk/simple.css) 2.3.8 (npm `simpledotcss`) | [MIT](crates/web/assets/simple.LICENSE), Kev Quirk | None |
| `pieces.svg` | [Cburnett's pieces](https://commons.wikimedia.org/wiki/Category:SVG_chess_pieces), optimised by Lichess, through [RookStudio](https://github.com/jromang/rookstudio/tree/1523887bad7063195d2aa85d8bd71b29eb0b100c/gui/assets/pieces/cburnett) at `1523887b` | [BSD-3-Clause](crates/web/assets/pieces.LICENSE), Colin M.L. Burnett | The twelve drawings in one file, scaled to 96 %, centred, highlights white |

`tools/web/package-lock.json` pins the first three. `node tools/web/vendor.mjs` makes the files from the
packages, and `cargo xtask scripts` checks that they are what it makes. The licences' files are
served beside them.

### The fonts (`crates/ui/ui/fonts`)

`tools/fonts/subset.py` makes them: fixed weights, cut down to the characters that the screens show.

| What | From, and revision | Licence and holders |
|---|---|---|
| Noto Sans 2.015 (400, 600, 700) | [google/fonts](https://github.com/google/fonts), `97b86ff6f36da243cc5de16185f9e82eebec2970` | [OFL-1.1](crates/ui/ui/fonts/OFL.txt), The Noto Project Authors (`notofonts/latin-greek-cyrillic`) |
| Noto Sans Symbols 2 2.008 | The same | OFL-1.1, The Noto Project Authors (`notofonts/symbols`) |
| DejaVu Sans Mono 2.37 (400, 700) | [dejavu-fonts](https://github.com/dejavu-fonts/dejavu-fonts), release 2.37 | [Bitstream Vera's licence, and Arev's](crates/ui/ui/fonts/DejaVu-LICENSE.txt), Bitstream, Tavmjong Bah; DejaVu's changes are in the public domain |

### Pictures and sounds

| What | From | Licence |
|---|---|---|
| `docs/hardware/corep4x.jpg` | M5Stack's photograph of the CoreP4X | © M5Stack, used with its permission, which the owner of this project holds. The project's licences do not cover it |
| The icons of the screens (`crates/ui/ui/icons`) | Drawn for FemtoChess, says its owner. `bluetooth.svg` has the outline of [Lucide](https://github.com/lucide-icons/lucide)'s `bluetooth`, and `wifi.svg` the arcs of its `wifi`: Lucide's notice is kept for these two | GPL-3.0-or-later; ISC, Lucide Icons and Contributors |
| The photographs of the vintage machines on the website | Wikimedia Commons: [photos.json](tools/installer/vintage/photos.json) gives each one's author, licence and address. The site's build fetches them; none is in this repository | CC BY and CC BY-SA |

The sounds of the game are synthesised in code (`crates/audio`). No recording of a voice is in this
repository, nor used by its tests.

### Data in the tests

- `crates/m68k/tests/singlestep-expected.md` comes with rc-m68k. The test vectors it speaks of,
  [SingleStepTests](https://github.com/SingleStepTests/680x0), are fetched
  (`crates/xtask/test-data.toml` pins them).
- `crates/retro-cpu/tests/vectors/` is what MAME 0.289's processors do with made-up instructions, by
  `tools/vintage/conformance`. No byte of a ROM is in it.
- The other processors' suites and the programs that exercise them are fetched too: that file names
  each one's licence. None is in this repository.
- `crates/retro/tests/it/turochamp.tsv` is what PyTuroChamp plays, by `tools/turochamp/golden.py`.
- The e-boards' recordings and Maia-3's golden data are listed above.

## Fetched, not in this repository

| What | From | Where the revision is | Licence |
|---|---|---|---|
| The Rust crates, among them Slint (the screens, SixtyFPS GmbH, GPL-3.0) and Project Fluent's (the translations, Apache-2.0 OR MIT) | crates.io; Gaia from [jromang/gaiachess](https://github.com/jromang/gaiachess) (GPL-3.0-or-later) | `Cargo.lock`, `boards/corep4x/Cargo.lock` | Those `deny.toml` allows; `cargo xtask deps` checks them |
| Espressif's components: codec, Ethernet, touch, USB host and its class drivers, I2C bus, ESP-Hosted, Wi-Fi remote, mDNS | Espressif's component registry | `boards/corep4x/components_esp32p4.lock` | Apache-2.0 |
| ESP-IDF, with Apache Mynewt NimBLE for Bluetooth | Espressif | `boards/corep4x/components_esp32p4.lock` (`idf`) | Apache-2.0; parts of NimBLE under the 3-clause BSD licence (its `NOTICE`) |
| The tools that check FemtoChess Web's scripts: Biome, TypeScript, esbuild, happy-dom, Fluent's parser | npm | `tools/web/package-lock.json` | Each package's own |
| Python tools | PyPI, and CSSLab/maia3 | `tools/*/uv.lock`, and the header of each script | Each package's own |
| The libraries of the installer's page | Their publishers | The manifest in `tools/installer/vendor/` (#309) | In that manifest |

What the installer and the updates put on the card is pinned, file by file, in
[sd-pack.json](tools/installer/sd-pack.json), and
[provenance.toml](tools/installer/provenance.toml) says how each was made:

| What | From | Licence |
|---|---|---|
| Maia-3's weights | CSSLab, University of Toronto: [UofTCSSLab/Maia3-5M](https://huggingface.co/UofTCSSLab/Maia3-5M), converted | As published by the authors: the model's page refers to the code's repository, which is under the AGPL-3.0 |
| Gaia's network | [jromang/gaiachess](https://github.com/jromang/gaiachess) | GPL-3.0-or-later |
| Voices (`tools/voices` makes them into packs) | PicoChess at `827653a1`, recorded by its contributors: Alan Cooper, Christina ten Thij-Mucciaccio, Jan-Niclas Hartl, Luigi Vogliobene, Santiago Torres, DirkJan Dekker and others | As distributed by PicoChess |
| Voice commands' networks (`tools/voice-commands` trains them) | FemtoChess: [jromanghf/femtochess-voice-commands](https://huggingface.co/jromanghf/femtochess-voice-commands), trained on synthetic voices, on the [Multilingual Spoken Words Corpus](https://huggingface.co/datasets/MLCommons/ml_spoken_words) (MLCommons) and on [FLEURS](https://huggingface.co/datasets/google/fleurs) (Google), both CC BY 4.0 | CC-BY-4.0 |
| Opening books | PicoChess, release v4.2.0 | As distributed by PicoChess |
| Opening names | [lichess-org/chess-openings](https://github.com/lichess-org/chess-openings) | CC0-1.0 |
| Puzzles, and the games of the opening tree | [Lichess's open database](https://database.lichess.org) | CC0-1.0 |

No ROM of a vintage machine is in this repository, but for MicroChess's program above.
