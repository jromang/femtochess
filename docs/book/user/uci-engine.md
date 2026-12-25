# Using a UCI engine on another computer

A computer of the local network can lend its engine, for deep analysis and a stronger opponent:
`femtochess-bridge` serves a UCI engine installed there (Gaia, Stockfish…) and announces itself
over mDNS (`_femtochess-uci._tcp`). It has no chess of its own, only a small window (egui): what
it serves and to whom, the boards asking to pair, the engine's program and options, the paired
boards. About 7 MB as handed out (`--profile bridge`).

    cargo build --profile bridge -p femtochess-bridge
    target/bridge/femtochess-bridge --engine /usr/bin/stockfish --option Threads=8 --option Hash=1024

The options are the computer owner's: a board sets only MultiPV and the like, never a file's
path. On the board, Settings › Computer engine lists the computers found. The first time, the
board shows a six-digit code and the bridge's window asks to accept it if it shows the same. Both
then keep a secret that never crossed the network, and each proves to the other that it holds it every
time they meet. The moves themselves are not encrypted. A board or a bridge from before version 0.3
says that it must be updated or paired again. The computer's engine plays in
Gaia's place (strong opponent, analysis, hints, Brain); Gaia on the card takes over when the
computer does not answer, and the computer is tried again 30 s later. Never in an online game.
Without a display, or with `--no-gui`, the bridge asks in its terminal. `--boards` lists the
paired boards and `--forget ID` unpairs one; its configuration is
`~/.config/femtochess/bridge.toml`.
`cargo run -p femtochess-remote --example ask -- HOST PORT BOARD_ID SECRET` asks a bridge's engine, with a
paired board's secret from that file.
