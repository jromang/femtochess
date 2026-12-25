# /// script
# requires-python = ">=3.11"
# dependencies = ["chess==1.11.2"]
# ///
"""PyTuroChamp's moves on varied positions, for crates/retro's tests: the reconstruction of
Turing and Champernowne's program (mdoege/PyTuroChamp, public domain) at its defaults.

    uv run tools/turochamp/golden.py > crates/retro/tests/it/turochamp.tsv

Each line: a FEN (no game history), the move PyTuroChamp plays, and its value (the
positional value plus the searched material value, Python's repr).
"""

import contextlib
import io
import random
import sys
from collections.abc import Iterator
from pathlib import Path

import chess

sys.path.append(str(Path(__file__).resolve().parents[1]))
from femtotools import CACHE, checkout

PYTUROCHAMP = "https://github.com/mdoege/PyTuroChamp"
COMMIT = "8a605e3fdaf7c1f605115306c30e3433b39ff8c8"
COUNT = 150


def positions(rng: random.Random) -> Iterator[chess.Board]:
    """Positions reached by random play, half of the moves captures when there are some."""
    while True:
        board = chess.Board()
        for _ in range(rng.randint(2, 90)):
            moves = list(board.legal_moves)
            if not moves:
                break
            captures = [m for m in moves if board.is_capture(m)]
            board.push(rng.choice(captures if captures and rng.random() < 0.5 else moves))
        if board.outcome() is None:
            yield chess.Board(board.fen())


def main() -> None:
    sys.path.insert(0, str(checkout(PYTUROCHAMP, COMMIT, CACHE / f"pyturochamp-{COMMIT[:12]}")))
    import pyturochamp as ptc

    rng = random.Random(1948)
    for n, board in zip(range(COUNT), positions(rng)):
        # A fresh engine, as when the program starts: the side it last played is Black.
        ptc.COMPC, ptc.PLAYC = chess.BLACK, chess.WHITE
        with contextlib.redirect_stdout(io.StringIO()):
            value, moves = ptc.getmove(board, silent=True)
        print(f"{board.fen()}\t{moves[0]}\t{value!r}", flush=True)
        print(f"{n + 1}/{COUNT}", file=sys.stderr)


if __name__ == "__main__":
    main()
