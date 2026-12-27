import { Chess } from "./chess.js";
import { practiceOrder } from "./training.js";

/** @import { MessageId } from "./locale.js" */
/** @import { Scores } from "./training.js" */
/** @typedef {"Find the move" | "Win" | "Defend"} Goal */
/** @typedef {{ fen: string, line: string[], notation: string[], goal?: Goal, key: string }} Task */
/** @typedef {Task & { goal: Goal, name?: string }} Puzzle */
/** @typedef {{ queue: Task[], ply: number, missed: boolean, total?: number, due?: number }} Session */
/** @typedef {Session & { total: number, due: number }} KeptSession */

// The goals, as the puzzles that the browser keeps name them, and what the player reads.
/** @type {Record<Goal, MessageId>} */
export const goalTexts = { "Find the move": "find-the-move", Win: "win", Defend: "defend" };
export const goals = /** @type {Goal[]} */ (Object.keys(goalTexts));
export const maxPuzzles = 128;
export const maxSession = 20;
// Includes the longest solution in the Novag Chess Teacher.
export const maxPlies = 21;

// A line starts and ends with the trainee. Store explicit promotion pieces,
// even for queens. Keep a distinct history for different lines from one FEN.
/**
 * @param {unknown} fen
 * @param {unknown} solution
 * @param {unknown} [wanted] The goal.
 * @returns {Puzzle}
 */
export function puzzle(fen, solution, wanted = goals[0]) {
  const goal = goals.find((known) => known === wanted);
  if (
    typeof fen !== "string" ||
    fen.length > 128 ||
    typeof solution !== "string" ||
    solution.length > 256 ||
    !goal
  )
    throw Error("Invalid puzzle");
  const game = new Chess(fen);
  const tokens = solution
    .replace(/\d+\.(?:\.\.)?/g, " ")
    .trim()
    .split(/\s+/);
  if (!tokens.length || tokens.length > maxPlies || !(tokens.length % 2))
    throw Error("Invalid solution");
  const key = game.fen().split(" ").slice(0, 4).join(" ");
  const line = [],
    notation = [];
  for (const token of tokens) {
    if (game.isGameOver()) throw Error("Game over");
    const move = game
      .moves({ verbose: true })
      .find(
        (m) =>
          m.lan === token ||
          m.san.replace(/[+#]$/, "") === token.replace(/0/g, "O").replace(/[+#]$/, ""),
      );
    if (!move) throw Error("Invalid solution");
    game.move(move);
    line.push(move.lan);
    notation.push(move.san);
  }
  if (goal === "Win" && game.isDraw()) throw Error("Invalid solution");
  return { fen, line, notation, goal, key: `${key} ${line.join(" ")}` };
}

export const endgames = [
  puzzle("7k/8/6K1/8/8/8/8/R7 w - - 0 1", "Ra8#", "Win"),
  puzzle("8/8/8/4k3/8/3p4/3K4/8 w - - 0 1", "Kxd3", "Defend"),
  puzzle("8/k1P5/2K5/8/8/8/8/8 w - - 0 1", "c8=R Ka6 Ra8#", "Win"),
];

/**
 * @param {Task[]} items
 * @param {Scores} history
 * @param {number} size
 * @returns {KeptSession | null}
 */
export function newSession(items, history, size, missedOnly = false, due = 0) {
  if (!Number.isInteger(size) || size < 1 || size > maxSession || !Number.isFinite(due))
    throw Error("Invalid session");
  const queue = practiceOrder(items, history, missedOnly).slice(0, size);
  if (!queue.length) return null;
  return { queue, total: queue.length, ply: 0, missed: false, due };
}

// Browser storage can outlive a change of collection. Resume a self-contained
// copy and reconstruct all legal moves instead of trusting stored grades or SAN.
/**
 * @param {any} value
 * @returns {KeptSession | null}
 */
export function restoreSession(value) {
  try {
    const { queue, total, ply, missed, due } = value;
    if (
      !Array.isArray(queue) ||
      !queue.length ||
      !Number.isInteger(total) ||
      total > maxSession ||
      queue.length > total ||
      !Number.isInteger(ply) ||
      ply < 0 ||
      ply % 2 ||
      typeof missed !== "boolean" ||
      !Number.isFinite(due)
    )
      return null;
    const items = queue.map(({ fen, line, goal }) => puzzle(fen, line.join(" "), goal));
    if (ply >= items[0].line.length) return null;
    return { queue: items, total, ply, missed, due };
  } catch {
    return null;
  }
}

/** @param {Session} session */
export function currentPuzzle(session) {
  const item = session.queue[0],
    game = new Chess(item.fen);
  for (const move of item.line.slice(0, session.ply)) game.move(move);
  return game;
}

// One grade per attempt. A wrong answer stays on screen. Only when the
// exercise ends is it queued for another attempt, keeping the queue bounded.
/**
 * @param {Session} session
 * @param {string | null} lan Nothing to see the solution.
 * @returns {{ right: boolean, done: boolean, grade?: boolean }}
 */
export function attempt(session, lan) {
  const { queue, ply, missed } = session;
  const item = queue[0];
  const right = lan === item.line[ply];
  const reveal = lan === null;
  const done = reveal || (right && ply + 1 === item.line.length);
  const grade = missed ? undefined : !right ? false : done ? true : undefined;
  if (done) {
    queue.shift();
    if (missed || !right) queue.push(item);
    session.ply = 0;
    session.missed = false;
  } else if (right) session.ply += 2;
  else session.missed = true;
  return { right, done, grade };
}
