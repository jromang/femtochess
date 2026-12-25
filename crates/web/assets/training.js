import { Chess } from "./chess.js";
import { corrections } from "./position.js";
import { turningPoints } from "./review.js";

/** @import { Move } from "./chess.js" */
/** @import { Sensors } from "./position.js" */
/** @import { Point } from "./review.js" */
/** @typedef {{ key: string, fen: string, player: string, answer: string, san: string }} Exercise */
/** @typedef {{ tries: number, correct: number, missed: boolean }} Score */
/** @typedef {Record<string, Score>} Scores By the exercise's key. */
/** @typedef {Record<string, string | undefined>} Headers */

// The identity is the position where the player has to decide, with the
// side, castling rights and any legal en passant capture, but no clocks.
/**
 * @param {string} fen
 * @param {string} answer
 * @param {string} [player]
 * @param {string} [played]
 * @returns {Exercise | null}
 */
export function exercise(fen, answer, player, played) {
  try {
    const game = new Chess(fen);
    const key = game.fen().split(" ").slice(0, 4).join(" ");
    const move = game
      .moves({ verbose: true })
      .find(
        (m) =>
          m.lan === answer ||
          m.san.replace(/[+#]$/, "") === answer.replace(/0/g, "O").replace(/[+#!?.]+$/, ""),
      );
    if (!move || played === move.lan) return null;
    return {
      key,
      fen,
      player: String(player || "?").slice(0, 80),
      answer: move.lan,
      san: move.san,
    };
  } catch {
    return null;
  }
}

/**
 * @param {Move} move
 * @param {string} answer
 * @param {Headers} headers
 */
function fromMove(move, answer, headers) {
  return exercise(move.before, answer, headers[move.color === "w" ? "White" : "Black"], move.lan);
}

/** @param {string} comment */
export function tutorHint(comment) {
  return comment.match(/\b(?:Better|Mieux|Besser|Beter|Meglio|Mejor)\s*:\s*([^\s(]+)/i)?.[1];
}

/**
 * @param {Chess} game
 * @param {Headers} headers
 */
export function* tutorExercises(game, headers) {
  const hints = new Map();
  for (const { fen, comment } of game.getComments()) {
    const best = tutorHint(comment ?? "");
    if (best) hints.set(fen, best);
  }
  if (!hints.size) return;
  for (const move of game.history({ verbose: true })) {
    const answer = hints.get(move.after);
    if (!answer) continue;
    const item = fromMove(move, answer, headers);
    if (item) yield item;
  }
}

/**
 * @param {Move[]} moves
 * @param {Point[]} points
 * @param {Headers} headers
 */
export function reviewExercises(moves, points, headers) {
  return turningPoints(moves, points).flatMap(({ ply }) => {
    const best = points[ply - 1].best;
    const item = best && fromMove(moves[ply - 1], best, headers);
    return item ? [item] : [];
  });
}

// Keep one copy per position across reviews. Re-check local data before use.
/**
 * @param {unknown} existing What the browser kept.
 * @param {Exercise[]} added
 */
export function mergeReviews(existing, added) {
  /** @type {Map<string, Exercise>} */
  const all = new Map();
  for (const saved of Array.isArray(existing) ? existing.slice(-256) : []) {
    if (typeof saved?.fen !== "string" || typeof saved.answer !== "string") continue;
    const item = exercise(saved.fen, saved.answer, saved.player);
    if (item) all.set(item.key, item);
  }
  for (const item of added) {
    all.delete(item.key);
    all.set(item.key, item);
  }
  return [...all.values()].slice(-256);
}

/**
 * @param {Scores} history
 * @param {string} key
 * @param {boolean} solved
 * @returns {Scores}
 */
export function record(history, key, solved) {
  // One grade per attempt. Seeing the solution counts as a miss, even if
  // the player finds it on a second try. A fresh attempt can clear it.
  const prev = history[key];
  const next = {
    tries: (prev?.tries || 0) + 1,
    correct: (prev?.correct || 0) + Number(solved),
    missed: !solved,
  };
  const items = Object.entries(history)
    .filter(([id]) => id !== key)
    .slice(-511);
  return Object.fromEntries([...items, [key, next]]);
}

/**
 * @template {{ key: string }} T
 * @param {T[]} items
 * @param {Scores} history
 */
export function practiceOrder(items, history, repeatOnly = false) {
  /** @type {T[]} */
  const missed = [];
  /** @type {T[]} */
  const fresh = [];
  /** @type {T[]} */
  const done = [];
  for (const item of items) {
    const score = history[item.key];
    (score?.missed ? missed : score ? done : fresh).push(item);
  }
  return repeatOnly ? missed : [...missed, ...fresh, ...done];
}

// Check only a complete move submitted by the player. During a capture or
// castling the sensors can briefly show another legal position.
/**
 * @param {string} fen
 * @param {Sensors} sensors
 */
export function boardMoves(fen, sensors) {
  if (!sensors.actual && !sensors.occupied) return [];
  return new Chess(fen)
    .moves({ verbose: true })
    .filter((m) => corrections(m.after, sensors).length === 0)
    .map((m) => m.lan);
}
