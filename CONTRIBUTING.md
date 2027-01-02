# Contributing

These rules hold for people and for coding agents. [ARCHITECTURE.md](ARCHITECTURE.md) says where
things are.

## Set up

The simulator, CoreP4X and fuzz targets share the nightly pinned in the root
`rust-toolchain.toml`. Run the simulator and board checks together when changing
that pin. The minimum Rust version in the workspace manifest is independent.

The checks also use:

```sh
cargo install --locked cargo-nextest cargo-hack cargo-deny cargo-shear mdbook lychee   # or prebuilt
cargo install --locked cargo-llvm-cov cargo-mutants   # for `cargo xtask coverage` and `mutants`
cargo install --locked cargo-fuzz   # for `cargo xtask fuzz`
# Node 24 or later with npm, which fetches what checks the Web page, and uv
# (https://docs.astral.sh/uv), which fetches the Python tools
sudo apt-get install -y libasound2-dev libdbus-1-dev libfontconfig-dev   # on Debian and Ubuntu
sudo apt-get install -y valgrind      # for `cargo xtask bench`
```

## Check a change

```sh
cargo xtask ci            # all that the workflow checks
cargo xtask clippy        # or one part: fmt, policy, clippy, test, doc, features, scripts, deps
cargo xtask generate      # the vintage machines' tables, after a change to catalogue/
cargo xtask data          # fetches the free data that some tests need (weights, tablebases, vectors)
cargo xtask test --data   # those tests
cargo xtask test --full   # every test, the vintage machines' included: needs their ROMs
cargo xtask web           # FemtoChess Web in a browser: needs Playwright's Chromium (crates/web/README.md)
cargo xtask fuzz          # the readers of outside data fed with anything, a minute each
cargo xtask fuzz pgn --seconds 300
cargo xtask coverage      # how much of each crate the tests run: may not fall under its floor
cargo xtask mutants --since main   # what the tests do not notice of a change, or `-p CRATE`
cargo xtask bench         # the instructions of the cores, the kernels and the views
cargo xtask firmware      # the firmware's lints; the first time, it fetches ESP-IDF
```

`just` runs the same (`just --list`). Local builds use two jobs inside a 5 GB limit; `FEMTOCHESS_JOBS`
and `FEMTOCHESS_MEMORY` change that.

The ROMs are found in `$FEMTOCHESS_ROMS`, in `rom/`, or on the simulator's card. They cannot go to a
public runner, so **run `cargo xtask test --full` before merging a change to `crates/retro*` or
`crates/m68k`**.

The emulated processors are checked against suites and vectors that were not written with them
(`crates/retro-cpu/src/tests`). Those recorded from MAME run with the other tests;
`tools/vintage/conformance` records them again.

The screens are compared with pictures (`crates/ui/tests/screens/`), and what the model shows with
snapshots (`crates/ui-model/tests/snapshots/`). A new screen needs a sample in
`crates/ui-model/src/samples.rs`. When a change is meant to be seen, look at `target/screens/`, then:

```sh
INSTA_UPDATE=always cargo test -p femtochess-ui-model --test snapshots
FEMTOCHESS_BLESS=1 cargo test -p femtochess-ui --test screens
```

CI runs on every push to `main` and on pull requests. It reports and does not block. Each run's page
shows the coverage; the floors, `crates/xtask/coverage.txt`, only go up. Once a week, what changed is
mutated (`.github/workflows/mutants.yml`), and a survivor that shows a hole in the tests gets its test.

The firmware needs ESP-IDF and takes long to build: it is linted, then started in Espressif's emulator
for one move, each week and by hand (`.github/workflows/firmware.yml`).

## Python tools

```sh
uv run ruff format
uv run ruff check
uv run ty check
uv run pytest
```

The root `pyproject.toml` configures them. A script that needs no package runs with `python3`; one
that does names its packages in its header (PEP 723), with a lock beside it, and runs with
`uv run SCRIPT`. After changing a header: `uv lock --script SCRIPT`. `tools/maia3` and `tools/voices`
are projects of their own.

A download names a revision and a SHA-256: `tools/femtotools.py` has what it takes.

## The bar

1. **Errors have a type.** No `Result<_, String>` in a library. A dropped error is logged, or a
   comment says why it does not matter. `None` never stands for a failure when it already means
   something else. No `unwrap`; an `expect` states the invariant it relies on.
2. **State is explicit.** An enum rather than booleans whose combinations may make no sense. No
   sentinel (`0`, `""`) for "none".
3. **One source for one fact.** Generated code is marked as such, and made from data, never by
   editing Rust source from a script.
4. **Reuse before writing.** Look for an existing helper, chip or fake. Move it where both can use
   it rather than copy it. The crates of layer 0 ([ARCHITECTURE.md](ARCHITECTURE.md)) are such helpers:
   chance and secrets in `random`, untrusted bytes in `bounded`, a small web server in `http-server`,
   the books' keys in `polyglot`. `test-support` has the tests' (a position from its FEN, threads, data).
5. **Small units.** Files under 1,000 lines, functions under 100.
6. **Untrusted input is checked** before it sizes an allocation or an index: `crates/bounded` has
   what it takes. A new reader of a file or of the network gets a target in `fuzz/targets/`, with
   its first inputs in `fuzz/seeds/`; what the fuzzer finds becomes a test of the crate.
7. **Tests check behaviour** through the public interface, on injected time. A test without its data
   is ignored with a reason, never passed. A fix comes with the test that fails without it.
8. **Lints are policy.** An exception is `#[expect(lint, reason = "…")]`. The crates that read outside
   data ask for more at the top of their `lib.rs`: no unchecked index, no cast that may change a
   number. Miri is not used: the workspace has no `unsafe` of its own, and the board's calls ESP-IDF
   and assembly, which Miri cannot run.
9. **Comments explain why**, not what, and never the history of the change.
10. **Dependencies** are few, with a licence compatible with GPL-3.0-or-later. No hand-written
    cryptography.

## Third-party code and data

Whatever comes from elsewhere has its entry in [THIRD_PARTY.md](THIRD_PARTY.md) (source, revision,
licence, changes), its licence's text in `LICENSES/`, and its annotation in `REUSE.toml`, in the
commit that brings it in. This checks that every file has a licence and that its text is there:

```sh
uvx --from reuse==6.3.0 reuse lint
```

A file that follows a MAME source names it, its revision and its copyright holders in its header, and
gets a line in [crates/retro/UPSTREAM.md](crates/retro/UPSTREAM.md). A change to `crates/m68k` gets one
in [crates/m68k/UPSTREAM.md](crates/m68k/UPSTREAM.md).

## Restructuring

- **A safety net first**: tests that record today's behaviour land before the change they protect.
- **Move, then change**: a commit that moves code does not alter it.
- **Counts only go down**: `crates/xtask/ratchet.txt` stores how many long files, untyped errors and
  the like remain. `cargo xtask policy --update` stores a lower one.
- **Measure** speed, memory and the firmware's size before and after, where they can change. A release
  is measured on a PC and on the board: [how](docs/book/board/campaign.md).

## Commits and issues

- One branch per issue. Subjects are imperative sentences that end with the issue: `Split the
  session's state by kind of game (#284)`.
- Issues are titled `Area: sentence-case phrase`, with one type label and one to three `area:*` ones.

## The book and the changelog

- The manual, the design notes and the board's notes are a [book](docs/README.md): `mdbook serve docs`
  shows it. A new page goes in `docs/SUMMARY.md`. A link to a file outside `docs/` is its whole
  address on GitHub, so that it works in the book too.
- A change that a player notices adds a line to `CHANGELOG.md`, under "Unreleased", in the player's
  words.
