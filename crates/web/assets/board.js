import { board, button, download, node, run } from "./dom.js";
import { squares } from "./position.js";
import { store } from "./store.js";
import { drawArrows } from "./variations.js";

const pieces = "KQRBNPkqrbnp";

// Cburnett figures, in two rows of six. Share the tile coordinates
// between live positions, thumbnails, the setup palette and PNG exports.
function tile(piece) {
  const i = pieces.indexOf(piece);
  return [i % 6, Math.floor(i / 6)];
}

export function figure(piece) {
  const [col, row] = tile(piece);
  const el = node("span", "", "piece");
  el.style.backgroundPosition = `${col * 20}% ${row * 100}%`;
  return el;
}

export function draw(fen, click, changes, highlight = [], target = board) {
  const pos = squares(fen);
  target.replaceChildren();
  for (let i = 0; i < 64; i++) {
    const j = store.reversed ? 63 - i : i,
      x = j % 8,
      y = Math.floor(j / 8),
      sq = "abcdefgh"[x] + (8 - y),
      p = pos[j];
    const el = node(click ? "button" : "div", "", "square");
    if (p !== " ") el.append(figure(p));
    el.classList.toggle("dark", Boolean((x + y) % 2));
    el.classList.toggle("changed", !!changes?.some((c) => c.square === sq));
    el.classList.toggle("selected", highlight.includes(sq));
    el.setAttribute("aria-label", sq + " " + p);
    if (click) el.onclick = () => run(() => click(sq));
    if (i % 8 === 0) el.append(node("small", sq[1]));
    if (i > 55) el.append(node("small", sq[0], "file"));
    target.append(el);
  }
}

export function correctionText(changes) {
  return changes
    .map(({ piece, square }) => (piece === " " ? "×" : piece) + " " + square)
    .join(" · ");
}

export function moveList(game, go, ply) {
  const list = node("div", "", "moves");
  const moves = game.history({ verbose: true });
  moves.forEach((move, i) => {
    if (move.color === "w" || i === 0) list.append(node("small", move.before.split(" ")[5] + "."));
    if (i === 0 && move.color === "b") list.append(node("span"));
    list.append(button(move.san, () => go(i + 1), i + 1 === ply ? "quiet active" : "quiet"));
  });
  return list;
}

export async function diagram(fen, arrows = []) {
  const pos = squares(fen);
  const sprite = new Image();
  sprite.src = "/pieces.svg";
  await sprite.decode();
  const canvas = node("canvas");
  canvas.width = canvas.height = 800;
  const ctx = canvas.getContext("2d");
  for (let i = 0; i < 64; i++) {
    const x = i % 8,
      y = Math.floor(i / 8),
      p = pos[store.reversed ? 63 - i : i];
    ctx.fillStyle = (x + y) % 2 ? "#739889" : "#f2ecd9";
    ctx.fillRect(x * 100, y * 100, 100, 100);
    if (p === " ") continue;
    const [col, row] = tile(p);
    ctx.drawImage(sprite, col * 100, row * 100, 100, 100, x * 100, y * 100, 100, 100);
  }
  drawArrows(ctx, store.reversed, arrows);
  canvas.toBlob((blob) => download("FemtoChess.png", blob, "image/png"));
}
