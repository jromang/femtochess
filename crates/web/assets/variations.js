import { Chess } from "./chess.js";
import { fullFen } from "./position.js";

function play(game, uci) {
  return game.move({
    from: uci.slice(0, 2),
    to: uci.slice(2, 4),
    promotion: uci[4] || "q",
  });
}

// Join by UCI. An omitted candidate is unknown, even when another source ranks it first.
export function comparisonRows({ lines, maia, moves, sample }) {
  const rows = new Map();
  function candidate(uci) {
    if (!rows.has(uci)) rows.set(uci, { uci });
    return rows.get(uci);
  }
  for (const line of lines)
    if (line.moves.length) candidate(line.moves[0]).score = line.score;
  for (const { uci, probability } of maia)
    candidate(uci).probability = probability;
  if (sample?.games)
    for (const { uci, wins, draws, losses } of moves) {
      const row = candidate(uci);
      row.count = wins + draws + losses;
      row.frequency = row.count / sample.games;
    }
  return [...rows.values()];
}

// Never trust a remote principal variation past its last legal move.
export function notation(fen, moves) {
  const game = new Chess(fen),
    result = [];
  for (const uci of moves) {
    try {
      result.push(play(game, uci).san);
    } catch {
      break;
    }
  }
  return result.join(" ");
}

export function root(fen) {
  return { fen, children: [], arrows: [], count: 1 };
}

export function branch(tree, parent, uci) {
  const known = parent.children.find((n) => n.uci === uci);
  if (known) return known;
  if (tree.count >= 128) return null;
  const game = new Chess(parent.fen);
  const move = play(game, uci);
  const label =
    parent.fen.split(" ")[5] + (move.color === "w" ? ". " : "… ") + move.san;
  const child = {
    parent,
    uci,
    label,
    fen: fullFen(game, move),
    children: [],
    arrows: [],
  };
  parent.children.push(child);
  tree.count++;
  return child;
}

export function center(square, flipped) {
  const x = square.charCodeAt(0) - 97 + 0.5,
    y = 8.5 - Number(square[1]);
  return flipped ? [8 - x, 8 - y] : [x, y];
}

// Board and exported diagram use the same coordinates, measured in squares.
export function drawArrows(ctx, flipped, arrows) {
  ctx.save();
  const scale = ctx.canvas.width / 8;
  ctx.scale(scale, scale);
  for (const [move, color] of arrows) {
    const [x, y] = center(move, flipped);
    const [u, v] = center(move.slice(2), flipped);
    const d = Math.hypot(u - x, v - y);
    ctx.save();
    ctx.translate(x, y);
    ctx.rotate(Math.atan2(v - y, u - x));
    ctx.beginPath();
    ctx.moveTo(0, -0.085);
    ctx.lineTo(d - 0.44, -0.085);
    ctx.lineTo(d - 0.44, -0.23);
    ctx.lineTo(d, 0);
    ctx.lineTo(d - 0.44, 0.23);
    ctx.lineTo(d - 0.44, 0.085);
    ctx.lineTo(0, 0.085);
    ctx.closePath();
    ctx.fillStyle = color;
    ctx.fill();
    ctx.restore();
  }
  ctx.restore();
}
