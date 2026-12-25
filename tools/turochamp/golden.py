# /// script
# requires-python = ">=3.11"
# dependencies = ["chess==1.11.2"]
# ///
"""PyTuroChamp's moves on varied positions, for crates/retro's tests: the reconstruction of
Turing and Champernowne's program (mdoege/PyTuroChamp, public domain) at its defaults.

    git clone https://github.com/mdoege/PyTuroChamp /tmp/ptc   # commit 8a605e3
    uv run tools/turochamp/golden.py /tmp/ptc > crates/retro/tests/it/turochamp.tsv

Each line: a FEN (no game history), the move PyTuroChamp plays, and its value (the
positional value plus the searched material value, Python's repr).
"""

import contextlib
import io
import random
import sys

import chess

sys.path.insert(0, sys.argv[1])
import pyturochamp as ptc  # noqa: E402

COUNT = 150


def positions(rng: random.Random):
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


def main():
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
