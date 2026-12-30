/** @import { Chess, Move } from "./chess.js" */
/** @typedef {{ square: string, piece: string }} Correction A square to put right; a space empties it. */
/** @typedef {{ actual?: string | null, occupied?: string | null }} Sensors What the board reads. */

// chess.js omits a double step with no adjacent capturer, even with
// forceEnpassantSquare. Preserve its target like the device's full FEN.
/**
 * @param {Chess} game
 * @param {Move | null} [lastMove]
 */
export function fullFen(game, lastMove) {
  const fen = game.fen({ forceEnpassantSquare: true });
  if (!lastMove?.flags.includes("b")) return fen;
  const parts = fen.split(" ");
  parts[3] = lastMove.from[0] + (lastMove.color === "w" ? "3" : "6");
  return parts.join(" ");
}

// Square indices always follow FEN order, regardless of the display rotation.
/** @param {string} fen */
export function squares(fen) {
  return fen
    .split(" ")[0]
    .replaceAll("/", "")
    .replace(/[1-8]/g, (n) => " ".repeat(+n));
}
/** @param {number} i */
export function squareName(i) {
  return "abcdefgh"[i % 8] + (8 - Math.floor(i / 8));
}

/** @param {string} fen */
export const sideToMove = (fen) => (fen.split(" ")[1] === "w" ? "white" : "black");

/**
 * @param {string} fen
 * @param {boolean} previous True for the move that led to this position.
 */
export function moveNumber(fen, previous = false) {
  const white = sideToMove(fen) === "white";
  const number = Number(fen.split(" ")[5]) - Number(previous && white);
  return number + (white !== previous ? "." : "…");
}

/**
 * A move with its number, as a game's text has it: `3. Bb5`, `3… a6`.
 * @param {string} fen The position it is played from.
 * @param {string | undefined} san
 */
export const numbered = (fen, san) => `${moveNumber(fen)} ${san}`;

// Occupancy sensors cannot tell two pieces on the same square apart.
/**
 * @param {string} target
 * @param {Sensors} sensors
 * @returns {Correction[]}
 */
export function corrections(target, { actual, occupied }) {
  if (!actual && !occupied) return [];
  const seen = squares(actual ?? "");
  return [...squares(target)].flatMap((piece, i) => {
    const matches = occupied ? (occupied[i] === "1") === (piece !== " ") : seen[i] === piece;
    return matches ? [] : [{ square: squareName(i), piece }];
  });
}

/** @param {string} placement */
export function castlingOptions(placement) {
  const pos = squares(placement);
  return [..."KQkq"].filter(
    (_, i) =>
      pos[i < 2 ? 60 : 4] === (i < 2 ? "K" : "k") && pos[[63, 56, 7, 0][i]] === (i < 2 ? "R" : "r"),
  );
}

/**
 * @param {string} placement
 * @param {string} side
 */
export function enPassantOptions(placement, side) {
  const pos = squares(placement),
    white = side === "w";
  return [..."abcdefgh"].flatMap((f, i) => {
    const at = (white ? 24 : 32) + i,
      step = white ? -8 : 8;
    return pos[at] === (white ? "p" : "P") && pos[at + step] === " " && pos[at + 2 * step] === " "
      ? [f + (white ? "6" : "3")]
      : [];
  });
}

// Keep incomplete diagrams editable, including an empty board or a missing king.
// A manual edit starts a fresh position and cannot confer new castling rights.
/**
 * @param {string} fen
 * @param {string} square
 * @param {string} piece
 */
export function paint(fen, square, piece) {
  const [placement, side, rights] = fen.split(" ");
  const pos = [...squares(placement)];
  const at = (8 - Number(square[1])) * 8 + "abcdefgh".indexOf(square[0]);
  if ("Kk".includes(piece) && pos.includes(piece)) pos[pos.indexOf(piece)] = " ";
  pos[at] = piece;
  const board = placementOf(pos);
  const remain = castlingOptions(board)
    .filter((right) => rights.includes(right))
    .join("");
  return [board, side, remain || "-", "-", "0", "1"].join(" ");
}

/** @param {string[]} pos */
export function placementOf(pos) {
  return Array.from({ length: 8 }, (_, rank) =>
    pos
      .slice(rank * 8, rank * 8 + 8)
      .join("")
      .replace(/ +/g, (blanks) => String(blanks.length)),
  ).join("/");
}
