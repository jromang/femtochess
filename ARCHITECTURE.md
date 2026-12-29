# Architecture

FemtoChess is one application that runs in two places: on the CoreP4X (an ESP32-P4 with a touch
screen) and in a desktop simulator. Everything but the hardware drivers is the same code, builds on a
PC and is tested there. This page says where things are and what must stay true. The user's manual
is the [book](docs/README.md), with the board's notes; the board's crate is
[boards/corep4x](boards/corep4x/README.md).

## Bird's-eye view

```
 e-board ──► eboard-reader ─► core ──────► app ──► ui-model ──► ui ──► screen
             eboard-proto:    Session:     runs    state ⇄      Slint
             bytes ⇄ events   events in,   the     View,
 phone ────► web ───────────► effects out  effects Command
                                             │
                                             ├──► engines: maia3, gaia, retro, remote, lichess
                                             └──► platform: files, threads, network, sound, secrets
```

- **`core`** holds the game: the pieces seen on the board become moves, a `Session` takes events
  and returns `Effect`s. It does nothing by itself.
- **`app`** runs the effects: it starts engine searches on their threads, speaks, saves, and calls
  `tick` twenty times a second.
- **`ui-model`** is told what happened (`HostEvent`: a touch, a move, the network's news), answers
  what the host is to do (`HostEffect`), and turns its state and the session's into a `View`, plain
  data in the player's language. What it needs of the card it asks for with an effect. **`ui`** draws
  the view with Slint, and a touch is a `Command`.
- **`platform`** is the hardware seam: small traits that `boards/corep4x` and `sim` implement.

## Code map

A crate depends only on crates of a lower layer. `cargo xtask policy` checks it against the table in
`crates/xtask/src/layers.rs`.

| Layer | Crate | What it is |
|---|---|---|
| 0 | `bounded` | Checked reading of data nobody vouches for: sizes against what is there, lengths against a maximum |
| 0 | `http-server` | What the device's small web servers share: a request's head and its limits, answers, connections |
| 0 | `polyglot` | Polyglot's numbers for a position and for a move, which the books, the opening tree and the puzzles store |
| 0 | `random` | Numbers drawn from a seed, the same each time; identifiers and tokens nobody can guess |
| 0 | `retro-devices` | The chips and parts that the vintage machines are built from |
| 1 | `platform` | The hardware traits: `BoardLink`, `Files`, `Threads`, `Http`, `Secrets`, `Store`, `AudioOut`… |
| 1 | `eboard-proto` | The electronic boards' protocols, bytes in and events out |
| 1 | `engines` | The `Engine` trait, its worker thread, Polyglot books, the provisional engine |
| 1 | `i18n` | The texts in six languages (Fluent; English is the reference) |
| 1 | `m68k` | The Motorola 68k cores, from rc-m68k |
| 1 | `nn` | Neural-network kernels: f32, and int8 bit for bit as the board computes them |
| 1 | `romset` | The vintage machines' ROMs, known by their hashes: the catalogue, archives, verified sets |
| 1 | `rv32` | An assembler of the board's instructions, for the JITs of `retro-cpu`: typed operands, checked constants |
| 1 | `sdpack` | The signed manifest of a release |
| 2 | `core` | Move detection, game, clocks, `Session`, preferences, PGN |
| 2 | `gaia`, `maia3` | The opponents: strong, and human-like |
| 2 | `retro-cpu` | The vintage machines' processors, with their buses, run loops and JITs |
| 2 | `remote` | An engine on another computer |
| 2 | `otree`, `tablebase` | Files read from the card |
| 2 | `storage` | The card as a folder; what the player keeps, written whole or not at all |
| 2 | `update`, `wifi` | Updates; Wi-Fi without a keyboard |
| 2 | `board-logic` | What a board's drivers decide without its hardware, tested on the PC |
| 3 | `eboard-reader` | Reads the chessboard, whichever it is: which one answers, its positions, its lights |
| 3 | `lichess` | Lichess: signing in, the Board API, a game played there |
| 3 | `puzzles` | The card's puzzles, and the player's training in them |
| 3 | `retro` | The vintage machines as opponents: each machine, its hands, the registry |
| 3 | `tutor` | The player's moves judged; what players of their rating play |
| 3 | `voice-commands` | What the player says: the network, the phrases possible in a position, the answer |
| 4 | `ui-model`, `audio`, `web`, `bridge` | What the screens show; sounds and voices; FemtoChess Web; the PC's side of `remote` |
| 4 | `release-tool` | Makes, signs and checks a release |
| 4 | `vintage-uci` | Standalone desktop UCI host for vintage machines |
| 4 | `tools` | Tools on the PC for the card's files (weights, opening tree, puzzles, ROMs) and an e-board (by hand, in the emulator) |
| 5 | `ui`, `voice-recorder` | The Slint screens; the voice recorder |
| 6 | `app` | The application |
| 7 | `sim` | The simulator |
| – | `test-support`, `rv32-sim` | For the tests: where their external data is; an interpreter of the board's instructions |
| – | `bench` | The work whose instructions `cargo xtask bench` counts |
| – | `xtask` | The repository's checks |

`boards/corep4x` is a workspace of its own, on `app`: it is built for the chip, with ESP-IDF.
`tools/` prepares data (weights, books, voices, the web installer) and tests the firmware in
Espressif's emulator.

### Inside the vintage machines

| Crate | What it holds |
|---|---|
| `romset` | The catalogue of known ROMs, archives, and the sets whose every file was checked. No ROM is in the repository. `web` and the tools need no more than this |
| `retro-devices` | The chips and parts, each modelled once, with no processor |
| `retro-cpu` | What runs a program, and is built once for all the machines |
| `retro` | The machines, how they are played, and the registry that the application sees |

In `retro-cpu`, a processor core has its folder: the processor and its lines in `mod.rs`, the
instructions in `exec.rs`, the timers and ports of the chips that have them in `peripherals.rs`.
`bus65`, `bus8` and `bus68k` are the buses: the memory map is data and the I/O behind a call, so that
the cores of the 6502, the Z80 and the 68000 are compiled there and not for each machine. `run/`
holds the loops that step them. `jit68k/` and the `*/jit*` modules compile guest code to RISC-V on
the board; a core asks for it at one place (`accelerator.rs`).

In `retro`, `machines/<maker>/` has one file per machine (or family), which wires a core to its
chips, keys and lamps; `machines.rs` is the registry. `follow` makes a machine play a game: it enters
the moves on the machine's own board and reads its answer.

The JITs write their code with `rv32`. No other crate can make an instruction out of a number, and one
that cannot be encoded is an error, for which the interpreter goes on alone. An `Image` is what the
board publishes and runs: its documentation (`retro-cpu/src/rv32.rs`) says what the board's `unsafe`
relies on. That is why the JITs are not a crate of their own: only the crate that holds them all can
make an `Image`.

The simulator is built without the JITs, whose code only the board can run. The tests run it on the
PC: `rv32-sim` interprets it, confined to the memories that the machine lends, and the `jit-check`
feature replays each entry through the processor's own interpreter and compares the two states
(`retro-cpu/src/rv32/tests/`, `retro-cpu/src/jit68k/region/check.rs`, and the machines' own programs
in `retro/src/tests/jit/`). `retro-cpu/src/rv32/tests/words.tsv` records the emitted words themselves: a change
that leaves them as they are needs no measure on the board.

### Inside `ui`

`ui/device.slint` is the window: it says which screen shows and hands each its data. Each file of
`ui/screens/` is one screen, with the struct it takes and the global its touches go through;
`ui/components/` holds what they share, `ui/theme.slint` every colour, size of text, space and
corner. In Rust, `render/` turns each view into its screen's struct and `touches/` each touch into a
command. The screens are named once, by `ScreenId`.

### Inside `sim`

A library behind a `main` of a few lines. `args` is the command line, `board` the e-board played on
and the thread that reads it, `host` the PC's parts behind `platform`'s traits, and `run` puts them
together. `script` plays a list of steps without a window, for the desktop packages' check and for
pictures of a game; what the application does is tested in `crates/app` and how a screen looks in
`crates/ui`, not here.

### Inside `boards/corep4x`

`start.rs` goes from the first driver to the interface's loop, a stage after the other;
`interface.rs` is that loop, which the application runs on, or the voice recorder in its place.
`ffi/` has every call to ESP-IDF, to our C components and to the assembly, behind functions that any
code may call. The drivers over it say what to call, when, and what to tell of a failure. A thread is
started by its class (`tasks.rs`): core, priority and stack are a table of `board-logic`, with what
else the board decides without its hardware.

## Invariants

What is absent matters most, because nothing in the code points at it.

| Invariant | Held by |
|---|---|
| The main workspace has no `unsafe`, but for the code Slint generates | `unsafe_code = "deny"`, `cargo xtask policy` |
| The board's `unsafe` is in `src/ffi`, and in the JITs' entry | `unsafe_code = "deny"` in `boards/corep4x/Cargo.toml` |
| A thread whose stack is in PSRAM never uses the flash's driver | `ffi::flash::Access`, which such a thread does not get |
| The host and the board use the same versions of what they share | `cargo xtask policy` |
| `core` has no clock and does no I/O: time comes in as `now` | `cargo xtask policy` |
| `ui-model` knows nothing of Slint | `cargo xtask policy` |
| Hardware is reached only through `platform`'s traits; what goes around them is listed, with why | `cargo xtask policy` (`crates/xtask/src/hardware.rs`) |
| What each e-board is sent, and when, does not move | `crates/eboard-reader/tests/it/traces.rs` |
| What the player keeps is written by `storage`, and a file of any release is read | review; `crates/core/tests/released.rs` |
| Protocol parsers do no I/O: bytes and time are arguments | `cargo xtask policy` for the e-boards'; review |
| No text for the player is written in Rust or Slint | review; #291 checks the identifiers |
| The session's rules hold whatever happens (one search at a time, clocks, sides) | `crates/core/tests/session.rs` |
| Every screen looks as it did | `crates/ui/tests/screens.rs`, `crates/ui-model/tests/snapshots.rs` |
| The Web page and the board say the same things to each other | `crates/web/src/api`, whose test writes the page's types; `cargo xtask scripts` |
| Every touch does what it did | `crates/ui/tests/touches.rs` |
| A screen takes its look from the theme | `crates/ui/tests/theme.rs` |
| Crates depend downwards only | `cargo xtask policy` |
| No ROM, weights, recording or private key is committed | `.gitignore`, review |

## Boundaries worth knowing

- **Session and App.** The session decides, the application acts. An effect carries everything
  needed to run it, and its answer comes back as an event with the same identifier, so a late answer
  is recognised and dropped.
- **Threads.** One thread owns the application and the screen. Engines, downloads, Wi-Fi, Lichess and
  the Web server each have theirs, and talk to it through channels that it polls. No lock is held
  across the two sides.
- **Untrusted data.** The SD card, the network and the ROMs are untrusted. Readers check sizes before
  using them, with `bounded`, and each has a fuzz target in `fuzz/` (`cargo xtask fuzz`). See
  [SECURITY.md](SECURITY.md).

## Decisions

The reasons behind choices that look odd at first are in [docs/adr](docs/adr/README.md).
