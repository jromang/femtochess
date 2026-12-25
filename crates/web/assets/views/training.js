import { button, joined, node, notice, row, run, wrap } from "../dom.js";
import { playerName, t } from "../locale.js";
import { sideToMove } from "../position.js";
import { navigate } from "../router.js";
import { save, stored } from "../store.js";
import { practiceOrder } from "../training.js";
import { playExercises } from "./practice.js";
import { collectionsPage, puzzleEditor, scoreText, sessionControls } from "./puzzles.js";

/** @import { Exercise, Scores } from "../training.js" */

const MAX_PLAYERS = 16;
const MAX_NAME = 32;

/** The players of this browser: the board's two, then those added here. */
function trainees() {
  const { names, current } = stored("trainees");
  const kept = Array.isArray(names) ? names.slice(0, MAX_PLAYERS) : [];
  /** @type {Set<string>} */
  const all = new Set([
    "Player",
    "Guest",
    ...kept.filter((name) => typeof name === "string" && name.length <= MAX_NAME),
  ]);
  return { names: all, current: all.has(current) ? current : "Player" };
}

/**
 * What the training view adds to the library: who trains, their progress, and the exercises' cards.
 * @param {() => void} refresh
 * @param {() => Promise<Exercise[] | undefined>} collect Reads every exercise.
 */
export function trainingTools(refresh, collect) {
  const { names, current } = trainees();
  const player = node("select");
  const add = (/** @type {string} */ name) => player.add(new Option(playerName(name), name));
  for (const name of names) add(name);
  player.value = current;
  /** @returns {Scores} */
  const scores = () => stored(`practice.${player.value}`);
  let history = scores();
  const sessions = node("div");
  function showSessions() {
    sessions.replaceChildren(sessionControls(player.value, () => navigate("Train")).box);
  }
  showSessions();
  function select() {
    showSessions();
    history = scores();
    refresh();
    save("trainees", { names: [...names], current: player.value });
  }
  player.onchange = () => run(select);

  function addPlayer() {
    if (names.size >= MAX_PLAYERS) return notice(t("player-limit-reached"));
    const name = prompt(t("player"))?.trim();
    if (!name || name.length > MAX_NAME) return;
    if (!names.has(name)) {
      names.add(name);
      add(name);
    }
    player.value = name;
    select();
  }

  /** @param {boolean} onlyMissed */
  async function begin(onlyMissed) {
    const items = await collect();
    if (!items) return;
    const queue = practiceOrder(items, history, onlyMissed);
    if (!queue.length) return notice(t("no-exercises"));
    play(queue);
  }
  /** @param {Exercise[]} items */
  function play(items) {
    const queue = items.map((item) => ({ ...item, line: [item.answer], notation: [item.san] }));
    playExercises({
      session: { queue, ply: 0, missed: false },
      player: player.value,
      history,
      back: () => navigate("Train"),
    });
  }

  const start = button(t("start"), () => begin(false), "");
  const repeat = button(t("repeat-missed"), () => begin(true));
  start.disabled = repeat.disabled = true;
  const summary = node("small");
  return {
    controls: wrap(
      "div",
      "",
      row(
        wrap("label", "", t("player"), player),
        button(t("new-player"), addPlayer),
        button(t("puzzle-collections"), () => collectionsPage(player.value)),
      ),
      sessions,
      row(start, repeat),
      summary,
    ),
    /**
     * @param {Exercise[]} items
     * @param {boolean} busy
     */
    update(items, busy) {
      const known = items.flatMap((item) => history[item.key] ?? []);
      const missed = known.filter((score) => score.missed).length;
      summary.textContent = joined(
        `${t("solved")} ${known.length - missed} / ${items.length}`,
        `${t("to-review")} ${missed}`,
        t("this-browser"),
      );
      start.disabled = repeat.disabled = busy;
    },
    /** @param {Exercise} item */
    card(item) {
      const score = history[item.key];
      const side = sideToMove(item.fen);
      const number = item.fen.split(" ")[5] + (side === "white" ? "." : "…");
      return wrap(
        "article",
        "",
        node("small", joined(item.player, t(side), number)),
        ...(score ? [node("p", scoreText(score))] : []),
        row(
          button(t("train"), () => play([item]), ""),
          button(t("save-as-puzzle"), () => puzzleEditor(item)),
        ),
      );
    },
  };
}
