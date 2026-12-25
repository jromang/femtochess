# The repository's commands; each is `cargo xtask …`, the same as in CI.

_default:
    @just --list

# Everything the workflow checks
ci:
    cargo xtask ci

# Formats the four workspaces
fmt:
    cargo fmt --all
    cd boards/corep4x && cargo fmt
    cd tools/esp-emu/parts && cargo fmt --all
    cd fuzz && cargo fmt

# The lints and the repository's policy
lint:
    cargo xtask policy
    cargo xtask clippy

# The tests; `just test --data` and `just test --full` run more
test *args:
    cargo xtask test {{args}}

# The fuzz targets; `just fuzz pgn --seconds 300` runs one for longer
fuzz *args:
    cargo xtask fuzz {{args}}

# The simulator
sim *args:
    cargo run -p femtochess-sim -- {{args}}
