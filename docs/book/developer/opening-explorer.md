# Opening explorer

The game screen and the PGN name the opening (ECO code and name), from the CC0 list of
lichess-org/chess-openings: `tools/installer/fill-card.py ~/.local/share/femtochess/sd openings` puts
it on the card as `books/openings.tsv`.

In analysis, the moves players of your rating band played most from the position, and their
share, come from the card's opening tree, `books/tree/lichess.otree` (else from Lichess's
explorer when signed in). `femtochess-otree` builds it from PGN games, such as the Lichess
database (CC0): rapid and classical games by default, their first 24 plies, the moves played 10
times or more, each with its wins, draws and losses by rating band and its players' mean rating.
Lichess's monthly files are also on Hugging Face as parquet (`Lichess/standard-chess-games`),
which `tools/otree/parquet_to_pgn.py` turns into small PGN files of the games the tree keeps:

    uv run tools/otree/parquet_to_pgn.py games/ data/year=2025/month=09/*.parquet
    cargo run --release -p femtochess-tools --bin femtochess-otree -- games/*.pgn

Files (`.pgn`, or `.pgn.zst` through `zstd`) are read twice and every count is exact: the first
pass sketches how often each move was played in 2 GB (`--sketch-mb`), the second counts in full
the moves that may be kept. The standard input (`zstdcat FILE.pgn.zst | femtochess-otree -`) is
read once in bounded room (`--max-entries`); past it, the rarest moves are dropped and the tool
says how short their counts may be. About 120,000 games a second; `--plies`, `--min-games`,
`--speeds blitz,rapid,classical`, `--source`, `--out FILE` or `--sd DIR` change the rest.
