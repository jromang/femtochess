import { command, seen } from "../api.js";
import { paper } from "../board.js";
import { button, joined, node, notice, quiet, row } from "../dom.js";
import { Denied, explain } from "../errors.js";
import { t } from "../locale.js";
import { numbered } from "../position.js";
import { analyseGame, maxPlies, plot, plyAt, turningPoints } from "../review.js";
import { navigate, underway } from "../router.js";
import { game, save, store, stored } from "../store.js";
import { mergeReviews, reviewExercises } from "../training.js";
import { notation } from "../variations.js";

/** @import { Move } from "../chess.js" */
/** @import { MessageId } from "../locale.js" */
/** @import { Analyst, Point, Turn } from "../review.js" */

/** The refusals that say that the board has something else to do. */
const YIELDS = ["staleGame", "staleTrial", "boardBusy"];

/** @type {Record<string, (ply: number, last: number) => number>} */
const KEYS = {
  ArrowLeft: (ply) => ply - 1,
  ArrowDown: (ply) => ply - 1,
  ArrowRight: (ply) => ply + 1,
  ArrowUp: (ply) => ply + 1,
  Home: () => 0,
  End: (_, last) => last,
};

/**
 * The analysis of a whole game, which the player starts, stops and resumes.
 * @param {Move[]} moves
 * @param {string} initial
 * @param {(ply: number) => void} go Shows a position of the game.
 * @param {Record<string, string>} headers
 */
export function gameAnalysis(moves, initial, go, headers) {
  if (moves.length > maxPlies) {
    const block = node("div", "", "game-analysis");
    block.append(node("small", t("analysis-too-long")));
    return { block, select: () => {} };
  }
  return new GameAnalysis(moves, initial, go, headers);
}

class GameAnalysis {
  /** @type {Point[]} One by position, as far as the analysis went. */
  points = [];
  selected = 0;
  /** How many positions the exercises kept were drawn from. */
  saved = 0;
  /** @type {MessageId | null} */
  message = null;
  /** @type {AbortController | null} The analysis under way. */
  controller = null;
  /** @type {Promise<void> | undefined} */
  task;

  /** @param {Parameters<typeof gameAnalysis>} args */
  constructor(...[moves, initial, go, headers]) {
    this.moves = moves;
    this.positions = [initial, ...moves.map((m) => m.after)];
    this.go = go;
    this.headers = headers;
    this.chart = this.makeChart();
    this.action = button(
      t("analyse-game"),
      () => (this.controller ? this.stop() : this.start()),
      "",
    );
    this.status = node("small");
    this.status.setAttribute("role", "status");
    this.detail = node("div");
    this.turns = node("div", "", "turns");
    this.add = button(t("add-to-training"), () => this.addExercises());
    this.block = node("div", "", "game-analysis");
    this.block.append(row(this.action, this.status), this.chart, this.detail, this.turns, this.add);
  }

  makeChart() {
    const last = this.moves.length;
    const chart = node("canvas");
    chart.width = 800;
    chart.height = 208;
    chart.tabIndex = 0;
    chart.setAttribute("role", "slider");
    chart.setAttribute("aria-label", t("evaluation-for-white"));
    chart.setAttribute("aria-valuemin", "0");
    chart.setAttribute("aria-valuemax", String(last));
    chart.addEventListener("palettechange", () => {
      const { points, moves, selected } = this;
      plot(paper(chart), points, moves.length, selected, turningPoints(moves, points));
    });
    /** @param {number} ply */
    const jump = (ply) => {
      const focus = document.activeElement === chart;
      this.go(ply);
      if (focus) chart.focus({ preventScroll: true });
    };
    chart.onclick = (event) => {
      const box = chart.getBoundingClientRect();
      jump(plyAt((event.clientX - box.left) / box.width, last));
    };
    chart.onkeydown = (event) => {
      if (!Object.hasOwn(KEYS, event.key)) return;
      event.preventDefault();
      jump(Math.max(0, Math.min(last, KEYS[event.key](this.selected, last))));
    };
    return chart;
  }

  /** @param {number} ply */
  label(ply) {
    if (!ply) return t("start");
    const { before, san } = this.moves[ply - 1];
    return numbered(before, san);
  }

  /** @param {number} ply */
  select(ply) {
    this.selected = ply;
    this.paint();
  }

  addExercises() {
    const { moves, points, headers } = this;
    if (this.saved === points.length) return navigate("Train");
    const additions = reviewExercises(moves, points, headers);
    if (!additions.length) return notice(t("no-exercises"));
    save("practiceReviews", mergeReviews(stored("practiceReviews"), additions));
    this.saved = points.length;
    notice(t("changes-saved"));
    this.paint();
  }

  paint() {
    const { controller, points, positions, selected, moves } = this;
    this.action.textContent = t(
      controller ? "cancel-analysis" : points.length ? "resume-analysis" : "analyse-game",
    );
    this.action.hidden = !controller && points.length === positions.length;
    this.status.textContent = joined(
      this.message && t(this.message),
      (controller || points.length > 0) && `${points.length} / ${positions.length}`,
    );
    this.add.hidden = true;
    this.chart.hidden = this.detail.hidden = points.length === 0;
    if (!points.length) return;
    const changes = turningPoints(moves, points);
    const missed = changes.some(({ ply }) => this.better(ply));
    this.add.hidden = !!controller || !missed;
    this.add.textContent = t(this.saved === points.length ? "train" : "add-to-training");
    plot(paper(this.chart), points, moves.length, selected, changes);
    const value = `${this.label(selected)} · ${points[selected]?.score || "…"}`;
    this.chart.setAttribute("aria-valuenow", String(selected));
    this.chart.setAttribute("aria-valuetext", value);
    this.detail.replaceChildren(
      node("small", `${t("evaluation-for-white")} · `),
      node("strong", value),
    );
    const better = points[selected] && this.better(selected);
    const san = better && notation(positions[selected - 1], [better]);
    if (san) this.detail.append(node("div", `${t("alternative")} · ${san}`, "muted"));
    this.paintTurns(changes);
  }

  /** The analyst's move at a ply, when the player chose another. @param {number} ply */
  better(ply) {
    const best = this.points[ply - 1]?.best;
    return best && best !== this.moves[ply - 1].lan ? best : null;
  }

  /** @param {Turn[]} changes */
  paintTurns(changes) {
    const { points } = this;
    this.turns.replaceChildren();
    if (!changes.length) return;
    this.turns.append(node("small", t("turning-points")));
    for (const { ply } of changes)
      this.turns.append(
        button(
          `${this.label(ply)} · ${points[ply - 1].score} → ${points[ply].score}`,
          () => this.go(ply),
          quiet(ply === this.selected),
        ),
      );
  }

  stop() {
    this.controller?.abort();
    return this.task;
  }

  start() {
    if (!game().reviewReady) {
      this.message = "board-busy";
      this.paint();
      return;
    }
    // The board only lends its analyst while the game stays where it is.
    const anchor = seen();
    /** @type {Analyst} */
    const analyst = {
      review: (fen, trial) => command({ review: { trial, fen } }, anchor),
      verdict: (trial) => command({ reviewStatus: { trial } }, anchor),
      end: (trial) => command({ endTrial: { trial } }, anchor),
    };
    const controller = new AbortController();
    const stop = () => this.stop();
    this.controller = controller;
    this.message = "analysing";
    this.paint();
    underway.stopAnalysis = stop;
    this.task = analyseGame(this.positions, this.points, analyst, controller.signal, () =>
      this.paint(),
    )
      .catch((error) => {
        console.warn(error);
        if (!(error instanceof Denied) || !YIELDS.includes(error.code))
          return explain(error) ?? "analysis-stopped";
        return store.state?.reviewReady ? "analysis-stopped" : "board-busy";
      })
      .then((message) => {
        if (underway.stopAnalysis === stop) underway.stopAnalysis = null;
        this.message = message;
        this.controller = null;
        this.paint();
      });
    return this.task;
  }
}
