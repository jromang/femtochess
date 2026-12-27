// One sample per main-line position, starting before the first move.
// Keep the original PGN (comments, NAGs and branches) out of the analysis.
export const maxPlies = 512;

/** @import { Move } from "./chess.js" */
/** @import { Verdict } from "./api-types.d.ts" */
/** @import { MessageId } from "./locale.js" */
/** @typedef {{ share: number, score?: string, best?: string | null }} Point White's chances at a ply. */
/** @typedef {{ ply: number, loss: number }} Turn */

/**
 * @param {Move[]} moves
 * @param {Point[]} points
 * @returns {Turn[]}
 */
export function turningPoints(moves, points) {
  const losses = [];
  for (let i = 1; i < points.length; i++) {
    const move = moves[i - 1];
    const loss = (points[i - 1].share - points[i].share) * (move.color === "w" ? 1 : -1);
    if (loss >= 0.12) losses.push({ ply: i, loss });
  }
  return losses.sort((a, b) => b.loss - a.loss).slice(0, 5);
}

/**
 * @param {number} fraction
 * @param {number} count
 */
export function plyAt(fraction, count) {
  return Math.round(Math.max(0, Math.min(1, fraction)) * count);
}

/**
 * @param {CanvasRenderingContext2D} ctx
 * @param {Point[]} points
 * @param {number} count
 * @param {number} selected
 * @param {Turn[]} turns
 */
export function plot(ctx, points, count, selected, turns) {
  const { width: w, height: h } = ctx.canvas;
  const x = (/** @type {number} */ i) => (i * w) / count,
    y = (/** @type {number} */ i) => 8 + (1 - points[i].share) * (h - 16);
  const style = getComputedStyle(document.documentElement);
  const line = style.getPropertyValue("--plot-line").trim();
  ctx.fillStyle = style.getPropertyValue("--light-square");
  ctx.fillRect(0, 0, w, h);
  ctx.fillStyle = style.getPropertyValue("--plot-dark");
  ctx.fillRect(0, h / 2, w, h / 2);
  if (points.length) {
    ctx.beginPath();
    ctx.moveTo(0, h / 2);
    for (let i = 0; i < points.length; i++) ctx.lineTo(x(i), y(i));
    ctx.lineTo(x(points.length - 1), h / 2);
    ctx.fillStyle = `${line}66`;
    ctx.fill();
    ctx.beginPath();
    for (let i = 0; i < points.length; i++) ctx.lineTo(x(i), y(i));
    ctx.lineWidth = 5;
    ctx.strokeStyle = line;
    ctx.stroke();
  }
  ctx.fillStyle = "#dc651d";
  for (const { ply } of turns) {
    ctx.beginPath();
    ctx.arc(x(ply), y(ply), 8, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.fillStyle = "#4a8fe5";
  ctx.fillRect(Math.min(w - 4, Math.max(0, x(selected) - 2)), 0, 4, h);
  if (points[selected]) {
    ctx.beginPath();
    ctx.arc(x(selected), y(selected), 9, 0, Math.PI * 2);
    ctx.fill();
    ctx.lineWidth = 3;
    ctx.strokeStyle = "#fff";
    ctx.stroke();
  }
}

// The device keeps only the current position. Wait for a trial's number before
// cancelling so a late reply cannot orphan a job or cancel another browser.
/**
 * What the board is asked, one position at a time.
 * @typedef {object} Analyst
 * @property {(fen: string, trial: number | null) => Promise<number>} review Judges a position, in
 *   place of the trial before. Answers its number.
 * @property {(trial: number) => Promise<Verdict | null>} verdict Nothing while it thinks.
 * @property {(trial: number) => Promise<unknown>} end
 */

/**
 * @param {string[]} positions
 * @param {Point[]} points Completed as the samples come.
 * @param {Analyst} analyst
 * @param {AbortSignal} signal
 * @param {() => void} redraw
 * @returns {Promise<MessageId>} How it ended.
 */
export async function analyseGame(positions, points, analyst, signal, redraw) {
  /** @type {number | null} */
  let trial = null;
  try {
    while (!signal.aborted && points.length < positions.length) {
      trial = await analyst.review(positions[points.length], trial);
      while (!signal.aborted) {
        const verdict = await analyst.verdict(trial);
        if (signal.aborted) break;
        if (verdict) {
          const { share, score, best } = verdict;
          if (share === null) return "no-analysis-available";
          points.push({ share, score, best });
          redraw();
          break;
        }
        await new Promise((resolve) => setTimeout(resolve, 200));
      }
    }
    return signal.aborted ? "analysis-stopped" : "analysis-complete";
  } finally {
    if (trial !== null) await analyst.end(trial);
  }
}
