"""Generates golden data for the Rust Maia-3 implementation, from the reference PyTorch code.

Positions come from games the reference model plays against itself (moves sampled from its
policy, Elo drawn per side), so they look like human games and carry a real move history.
Each line of the output (gzipped JSON lines) holds:

- "fens": the history window the reference tokenizes, oldest first, current position last;
  a single FEN means "no history" (the reference then repeats the current position);
- "self_elo", "oppo_elo": side to move, opponent;
- "moves": every legal move (UCI, real orientation) with its raw policy logit;
- "value": the loss/draw/win logits.

The reference runs in float32 on the CPU (no autocast), the Rust side must match it.

    uv run python golden.py --model maia3-5m --positions 1000 --out golden/maia3-5m.jsonl.gz
"""

import argparse
import gzip
import json
import random
from collections import deque
from pathlib import Path

import chess
import torch
from maia3.dataset import get_historical_tokens, tokenize_board
from maia3.model_registry import resolve_checkpoint_path
from maia3.uci import load_model, parse_args
from maia3.utils import get_all_possible_moves, mirror_move

ELOS = (600, 900, 1200, 1500, 1800, 2100, 2400, 2600)


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--model", default="maia3-5m")
    parser.add_argument("--positions", type=int, default=1000)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument(
        "--no-history-share",
        type=float,
        default=0.2,
        help="share of positions encoded without history",
    )
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()

    cfg = parse_args(["--model", args.model, "--device", "cpu", "--no-use-amp"])
    cfg.checkpoint_path = resolve_checkpoint_path(cfg.model_spec)
    model = load_model(cfg)
    index = {m: i for i, m in enumerate(get_all_possible_moves())}
    rng = random.Random(args.seed)
    torch.manual_seed(args.seed)

    args.out.parent.mkdir(parents=True, exist_ok=True)
    written = 0
    with gzip.open(args.out, "wt", encoding="utf-8") as out:
        while written < args.positions:
            board = chess.Board()
            boards = [board.copy()]
            elos = {chess.WHITE: rng.choice(ELOS), chess.BLACK: rng.choice(ELOS)}
            for _ in range(rng.randint(8, 90)):
                if board.is_game_over() or written >= args.positions:
                    break
                window = (
                    boards[-cfg.history :] if rng.random() >= args.no_history_share else boards[-1:]
                )
                history = deque((tokenize_board(b) for b in window), maxlen=cfg.history)
                tokens = get_historical_tokens(history, cfg, 0.0, 0.0, 0.0, 0.0).unsqueeze(0)
                self_elo, oppo_elo = elos[board.turn], elos[not board.turn]
                with torch.no_grad():
                    logits, value, _ = model(
                        tokens, torch.tensor([self_elo]), torch.tensor([oppo_elo])
                    )

                legal = {}
                for move in board.legal_moves:
                    uci = move.uci()
                    key = uci if board.turn == chess.WHITE else mirror_move(uci)
                    legal[uci] = round(float(logits[0, index[key]]), 6)
                record = {
                    "fens": [b.fen() for b in window],
                    "self_elo": self_elo,
                    "oppo_elo": oppo_elo,
                    "moves": legal,
                    "value": [round(float(v), 6) for v in value[0]],
                }
                out.write(json.dumps(record, separators=(",", ":")) + "\n")
                written += 1

                moves = list(legal)
                weights = torch.softmax(torch.tensor([legal[m] for m in moves]), dim=0).tolist()
                board.push(chess.Move.from_uci(rng.choices(moves, weights)[0]))
                boards.append(board.copy())
    print(f"{written} positions -> {args.out}")


if __name__ == "__main__":
    main()
