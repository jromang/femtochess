import { Chess } from "./chess.js";
import { fullFen, numbered } from "./position.js";

/** @import { Exploration } from "./api-types.d.ts" */
/** @typedef {[move: string, color: string]} Arrow */
export const DRAWN = "#c4450cdd";
export const MAX_ARROWS = 8;
/**
 * A position explored, and the moves tried from it.
 * @typedef {{
 *   fen: string,
 *   children: Tried[],
 *   arrows: string[],
 *   uci?: string,
 *   label?: string,
 *   parent?: Tried,
 *   count?: number,
 * }} Tried
 */
/** @typedef {Tried & { count: number }} Tree */

/**
 * @param {Chess} game
 * @param {string} uci
 */
function play(game, uci) {
  return game.move({
    from: uci.slice(0, 2),
    to: uci.slice(2, 4),
    promotion: uci[4] || "q",
  });
}

// Join by UCI. An omitted candidate is unknown, even when another source ranks it first.
/** @param {Pick<Exploration, "lines" | "maia" | "moves" | "sample">} data */
export function comparisonRows({ lines, maia, moves, sample }) {
  /** @typedef {{ uci: string, score?: string, probability?: number, count?: number, frequency?: number }} Row */
  /** @type {Map<string, Row>} */
  const rows = new Map();
  /** @param {string} uci */
  function candidate(uci) {
    const row = rows.get(uci) ?? { uci };
    rows.set(uci, row);
    return row;
  }
  for (const line of lines) if (line.moves.length) candidate(line.moves[0]).score = line.score;
  for (const { uci, probability } of maia) candidate(uci).probability = probability;
  if (sample?.games)
    for (const { uci, wins, draws, losses } of moves) {
      const row = candidate(uci);
      row.count = wins + draws + losses;
      row.frequency = row.count / sample.games;
    }
  return [...rows.values()];
}

// Never trust a remote principal variation past its last legal move.
/**
 * @param {string} fen
 * @param {string[]} moves
 */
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

/**
 * @param {string} fen
 * @returns {Tree}
 */
export function root(fen) {
  return { fen, children: [], arrows: [], count: 1 };
}

/**
 * The position after a move, which joins the tree; nothing once the tree is full.
 * @param {Tree} tree
 * @param {Tried} parent
 * @param {string} uci
 * @returns {Tried | null}
 */
export function branch(tree, parent, uci) {
  const known = parent.children.find((n) => n.uci === uci);
  if (known) return known;
  if (tree.count >= 128) return null;
  const game = new Chess(parent.fen);
  const move = play(game, uci);
  const child = {
    parent,
    uci,
    label: numbered(parent.fen, move.san),
    fen: fullFen(game, move),
    children: [],
    arrows: [],
  };
  parent.children.push(child);
  tree.count++;
  return child;
}

/**
 * @param {string} square
 * @param {boolean} flipped
 */
export function center(square, flipped) {
  const x = square.charCodeAt(0) - 97 + 0.5,
    y = 8.5 - Number(square[1]);
  return flipped ? [8 - x, 8 - y] : [x, y];
}

// Board and exported diagram use the same coordinates, measured in squares.
/**
 * @param {CanvasRenderingContext2D} ctx
 * @param {boolean} flipped
 * @param {Arrow[]} arrows
 * @param {string[]} [marks]
 */
export function drawArrows(ctx, flipped, arrows, marks = []) {
  ctx.save();
  const scale = ctx.canvas.width / 8;
  ctx.scale(scale, scale);
  for (const square of marks) {
    const [x, y] = center(square, flipped);
    ctx.beginPath();
    ctx.arc(x, y, 0.44, 0, 2 * Math.PI);
    ctx.lineWidth = 0.07;
    ctx.strokeStyle = DRAWN;
    ctx.stroke();
  }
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
