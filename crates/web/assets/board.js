import { board, button, download, node, quiet, run } from "./dom.js";
import { squares } from "./position.js";
import { store } from "./store.js";
import { drawArrows } from "./variations.js";

/** @import { Chess } from "./chess.js" */
/** @import { Correction } from "./position.js" */
/** @import { Arrow } from "./variations.js" */

const pieces = "KQRBNPkqrbnp";

/**
 * Where a piece is on pieces.svg, two rows of six (Cburnett's figures): the live board, the
 * thumbnails, the editor's palette and the exported pictures all use it.
 * @param {string} piece
 */
function tile(piece) {
  const i = pieces.indexOf(piece);
  return /** @type {const} */ ([i % 6, Math.floor(i / 6)]);
}

/** @param {string} piece */
export function figure(piece) {
  const [col, row] = tile(piece);
  const el = node("span", "", "piece");
  el.style.backgroundPosition = `${col * 20}% ${row * 100}%`;
  return el;
}

/**
 * Draws a position, from the side at the bottom of the page.
 * @param {string} fen
 * @param {((square: string) => unknown) | null} [click] Makes the squares buttons.
 * @param {{ changes?: Correction[] | null, marked?: (string | null)[], target?: HTMLElement }} [options]
 *   The squares to put right, those that stand out, and where to draw.
 */
export function draw(fen, click, { changes, marked = [], target = board } = {}) {
  const position = squares(fen);
  target.replaceChildren();
  for (let i = 0; i < 64; i++) {
    const j = store.reversed ? 63 - i : i,
      x = j % 8,
      y = Math.floor(j / 8),
      name = "abcdefgh"[x] + (8 - y),
      piece = position[j];
    const el = node(click ? "button" : "div", "", "square");
    if (piece !== " ") el.append(figure(piece));
    el.classList.toggle("dark", Boolean((x + y) % 2));
    el.classList.toggle("changed", !!changes?.some((c) => c.square === name));
    el.classList.toggle("selected", marked.includes(name));
    el.setAttribute("aria-label", `${name} ${piece}`);
    if (click) el.onclick = () => run(() => click(name));
    if (i % 8 === 0) el.append(node("small", name[1]));
    if (i > 55) el.append(node("small", name[0], "file"));
    target.append(el);
  }
}

/** @param {Correction[]} changes */
export const correctionText = (changes) =>
  changes.map(({ piece, square }) => `${piece === " " ? "×" : piece} ${square}`).join(" · ");

/**
 * The game's moves, each a button to its position.
 * @param {Chess} game
 * @param {(ply: number) => unknown} go
 * @param {number} ply The one shown.
 */
export function moveList(game, go, ply) {
  const list = node("div", "", "moves");
  for (const [i, move] of game.history({ verbose: true }).entries()) {
    if (move.color === "w" || i === 0) list.append(node("small", `${move.before.split(" ")[5]}.`));
    if (i === 0 && move.color === "b") list.append(node("span"));
    list.append(button(move.san, () => go(i + 1), quiet(i + 1 === ply)));
  }
  return list;
}

/** What `prompt` answers for a pawn's promotion: a piece's letter, or nothing. */
export const askPromotion = () => prompt("Q R B N", "Q")?.toLowerCase();

/** @param {HTMLCanvasElement} canvas */
export const paper = (canvas) => /** @type {CanvasRenderingContext2D} */ (canvas.getContext("2d"));

/**
 * Offers the position as a picture.
 * @param {string} fen
 * @param {Arrow[]} [arrows]
 */
export async function diagram(fen, arrows = []) {
  const position = squares(fen);
  const sprite = new Image();
  sprite.src = "/pieces.svg";
  await sprite.decode();
  const canvas = node("canvas");
  canvas.width = canvas.height = 800;
  const ctx = paper(canvas);
  const style = getComputedStyle(document.documentElement);
  const dark = style.getPropertyValue("--dark-square").trim();
  const light = style.getPropertyValue("--light-square").trim();
  for (let i = 0; i < 64; i++) {
    const x = i % 8,
      y = Math.floor(i / 8),
      piece = position[store.reversed ? 63 - i : i];
    ctx.fillStyle = (x + y) % 2 ? dark : light;
    ctx.fillRect(x * 100, y * 100, 100, 100);
    if (piece === " ") continue;
    const [col, row] = tile(piece);
    ctx.drawImage(sprite, col * 100, row * 100, 100, 100, x * 100, y * 100, 100, 100);
  }
  drawArrows(ctx, store.reversed, arrows);
  canvas.toBlob((blob) => {
    if (blob) download("FemtoChess.png", blob, "image/png");
  });
}
