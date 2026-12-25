import { parserText } from "./pgn.js";
import { Chess } from "./chess.js";

// Chess.js emits an en passant target only when there is a legal capture.
// Use its canonical FEN on both sides, ignoring the two move counters.
const key = (fen) => fen.split(" ").slice(0, 4).join(" ");

export function savedGame(raw, edits = {}) {
  const chess = new Chess();
  chess.loadPgn(parserText(raw));
  const h = { ...chess.getHeaders(), ...edits };
  const moves = chess.history({ verbose: true });
  // A position can recur. Count the game once, at its first occurrence.
  // Keep the entire sequence for deviations later in a repetition.
  const first = new Map(),
    line = [];
  function add(fen, move) {
    const position = key(fen);
    if (!first.has(position)) first.set(position, line.length);
    line.push({ position, fen, uci: move?.lan, san: move?.san });
  }
  for (const move of moves) add(move.before, move);
  add(chess.fen());
  return { raw, edits, h, first, line };
}

// Merge all chapters and variations before comparing a game. A move reached
// by another order is still covered. A book with no reply gives no advice.
export function repertoireReplies(chapters, side) {
  const replies = new Map();
  const stack = chapters.map((c) => c.root);
  while (stack.length) {
    const at = stack.pop();
    for (const child of at.children) stack.push(child);
    if (!at.children.length || at.fen.split(" ")[1] !== side[0]) continue;
    const position = key(at.fen);
    if (!replies.has(position)) replies.set(position, new Map());
    const choices = replies.get(position);
    for (const child of at.children) choices.set(child.lan, child.san);
  }
  return replies;
}

export function firstDeparture(game, replies) {
  for (const [ply, move] of game.line.entries()) {
    const choices = replies.get(move.position);
    if (move.uci && choices && !choices.has(move.uci))
      return { ply, move, choices };
  }
}

// Results are always from the point of view of the player about to move,
// matching the offline tree. A game ending here adds no imaginary reply.
export function atPosition(games, fen, player = "", side) {
  const position = key(new Chess(fen).fen());
  const white = position.split(" ")[1] === "w";
  const moves = new Map(),
    matches = [];
  const query = player.trim().toLocaleLowerCase();
  for (const game of games) {
    const ply = game.first.get(position);
    if (ply === undefined) continue;
    const { White, Black, Result } = game.h;
    const names = side ? [side === "white" ? White : Black] : [White, Black];
    if (query && !names.some((n) => n?.toLocaleLowerCase().includes(query)))
      continue;
    matches.push({ game, ply });
    const { uci } = game.line[ply];
    if (!uci) continue;
    if (!moves.has(uci))
      moves.set(uci, {
        uci,
        games: 0,
        wins: 0,
        draws: 0,
        losses: 0,
        unknown: 0,
      });
    const row = moves.get(uci);
    row.games++;
    if (Result === "1/2-1/2") row.draws++;
    else if (Result === "1-0" || Result === "0-1") {
      if ((Result === "1-0") === white) row.wins++;
      else row.losses++;
    } else row.unknown++;
  }
  return {
    matches,
    moves: [...moves.values()].sort((a, b) => b.games - a.games),
  };
}
