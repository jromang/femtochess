// chess.js omits a double step with no adjacent capturer, even with
// forceEnpassantSquare. Preserve its target like the device's full FEN.
export function fullFen(game, lastMove) {
  const fen = game.fen({ forceEnpassantSquare: true });
  if (!lastMove?.flags.includes("b")) return fen;
  const parts = fen.split(" ");
  parts[3] = lastMove.from[0] + (lastMove.color === "w" ? "3" : "6");
  return parts.join(" ");
}

// Square indices always follow FEN order, regardless of the display rotation.
export function squares(fen) {
  return fen
    .split(" ")[0]
    .replaceAll("/", "")
    .replace(/[1-8]/g, (n) => " ".repeat(+n));
}
export function squareName(i) {
  return "abcdefgh"[i % 8] + (8 - Math.floor(i / 8));
}

// Occupancy sensors cannot tell two pieces on the same square apart.
export function corrections(target, { actual, occupied }) {
  if (!actual && !occupied) return [];
  const seen = actual && squares(actual);
  return [...squares(target)].flatMap((piece, i) => {
    const matches = occupied
      ? (occupied[i] === "1") === (piece !== " ")
      : seen[i] === piece;
    return matches ? [] : [{ square: squareName(i), piece }];
  });
}

export function castlingOptions(placement) {
  const pos = squares(placement);
  return [..."KQkq"].filter(
    (right, i) =>
      pos[i < 2 ? 60 : 4] === (i < 2 ? "K" : "k") &&
      pos[[63, 56, 7, 0][i]] === (i < 2 ? "R" : "r"),
  );
}

export function enPassantOptions(placement, side) {
  const pos = squares(placement),
    white = side === "w";
  return [..."abcdefgh"].flatMap((f, i) => {
    const at = (white ? 24 : 32) + i,
      step = white ? -8 : 8;
    return pos[at] === (white ? "p" : "P") &&
      pos[at + step] === " " &&
      pos[at + 2 * step] === " "
      ? [f + (white ? "6" : "3")]
      : [];
  });
}

// Keep incomplete diagrams editable, including an empty board or a missing king.
// A manual edit starts a fresh position and cannot confer new castling rights.
export function paint(fen, square, piece) {
  const [placement, side, rights] = fen.split(" ");
  const pos = [...squares(placement)];
  const at = (8 - Number(square[1])) * 8 + "abcdefgh".indexOf(square[0]);
  if ("Kk".includes(piece) && pos.includes(piece))
    pos[pos.indexOf(piece)] = " ";
  pos[at] = piece;
  const board = pos
    .join("")
    .match(/.{8}/g)
    .map((rank) => rank.replace(/ +/g, (blanks) => String(blanks.length)))
    .join("/");
  const remain = castlingOptions(board)
    .filter((right) => rights.includes(right))
    .join("");
  return [board, side, remain || "-", "-", "0", "1"].join(" ");
}
