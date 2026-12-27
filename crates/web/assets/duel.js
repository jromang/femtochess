import { Chess } from "./chess.js";
import { Refusal } from "./errors.js";

/** @import { VintageMachine, VintageReply, VintageTurn } from "./api-types.d.ts" */
/** @typedef {{ fen: string, lines: string, control: string }} Setup */
/** @typedef {{ setup: Setup, turns: VintageReply[] }} Sheet */
/** @typedef {Record<VintageMachine, string>} Names */
/** @typedef {"duel-flag" | "duel-resigns" | "duel-limit" | "game-over"} Finish */
/** @typedef {{ result: "1-0" | "0-1" | "1/2-1/2", reason: Finish }} Outcome */

export const pair = /** @type {const} */ (["microchess", "turochamp"]);
export const controls = [
  { seconds: 60, increment: 0 },
  { seconds: 180, increment: 2 },
  { seconds: 300, increment: 3 },
];
/** @param {typeof controls[number]} clock */
export const timeControl = (clock) => `${clock.seconds}+${clock.increment}`;

// Bound both the line sent to the device and the work of replaying a saved match.
const maxPlies = 256;
const maxOpenings = 3;
export const defaults = {
  fen: new Chess().fen(),
  lines: "e4 e5 Nf3 Nc6 Bc4\nd4 d5 c4\ne4 c5",
  control: timeControl(controls[1]),
};

/** @param {string} fen @param {string} line */
function opening(fen, line) {
  let game;
  try {
    if (typeof fen !== "string" || fen.length > 128 || fen.split(/\s+/).length !== 6)
      throw new Refusal("invalid-position");
    game = new Chess(fen);
  } catch (cause) {
    throw new Refusal("invalid-position", { cause });
  }
  const tokens = line.trim() ? line.trim().split(/\s+/) : [];
  if (tokens.length > 20) throw new Refusal("invalid-moves");
  try {
    for (const token of tokens) {
      if (game.isGameOver()) throw new Refusal("game-over");
      game.move(token, { strict: true });
    }
  } catch (cause) {
    throw new Refusal("invalid-moves", { cause });
  }
  if (game.isGameOver()) throw new Refusal("game-over");
  return game;
}

/** @param {Chess} game @param {VintageReply} reply */
export function playReply(game, reply) {
  const { best, elapsedMs } = reply;
  if (!Number.isSafeInteger(elapsedMs) || elapsedMs < 0 || elapsedMs > 0xffffffff)
    throw new Refusal("vintage-failure");
  if (best === null) return null;
  if (typeof best !== "string" || !/^[a-h][1-8][a-h][1-8][qrbn]?$/.test(best))
    throw new Refusal("vintage-failure");
  try {
    const move = game.move({ from: best.slice(0, 2), to: best.slice(2, 4), promotion: best[4] });
    // chess.js ignores a promotion attached to an ordinary move.
    if (move.lan !== best) {
      game.undo();
      throw new Refusal("vintage-failure");
    }
    return move;
  } catch (cause) {
    throw new Refusal("vintage-failure", { cause });
  }
}

class Round {
  /** @param {Setup} setup @param {string} line @param {number} index @param {typeof controls[number]} clock */
  constructor(setup, line, index, clock) {
    this.fen = setup.fen;
    this.game = opening(setup.fen, line);
    this.moves = this.game.history({ verbose: true }).map((move) => move.lan);
    this.openingPlies = this.moves.length;
    this.players = { w: pair[index % 2], b: pair[1 - (index % 2)] };
    this.left = { w: clock.seconds * 1000, b: clock.seconds * 1000 };
    this.increment = clock.increment * 1000;
    /** @type {Outcome | null} */
    this.outcome = null;
    this.last = line;
  }

  /** @param {VintageMachine} [machine] @returns {VintageTurn} */
  request(machine = this.players[this.game.turn()]) {
    return { machine, fen: this.fen, moves: this.moves.join(" "), openingPlies: this.openingPlies };
  }

  /** @param {VintageReply} reply */
  record(reply) {
    if (this.outcome) throw new Refusal("game-over");
    const side = this.game.turn();
    const move = playReply(this.game, reply);
    this.left[side] = Math.max(0, this.left[side] - reply.elapsedMs);
    if (!this.left[side] || !move) {
      if (move) this.game.undo();
      this.outcome = {
        result: side === "w" ? "0-1" : "1-0",
        reason: this.left[side] ? "duel-resigns" : "duel-flag",
      };
      return;
    }
    this.left[side] += this.increment;
    this.moves.push(move.lan);
    this.last = move.san;
    if (this.game.isCheckmate()) {
      this.outcome = { result: side === "w" ? "1-0" : "0-1", reason: "game-over" };
    } else if (this.game.isDraw() || this.moves.length >= maxPlies) {
      this.outcome = { result: "1/2-1/2", reason: this.game.isDraw() ? "game-over" : "duel-limit" };
    }
  }
}

export class Match {
  /** @param {Setup} setup */
  constructor({ fen, lines, control }) {
    const clock = controls.find((c) => timeControl(c) === control);
    if (!clock || typeof lines !== "string" || lines.length > 512)
      throw new Refusal("invalid-record");
    this.lines = lines.trim().split(/\n+/);
    if (this.lines.length > maxOpenings) throw new Refusal("invalid-moves");
    this.setup = { fen, lines, control };
    this.clock = clock;
    this.rounds = this.lines.flatMap((line, i) =>
      [0, 1].map((offset) => new Round(this.setup, line, 2 * i + offset, clock)),
    );
    /** @type {VintageReply[]} */
    this.turns = [];
    this.finished = 0;
  }

  get current() {
    return this.rounds[Math.min(this.finished, this.rounds.length - 1)];
  }
  get done() {
    return this.finished === this.rounds.length;
  }

  /** @param {VintageReply} reply */
  record(reply) {
    const round = this.current;
    round.record(reply);
    this.turns.push({ best: reply.best, elapsedMs: reply.elapsedMs });
    if (round.outcome) this.finished++;
  }

  /** @returns {Sheet} */
  sheet() {
    return { setup: this.setup, turns: this.turns };
  }

  /** Reconstruct results, colours and clocks from moves, never from stored totals.
   * @param {Sheet} sheet */
  static restore(sheet) {
    try {
      if (!Array.isArray(sheet.turns) || sheet.turns.length > maxPlies * maxOpenings * 2)
        throw new Refusal("invalid-record");
      const match = new Match(sheet.setup);
      for (const reply of sheet.turns) match.record(reply);
      return match;
    } catch (cause) {
      throw new Refusal("invalid-record", { cause });
    }
  }

  standings() {
    const points = { microchess: 0, turochamp: 0 };
    for (const { players, outcome } of this.rounds) {
      if (!outcome) break;
      const white = outcome.result === "1-0" ? 1 : outcome.result === "0-1" ? 0 : 0.5;
      points[players.w] += white;
      points[players.b] += 1 - white;
    }
    return pair
      .map((machine) => ({ machine, points: points[machine] }))
      .sort((a, b) => b.points - a.points);
  }

  /** @param {Names} names @param {string} event */
  pgn(names, event) {
    return `${this.rounds
      .slice(0, this.finished + 1)
      .map(({ game, players, outcome }, i) => {
        game.setHeader("Event", event);
        game.setHeader("Round", String(i + 1));
        game.setHeader("White", names[players.w]);
        game.setHeader("Black", names[players.b]);
        game.setHeader("TimeControl", this.setup.control);
        game.setHeader("Result", outcome?.result ?? "*");
        if (outcome)
          game.setHeader(
            "Termination",
            outcome.reason === "duel-flag"
              ? "time forfeit"
              : outcome.reason === "duel-limit"
                ? "adjudication"
                : "normal",
          );
        return game.pgn();
      })
      .join("\n\n")}\n`;
  }
}
