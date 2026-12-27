import { board, button, download, node, quiet, run } from "./dom.js";
import { t } from "./locale.js";
import { squares } from "./position.js";
import { store } from "./store.js";
import { drawArrows } from "./variations.js";

/** @import { Chess } from "./chess.js" */
/** @import { Correction } from "./position.js" */
/** @import { Arrow } from "./variations.js" */

export const pieces = "KQRBNPkqrbnp";

/** @param {number} seconds */
export const clockText = (seconds) =>
  `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

/** @param {string} piece */
export function pieceLabel(piece) {
  const names = /** @type {const} */ ([
    "piece-king",
    "piece-queen",
    "piece-rook",
    "piece-bishop",
    "piece-knight",
    "piece-pawn",
  ]);
  const index = pieces.indexOf(piece);
  if (index < 0) return t("empty-square");
  return `${t(index < names.length ? "white" : "black")}, ${t(names[index % names.length])}`;
}

/**
 * Keep the whole board one Tab stop. Arrows follow the displayed orientation.
 * @param {HTMLElement} target
 * @param {HTMLElement} cell
 * @param {number} i
 */
function keyboard(target, cell, i) {
  cell.onfocus = () => {
    const previous = target.querySelector('[tabindex="0"]');
    if (previous instanceof HTMLElement) previous.tabIndex = -1;
    cell.tabIndex = 0;
  };
  cell.onkeydown = (event) => {
    if (event.altKey || event.metaKey || event.ctrlKey) return;
    const destinations = {
      ArrowLeft: i % 8 ? i - 1 : i,
      ArrowRight: i % 8 === 7 ? i : i + 1,
      ArrowUp: Math.max(i - 8, i % 8),
      ArrowDown: Math.min(i + 8, 56 + (i % 8)),
      Home: 0,
      End: 63,
    };
    if (!Object.hasOwn(destinations, event.key)) return;
    event.preventDefault();
    const next =
      target.children[destinations[/** @type {keyof typeof destinations} */ (event.key)]];
    if (next instanceof HTMLElement) next.focus();
  };
}

/**
 * Where a piece is on pieces.svg, two rows of six (Cburnett's figures): the live board, the
 * thumbnails, the editor's palette and the exported pictures all use it.
 * @param {string} piece
 */
export function tile(piece) {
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
 * @param {{ changes?: Correction[] | null, marked?: (string | null)[], target?: HTMLElement, reversed?: boolean }} [options]
 *   The squares to put right, those that stand out, and where to draw.
 */
export function draw(
  fen,
  click,
  { changes, marked = [], target = board, reversed = store.reversed } = {},
) {
  const position = squares(fen);
  const active = target.querySelector(".square:focus");
  const resume = active ?? target.querySelector('[tabindex="0"]');
  const cursor = resume?.getAttribute("data-square");
  target.replaceChildren();
  if (target === board) {
    target.setAttribute("role", "group");
    target.setAttribute("aria-label", t("chessboard"));
  }
  for (let i = 0; i < 64; i++) {
    const j = reversed ? 63 - i : i,
      x = j % 8,
      y = Math.floor(j / 8),
      name = "abcdefgh"[x] + (8 - y),
      piece = position[j];
    const el = node(click ? "button" : "div", "", "square");
    if (piece !== " ") el.append(figure(piece));
    el.classList.toggle("dark", Boolean((x + y) % 2));
    el.classList.toggle("changed", !!changes?.some((c) => c.square === name));
    el.classList.toggle("selected", marked.includes(name));
    el.dataset.square = name;
    el.dataset.piece = piece;
    el.setAttribute("aria-label", `${name} ${pieceLabel(piece)}`);
    if (click) {
      el.tabIndex = (cursor ? name === cursor : i === 0) ? 0 : -1;
      el.setAttribute("aria-pressed", String(marked.includes(name)));
      keyboard(target, el, i);
      el.onclick = () => run(() => click(name));
    } else el.setAttribute("role", "img");
    if (i % 8 === 0) el.append(node("small", name[1]));
    if (i > 55) el.append(node("small", name[0], "file"));
    target.append(el);
    if (click && active && name === cursor) el.focus({ preventScroll: true });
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
 * @param {Arrow[]} arrows
 * @param {string[]} [marks]
 */
export function overlay(arrows, marks = []) {
  board.querySelector("canvas")?.remove();
  if (!arrows.length && !marks.length) return;
  const canvas = node("canvas");
  canvas.width = canvas.height = 800;
  drawArrows(paper(canvas), store.reversed, arrows, marks);
  board.append(canvas);
}

/**
 * @param {string} fen
 * @param {Arrow[]} [arrows]
 * @param {string[]} [marks]
 */
export async function diagram(fen, arrows = [], marks = []) {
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
  drawArrows(ctx, store.reversed, arrows, marks);
  canvas.toBlob((blob) => {
    if (blob) download("FemtoChess.png", blob, "image/png");
  });
}
