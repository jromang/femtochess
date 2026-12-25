import { act } from "../api.js";
import { askPromotion, correctionText, draw } from "../board.js";
import { Chess } from "../chess.js";
import { $, button, joined, modal, node, notice, panel, row, title } from "../dom.js";
import { playerName, t } from "../locale.js";
import { corrections } from "../position.js";
import { attempt, currentPuzzle, goalTexts } from "../puzzles.js";
import { showBoard, underway } from "../router.js";
import { game, save, store } from "../store.js";
import { boardMoves, record } from "../training.js";
import { notation } from "../variations.js";

/** @import { Square } from "../chess.js" */
/** @import { Session } from "../puzzles.js" */
/** @import { Scores } from "../training.js" */

/**
 * Goes through a session's exercises, on the page or on the physical board. It repeats mistakes at
 * the end of the queue; an exercise gets a single grade, even if the player tries several moves
 * before solving it.
 * @param {{
 *   session: Session,
 *   player: string,
 *   history: Scores,
 *   back: () => unknown,
 *   checkpoint?: (session: Session) => void,
 * }} options `checkpoint` keeps a session to be resumed.
 */
export function playExercises(options) {
  store.tab = "Practice";
  showBoard();
  new Practice(options).show();
}

class Practice {
  /** Whether the moves are played on the physical board. */
  physical = false;
  /** Whether that board has shown the exercise's position: only then does a move count. */
  armed = false;
  finished = false;
  /** @type {string | null} The square a move leaves. */
  pick = null;
  /** What the physical board said when the panel was last drawn. */
  seen = "";

  /** @param {Parameters<typeof playExercises>[0]} options */
  constructor({ session, player, history, back, checkpoint }) {
    this.session = session;
    this.player = player;
    this.history = history;
    this.back = back;
    this.checkpoint = checkpoint;
    this.position = currentPuzzle(session);
    this.item = session.queue[0];
    this.message = node("p");
    this.message.setAttribute("role", "status");
    this.status = node("p", "", "muted");
    this.sensor = node("p", "", "muted");
    this.onScreen = button(t("on-screen"), () => this.leaveBoard());
    this.connect = button(t("physical-board"), () => this.useBoard());
    this.check = button(t("check-move"), () => this.checkMove());
    this.buttons = row();
  }

  get fen() {
    return this.position.fen();
  }

  /** The next exercise. */
  show() {
    const { session } = this;
    const { queue, total } = session;
    this.item = queue[0];
    this.position = currentPuzzle(session);
    this.pick = null;
    this.finished = this.armed = false;
    this.message.textContent = session.ply ? this.reply() : "";
    this.status.textContent = this.sensor.textContent = "";
    this.buttons.replaceChildren(
      button(t("show-solution"), () => this.submit(null)),
      this.onScreen,
      this.connect,
      this.check,
      button(t("back"), this.back),
    );
    const { goal } = this.item;
    panel.replaceChildren(
      node(
        "small",
        joined(
          playerName(this.player),
          t("train"),
          goal && t(goalTexts[goal]),
          total && `${total - queue.length + 1} / ${total}`,
        ),
      ),
      title(t(this.position.turn() === "w" ? "white" : "black")),
      this.message,
      this.status,
      this.sensor,
      this.buttons,
    );
    this.board();
    underway.refresh = () => this.refresh();
    this.redraw();
  }

  /** The move that the exercise has just answered. */
  reply() {
    return `${t("reply")} · ${this.item.notation[this.session.ply - 1]}`;
  }

  /** @param {ReturnType<typeof corrections>} [changes] */
  board(changes) {
    draw(this.fen, (square) => this.click(square), { changes, marked: [this.pick] });
  }

  /** @param {string | null} lan The player's move, or nothing to see the solution. */
  submit(lan) {
    if (this.finished) return;
    this.pick = null;
    const { right, done, grade } = attempt(this.session, lan);
    if (grade !== undefined) this.history = record(this.history, this.item.key, grade);
    try {
      if (grade !== undefined) save(`practice.${this.player}`, this.history);
      this.checkpoint?.(this.session);
    } catch (error) {
      console.warn(error);
      notice(t("could-not-save-progress"));
    }
    if (done) return this.finish(right);
    if (right) this.position = currentPuzzle(this.session);
    this.message.textContent = right ? this.reply() : t("try-again");
    this.board();
    this.armed = false;
    this.redraw();
  }

  /** @param {boolean} right */
  finish(right) {
    const { item } = this;
    this.finished = true;
    const final = new Chess(item.fen);
    for (const move of item.line) final.move(move);
    const last = item.line.at(-1) ?? "";
    draw(final.fen(), null, { marked: [last.slice(0, 2), last.slice(2, 4)] });
    this.message.textContent = joined(
      t(right ? "correct" : "show-solution"),
      item.notation.join(" "),
    );
    const score = this.history[item.key];
    this.status.textContent = joined(
      playerName(this.player),
      score && `${score.correct} / ${score.tries}`,
      score?.missed && t("to-review"),
    );
    this.buttons.replaceChildren(
      ...(this.session.queue.length ? [button(t("next"), () => this.show(), "")] : []),
      button(t("back"), this.back),
    );
    this.sensor.textContent = this.physical ? t("restore-board") : "";
  }

  /** @param {string} square */
  click(square) {
    if (this.finished || this.physical) return;
    const from = this.pick;
    this.pick = from ? null : square;
    if (!from) return this.board();
    const choices = this.position
      .moves({ square: /** @type {Square} */ (from), verbose: true })
      .filter((m) => m.to === square);
    const promotion = choices.length > 1 ? askPromotion() : undefined;
    const selected = choices.find((m) => m.promotion === promotion);
    if (selected) return this.submit(selected.lan);
    this.board();
    if (from !== square) this.message.textContent = t("try-again");
  }

  // ---- The physical board ----

  async useBoard() {
    const { paused } = game();
    if (!paused && !confirm(t("pause-to-set-up"))) return;
    this.connect.disabled = true;
    try {
      await act("practice", undefined, { paused, confirmed: true });
      if (!this.connect.isConnected) return;
      this.physical = true;
      this.redraw();
    } finally {
      this.connect.disabled = false;
    }
  }

  leaveBoard() {
    this.physical = this.armed = false;
    this.sensor.textContent = "";
    this.board();
    this.redraw();
  }

  /** Whether a move made on the board can be read now. */
  listens() {
    const { paused, connected, practiceReady } = game();
    return this.physical && this.armed && paused && !!connected && !!practiceReady;
  }

  checkMove() {
    if (!this.listens()) return;
    const moves = boardMoves(this.fen, game());
    if (!moves.length) this.message.textContent = t("try-again");
    else if (moves.length === 1) this.submit(moves[0]);
    else this.askMove(moves);
  }

  /**
   * An occupancy sensor cannot identify the promotion piece or always distinguish captures. Offer
   * exactly the moves matching the sensors.
   * @param {string[]} moves
   */
  askMove(moves) {
    const choices = moves.map((uci) =>
      button(notation(this.fen, [uci]), () => {
        $("modal").close();
        const { check } = this;
        const same = () => String(boardMoves(this.fen, game())) === String(moves);
        if (!check.isConnected || check.disabled || !this.listens() || !same())
          return notice(t("try-again"));
        this.submit(uci);
      }),
    );
    modal(title(t("check-move")), row(...choices));
  }

  /** Draws the panel again, although the board said nothing new. */
  redraw() {
    this.seen = "";
    this.refresh();
  }

  refresh() {
    if (this.finished) return;
    const state = game();
    const { actual, occupied, paused, connected, practiceReady } = state;
    const seen = JSON.stringify([actual, occupied, paused, connected, practiceReady]);
    if (this.seen === seen) return;
    this.seen = seen;
    const available = connected && (actual || occupied);
    const ready = paused && available && practiceReady;
    this.onScreen.hidden = this.check.hidden = !this.physical;
    this.connect.hidden = this.physical || !available || !practiceReady;
    this.check.disabled = true;
    if (!this.physical) return;
    if (!ready) {
      this.armed = false;
      this.sensor.textContent = t(available ? "board-busy" : "board-disconnected");
      return;
    }
    const changes = corrections(this.fen, state);
    if (!changes.length) this.armed = true;
    this.check.disabled = !this.armed || !changes.length;
    this.sensor.textContent =
      (occupied ? `${t("occupancy-only")} ` : "") +
      (this.armed ? t("play-then-check") : correctionText(changes));
    if (!this.pick) this.board(this.armed ? [] : changes);
  }
}
