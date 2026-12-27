import { command, seen } from "../api.js";
import { askPromotion, diagram, draw, paper } from "../board.js";
import { Chess } from "../chess.js";
import {
  board,
  button,
  choose,
  comparisonTable,
  joined,
  node,
  notice,
  panel,
  quiet,
  report,
  row,
} from "../dom.js";
import { locale, t } from "../locale.js";
import { sideToMove } from "../position.js";
import { navigate, showBoard, showTab, underway } from "../router.js";
import { game, isOwner, store } from "../store.js";
import { branch, comparisonRows, drawArrows, notation, root } from "../variations.js";
import { EnginePanels } from "./engines.js";
import { eloRange, PersonalExplorer } from "./explorer.js";
import { startReview } from "./replay.js";

/** @import { Comparison, Exploration } from "../api-types.d.ts" */
/** @import { Square } from "../chess.js" */
/** @import { Arrow, Tried } from "../variations.js" */

const BEST = "#006bbddd";
const DRAWN = "#c4450cdd";
const MAX_ARROWS = 8;

/** When the board is asked again, in milliseconds. */
const DELAY = { settled: 180, stale: 120, busy: 450, idle: 3000 };

/**
 * Tries moves from a position, while the game is paused.
 * @param {string} fen
 * @param {boolean} [personal] Whether to show the player's own games at once.
 */
export function exploreVariations(fen, personal = false) {
  if (underway.endExploration || !isOwner()) return;
  if (!game().paused && !confirm(t("pause-to-explore"))) return;
  return new Variations(fen).open(personal);
}

/**
 * Asks the board about one position at a time. Changes, polls and the end follow one another, and
 * only the newest position matters.
 */
class Inquiry {
  /** Of the positions: an answer about an older one is dropped. */
  epoch = 0;
  /** The position that the board works on. */
  sent = -1;
  closed = false;
  /** @type {number | null} The board's number for its work. */
  trial = null;
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  timer;
  /** @type {Promise<number> | null} The request under way: the delay before the next. */
  pending = null;

  /**
   * @param {() => { fen: string, moves: string, computers: string[], compare: Comparison | null }} question
   * @param {(data: Exploration) => void} show
   */
  constructor(question, show) {
    this.anchor = seen();
    /** Whether the game was paused, when the player agreed to explore. */
    this.paused = game().paused;
    this.question = question;
    this.show = show;
  }

  /** The position changed. It may change again at once: wait a little. */
  renew() {
    this.epoch++;
    if (!this.pending) this.schedule(DELAY.settled);
  }

  async update() {
    const { anchor, epoch } = this;
    if (this.sent !== epoch || this.trial === null) {
      const { trial, paused } = this;
      const confirmed = { paused };
      this.trial = await command({ explore: { trial, ...this.question(), confirmed } }, anchor);
      this.sent = epoch;
    }
    if (this.isStale()) return DELAY.stale;
    const data = await command({ exploreStatus: { trial: this.trial } }, anchor);
    if (this.isStale()) return DELAY.stale;
    this.show(data);
    return data.busy ? DELAY.busy : DELAY.idle;
  }

  isStale() {
    return this.closed || this.sent !== this.epoch;
  }

  /** @param {number} delay */
  schedule(delay) {
    clearTimeout(this.timer);
    this.timer = setTimeout(async () => {
      this.pending = this.update();
      try {
        const next = await this.pending;
        if (!this.closed) this.schedule(next);
      } catch (error) {
        if (this.closed) console.warn(error);
        else {
          report(error);
          await navigate("Play");
        }
      } finally {
        this.pending = null;
      }
    }, delay);
  }

  /** @param {boolean} resume Whether the board may go back to the game. */
  async end(resume) {
    this.closed = true;
    clearTimeout(this.timer);
    if (!resume) return;
    // The last position may still be awaiting its number.
    try {
      await this.pending;
      const { anchor, trial } = this;
      if (trial !== null) await command({ endTrial: { trial } }, anchor);
    } catch (error) {
      report(error);
    }
  }
}

class Variations {
  /** @type {string | null} */
  lastReport = null;
  /** @type {string | null} The square a move leaves, or an arrow. */
  pick = null;
  /** @type {string | null} The engine's move. */
  best = null;
  /** Whether a click draws arrows. */
  annotate = false;
  /** Whether the engine, Maia and the played games are compared. */
  compare = false;
  elo = 1600;
  /** Whether the played games are only those of the same rating. */
  band = false;

  /** @param {string} fen */
  constructor(fen) {
    this.tree = root(fen);
    /** @type {Tried} */
    this.current = this.tree;
    this.engines = new EnginePanels(
      () => this.go(this.current),
      (move) => this.move(move),
      (move) => {
        this.best = move;
        this.overlay();
      },
    );
    this.inquiry = new Inquiry(
      () => ({
        fen: this.tree.fen,
        moves: this.history(),
        computers: this.engines.selected(),
        compare: this.compare ? { elo: this.elo, band: this.band } : null,
      }),
      (data) => this.show(data),
    );
    this.library = new PersonalExplorer(
      (uci) => this.move(uci),
      (pgn, ply) => this.replay(pgn, ply),
    );
    this.report = node("div", "", "report");
    this.path = row();
    this.path.classList.add("trail");
    this.next = row();
    this.back = button(t("back"), () => this.go(this.current.parent ?? this.tree));
    this.filters = this.makeFilters();
  }

  history() {
    const path = [];
    for (let n = this.current; n.parent; n = n.parent) {
      if (n.uci) path.unshift(n.uci);
    }
    return path.join(" ");
  }

  /** @param {boolean} personal */
  open(personal) {
    const { inquiry, library } = this;
    showBoard();
    showTab("Analyse");
    underway.refresh = null;
    underway.endExploration = async (resume) => {
      underway.endExploration = null;
      panel.replaceChildren();
      board.replaceChildren();
      await inquiry.end(resume);
    };
    panel.replaceChildren(
      row(
        button(t("return-to-game"), () => navigate("Play"), ""),
        this.back,
        button(t("flip"), () => {
          store.reversed = !store.reversed;
          this.paint();
        }),
      ),
      row(
        this.switch(t("arrows"), (on) => {
          this.annotate = on;
          this.pick = null;
          this.paint();
        }),
        button(t("clear-arrows"), () => {
          this.current.arrows = [];
          this.pick = null;
          this.paint();
        }),
        button("PNG", () => diagram(this.current.fen, this.arrows())),
        this.switch(t("compare-moves"), (on) => {
          this.compare = on;
          this.filters.hidden = !on;
          this.go(this.current);
        }),
        this.switch(t("compare-engines"), (on) => this.engines.toggle(on)),
        library.toggle,
      ),
      this.filters,
      this.engines.choices,
      this.path,
      this.next,
      library.box,
      this.report,
    );
    this.go(this.tree);
    inquiry.schedule(0);
    if (personal) return library.open(true);
  }

  /**
   * A button that stays pressed.
   * @param {string} text
   * @param {(on: boolean) => void} change
   */
  switch(text, change) {
    const toggle = button(text, () => {
      const on = toggle.getAttribute("aria-pressed") !== "true";
      toggle.setAttribute("aria-pressed", String(on));
      toggle.classList.toggle("active", on);
      change(on);
    });
    toggle.setAttribute("aria-pressed", "false");
    return toggle;
  }

  makeFilters() {
    const filters = row(
      choose(
        t("maia-elo"),
        Array.from({ length: 21 }, (_, i) => [600 + 100 * i, String(600 + 100 * i)]),
        this.elo,
        (value) => {
          this.elo = Number(value);
          this.go(this.current);
        },
      ).label,
      choose(
        t("played-games"),
        [
          ["all", t("all-ratings")],
          ["band", t("same-elo-band")],
        ],
        "all",
        (value) => {
          this.band = value === "band";
          this.go(this.current);
        },
      ).label,
    );
    filters.hidden = true;
    return filters;
  }

  /**
   * @param {string} pgn
   * @param {number} ply
   */
  async replay(pgn, ply) {
    if (!this.inquiry.paused && !confirm(t("leave-exploration"))) return;
    await underway.endExploration?.(true);
    if (store.tab === "Analyse" && isOwner()) startReview(pgn, ply);
  }

  // ---- The board ----

  /** @returns {Arrow[]} */
  arrows() {
    /** @type {Arrow[]} */
    const drawn = this.current.arrows.map((move) => [move, DRAWN]);
    return this.best ? [[this.best, BEST], ...drawn] : drawn;
  }

  overlay() {
    board.querySelector("canvas")?.remove();
    const arrows = this.arrows();
    if (!arrows.length) return;
    const canvas = node("canvas");
    canvas.width = canvas.height = 800;
    drawArrows(paper(canvas), store.reversed, arrows);
    board.append(canvas);
  }

  paint() {
    draw(this.current.fen, (square) => this.click(square), { marked: [this.pick] });
    this.overlay();
  }

  /** @param {string} square */
  click(square) {
    const from = this.pick;
    this.pick = from ? null : square;
    if (from && from !== square) {
      if (this.annotate) this.arrow(from + square);
      else {
        const { type } = new Chess(this.current.fen).get(/** @type {Square} */ (from)) ?? {};
        const promotes = type === "p" && /[18]$/.test(square);
        const piece = promotes ? askPromotion() : "";
        if (!promotes || piece) return this.move(from + square + piece);
      }
    }
    this.paint();
  }

  /** Draws an arrow, or removes it. @param {string} move */
  arrow(move) {
    const { arrows } = this.current;
    const at = arrows.indexOf(move);
    if (at >= 0) arrows.splice(at, 1);
    else if (arrows.length < MAX_ARROWS) arrows.push(move);
    else notice(t("clear-arrows"));
  }

  /** @param {string} uci */
  move(uci) {
    let target;
    try {
      target = branch(this.tree, this.current, uci);
    } catch {
      // Not a legal move.
      this.paint();
      return notice(t("try-again"));
    }
    if (!target) return notice(t("variation-limit-reached"));
    this.go(target);
  }

  /** @param {Tried} target */
  go(target) {
    this.lastReport = null;
    this.current = target;
    this.engines.reset();
    this.library.update(target.fen);
    this.best = this.pick = null;
    this.paint();
    this.back.disabled = target === this.tree;
    const trail = [];
    for (let n = target; n.parent; n = n.parent) {
      const step = n;
      trail.unshift(button(n.label ?? "", () => this.go(step), quiet(n === target)));
    }
    this.path.replaceChildren(...trail);
    this.path.scrollLeft = this.path.scrollWidth;
    this.next.replaceChildren(
      ...target.children.map((n) => button(`↳ ${n.label}`, () => this.go(n))),
    );
    this.report.replaceChildren(node("small", t("analysing")));
    this.inquiry.renew();
  }

  // ---- What the board says ----

  /** @param {Exploration} data */
  show(data) {
    const { fen } = this.current;
    this.library.update(fen, data);
    // Keep keyboard focus on a line when the periodic poll has nothing new.
    const signature = JSON.stringify(data);
    if (signature === this.lastReport) return;
    this.lastReport = signature;
    const focused = this.report.querySelector(".engine-line input:focus");
    const lines = this.engines.render(data, fen);
    const { report, best } = this;
    report.replaceChildren(node("strong", joined(t(sideToMove(fen)), data.opening)));
    if (this.compare && !data.gameOver) report.append(...this.comparison(data));
    report.append(lines);
    const active = lines.querySelector("input:checked");
    if (focused && active instanceof HTMLElement) active.focus({ preventScroll: true });
    if (data.busy) report.append(node("small", t("analysing")));
    else if (!best && (!this.compare || data.gameOver)) {
      const over = new Chess(fen).isGameOver();
      report.append(node("small", t(over ? "game-over" : "no-analysis-available")));
    }
    if (data.moves.length) report.append(...this.played(data));
  }

  /** The moves of the opening tree's games. @param {Exploration} data */
  played({ moves }) {
    const { fen } = this.current;
    const legend = joined(t("opening"), t("wins-draws-losses"), t(sideToMove(fen)));
    const rows = moves.flatMap(({ uci, wins, draws, losses, rating }) => {
      const san = notation(fen, [uci]);
      if (!san) return [];
      const results = [wins, draws, losses].join(" / ");
      const text = `${san}  ${joined(results, rating && `Elo ${rating}`)}`;
      return [button(text, () => this.move(uci))];
    });
    return [node("small", legend), ...rows];
  }

  /** The candidate moves, as each source rates them. @param {Exploration} data */
  comparison(data) {
    const { sample, source } = data;
    const { table, body } = comparisonTable([t("move"), source, `Maia ${data.elo}`, t("played")]);
    for (const { uci, score, probability, frequency, count } of comparisonRows(data)) {
      const san = notation(this.current.fen, [uci]);
      if (!san) continue;
      const line = body.insertRow();
      line.insertCell().append(button(san, () => this.move(uci)));
      line.insertCell().textContent = score ?? "—";
      line.insertCell().textContent = percent(probability);
      const games = line.insertCell();
      games.textContent = percent(frequency);
      if (count != null) games.append(node("small", count.toLocaleString(locale)));
    }
    const missing = ` · ${t("unavailable")}`;
    const notes = [];
    if (sample) {
      const games = sample.games
        ? `${t("games")} ${sample.games.toLocaleString(locale)}`
        : t("no-games");
      notes.push(joined(sample.source, eloRange(sample.range) ?? t("all-ratings"), games));
    } else if (!data.sampleBusy) notes.push(t("played-games") + missing);
    if (!data.maiaBusy && !data.maia.length) notes.push(`Maia${missing}`);
    if (!data.busy && !data.lines.length) notes.push(source + missing);
    const parts = notes.map((text) => node("small", text));
    if (!table.querySelector("td")) return parts;
    const legend = joined(t("evaluation-for-white"), `— ${t("outside-the-selection")}`);
    return [...parts, table, node("small", legend)];
  }
}

/** @param {number | undefined} share */
const percent = (share) =>
  share?.toLocaleString(locale, { style: "percent", maximumFractionDigits: 1 }) ?? "—";
