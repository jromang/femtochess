import { ask } from "../api.js";
import { hex } from "../backup.js";
import { draw } from "../board.js";
import { teacherCollection, teacherRom } from "../chess-teacher.js";
import {
  $,
  button,
  choose,
  input,
  joined,
  modal,
  node,
  notice,
  page,
  paged,
  panel,
  row,
  run,
  title,
  wrap,
} from "../dom.js";
import { Refusal } from "../errors.js";
import { locale, playerName, t } from "../locale.js";
import { sideToMove } from "../position.js";
import {
  endgames,
  goals,
  goalTexts,
  maxPuzzles,
  newSession,
  puzzle,
  restoreSession,
} from "../puzzles.js";
import { navigate, underway } from "../router.js";
import { game, save, store, stored } from "../store.js";
import { playExercises } from "./practice.js";

/** @import { KeptSession, Puzzle, Session } from "../puzzles.js" */
/** @import { Score, Scores } from "../training.js" */
/** @typedef {Puzzle & { name: string }} Named */
/** @typedef {{ fen: string, name?: string, goal?: string, notation?: string[], san?: string }} Draft */

const MAX_NAME = 40;

/** @type {ReturnType<typeof teacherCollection>} */
let teacher = [];

/** @param {string} player */
function loadTeacher(player) {
  const file = input(t("teacher-import"));
  file.type = "file";
  file.onchange = () =>
    run(async () => {
      const source = file.files?.[0];
      if (!source) return;
      const { scanFiles } = await import("../roms.js");
      const { sha256 } = await import("../hash.min.js");
      const [image] = await scanFiles([source], [teacherRom], undefined, async (bytes) =>
        hex(sha256(bytes)),
      );
      if (!image) throw new Refusal("teacher-not-found");
      try {
        teacher = teacherCollection(image.bytes);
      } catch (cause) {
        throw new Refusal("teacher-invalid", { cause });
      }
      if (file.isConnected) collectionsPage(player, null);
    });
  file.hidden = true;
  return row(
    file,
    button(t("teacher-import"), () => {
      file.value = "";
      file.click();
    }),
  );
}

/** @param {string} fen */
const tidy = (fen) => fen.trim().replace(/\s+/g, " ");

/** @param {Score} score */
export const scoreText = ({ missed, correct, tries }) =>
  joined(t(missed ? "to-review" : "solved"), `${correct} / ${tries}`);

/**
 * The puzzles written in this browser. Its players share them, but each keeps a copy in their
 * session: editing a puzzle cannot change an attempt in progress.
 * @returns {Named[]}
 */
function puzzleLibrary() {
  const data = stored("puzzles");
  if (!Array.isArray(data)) return [];
  return data.slice(0, maxPuzzles).flatMap((entry) => {
    try {
      const { name, fen, line, goal } = entry;
      if (typeof name !== "string" || !name.trim() || name.length > MAX_NAME) return [];
      return [{ ...puzzle(fen, line.join(" "), goal), name }];
    } catch (error) {
      console.warn("A puzzle is no longer valid, and left out", error);
      return [];
    }
  });
}

/**
 * Writes a puzzle, or another in its place.
 * @param {Draft} initial
 * @param {number} [index] Its place in the library; a new one has none.
 * @param {(collection: string) => void} [after]
 */
export function puzzleEditor(initial, index = -1, after) {
  const items = puzzleLibrary();
  if (index < 0 && items.length >= maxPuzzles) return notice(t("exercise-limit-reached"));
  const name = input(t("collection"), initial.name || t("my-puzzles"));
  name.maxLength = MAX_NAME;
  const list = node("datalist");
  list.id = "collectionNames";
  for (const value of new Set(items.map((i) => i.name))) list.append(new Option(value, value));
  name.setAttribute("list", list.id);
  const position = input("FEN", initial.fen);
  position.maxLength = 128;
  const solution = input(t("solution"), initial.notation?.join(" ") || initial.san || "");
  solution.maxLength = 256;
  const goal = choose(
    t("goal"),
    goals.map((v) => [v, t(goalTexts[v])]),
    initial.goal || goals[0],
  );
  const error = node("p", "", "corrections");
  error.setAttribute("role", "alert");

  /** What was written, unless something is wrong with it: the player reads what. */
  async function check() {
    const fen = tidy(position.value);
    const legal = await ask({ isLegal: { fen } });
    if (!position.isConnected || !$("modal").open || tidy(position.value) !== fen) return;
    if (!legal) {
      error.textContent = t("invalid-position");
      return;
    }
    let item;
    try {
      item = { ...puzzle(fen, solution.value, goal.select.value), name: name.value.trim() };
    } catch {
      error.textContent = t("invalid-solution");
      return;
    }
    const { key } = item;
    if (items.some((m, i) => i !== index && m.name === item.name && m.key === key)) {
      error.textContent = t("already-in-collection");
      return;
    }
    return item;
  }
  async function write() {
    error.textContent = "";
    if (!name.value.trim()) return name.focus();
    confirmSave.disabled = true;
    const item = await check().finally(() => {
      confirmSave.disabled = false;
    });
    if (!item) return;
    items[index < 0 ? items.length : index] = item;
    save("puzzles", items);
    $("modal").close();
    notice(t("changes-saved"));
    after?.(item.name);
  }
  const confirmSave = button(t("save"), write, "");
  modal(
    title(t(index < 0 ? "new-puzzle" : "edit")),
    wrap("label", "", t("collection"), name, list),
    wrap("label", "", "FEN", position),
    goal.label,
    wrap("label", "", t("solution"), solution),
    node("small", `${t("solution-help")} 1. e4 e5 2. Nf3 · c7c8r`),
    error,
    confirmSave,
  );
}

/**
 * The session that a player left, and how to begin another.
 * @param {string} player
 * @param {() => unknown} back
 */
export function sessionControls(player, back) {
  const storage = `puzzleSession.${player}`;
  const pending = restoreSession(stored(storage));
  const box = row();
  const checkpoint = (/** @type {Session} */ session) =>
    save(storage, session.queue.length ? session : null);
  /** @param {KeptSession} session */
  function launch(session) {
    session.due = 0;
    checkpoint(session);
    playExercises({ session, player, history: stored(`practice.${player}`), back, checkpoint });
  }
  if (pending) {
    const scheduled = pending.due > 0;
    const when = scheduled ? new Date(pending.due).toLocaleString(locale) : t("resume-session");
    box.append(
      node("small", joined(when, `${pending.queue.length} / ${pending.total}`)),
      button(t(scheduled ? "start-session" : "resume-session"), () => launch(pending), ""),
      button(t("discard"), () => {
        if (!confirm(t("discard-session"))) return;
        save(storage, null);
        back();
      }),
    );
  }
  /** @param {KeptSession | null} session */
  function start(session) {
    if (!session) return notice(t("no-exercises"));
    if (pending && !confirm(t("replace-session"))) return;
    if (!session.due) return launch(session);
    checkpoint(session);
    notice(t("changes-saved"));
    back();
  }
  return { box, start };
}

/**
 * @param {Puzzle} item
 * @param {Score | undefined} score
 * @param {Node[]} buttons
 */
function puzzleCard(item, score, buttons) {
  const preview = node("div", "", "mini-board");
  preview.setAttribute("role", "img");
  preview.setAttribute("aria-label", item.fen);
  draw(item.fen, null, { target: preview });
  return wrap(
    "article",
    "puzzle-card",
    preview,
    node(
      "strong",
      joined(
        "number" in item && String(item.number),
        t(goalTexts[item.goal]),
        t(sideToMove(item.fen)),
      ),
    ),
    node("small", score ? scoreText(score) : ""),
    row(...buttons),
  );
}

/**
 * The puzzles of a collection, by default the endgames that come with the page.
 * @param {string} player
 * @param {string | null} [selected] Null selects the read-only ROM in this tab.
 */
export function collectionsPage(player, selected = "") {
  store.tab = "Puzzles";
  underway.refresh = null;
  page.hidden = false;
  $("workspace").hidden = true;
  panel.replaceChildren();
  const items = puzzleLibrary(),
    names = [...new Set(items.map((item) => item.name))];
  if (selected === null ? !teacher.length : !names.includes(selected)) selected = "";
  const collections = ["", ...names];
  /** @type {[number, string][]} */
  const options = collections.map((name, i) => [i, name || t("endgames")]);
  if (teacher.length) options.push([-1, teacherRom.name]);
  /** @type {Scores} */
  const history = stored(`practice.${player}`);
  const back = () => collectionsPage(player, selected);
  const { box, start } = sessionControls(player, back);
  /** @type {(Puzzle | Named)[]} */
  const list =
    selected === null ? teacher : selected ? items.filter((i) => i.name === selected) : endgames;
  const size = choose(
    t("session-length"),
    [1, 3, 5, 10, 20].map((n) => [n, String(n)]),
    5,
  );
  const when = input(t("scheduled-start"));
  when.type = "datetime-local";
  const cards = node("div");

  /** @param {Puzzle | Named} item */
  function edit(item) {
    puzzleEditor(item, items.indexOf(/** @type {Named} */ (item)), (name) =>
      collectionsPage(player, name),
    );
  }
  /** @param {Puzzle | Named} item */
  function remove(item) {
    if (!confirm(t("delete-puzzle"))) return;
    save(
      "puzzles",
      items.filter((i) => i !== item),
    );
    back();
  }
  /** @param {Puzzle | Named} item */
  const card = (item) =>
    puzzleCard(item, history[item.key], [
      button(t("train"), () => start(newSession([item], history, 1)), ""),
      button(t(selected ? "edit" : "save-a-copy"), () => edit(item)),
      ...(selected ? [button(t("delete"), () => remove(item))] : []),
    ]);
  function render(goal = "") {
    const subset = list.filter((item) => !goal || item.goal === goal);
    const begin = (/** @type {boolean} */ repeat, due = 0) =>
      start(newSession(subset, history, Number(size.select.value), repeat, due));
    const schedule = button(t("schedule"), () => {
      const due = new Date(when.value).getTime();
      if (!Number.isFinite(due) || due <= Date.now()) return notice(t("choose-future-time"));
      begin(false, due);
    });
    const retry = button(t("repeat-missed"), () => begin(true));
    retry.disabled = !subset.some((i) => history[i.key]?.missed);
    cards.replaceChildren(
      row(
        size.label,
        button(t("start-session"), () => begin(false), ""),
        retry,
      ),
      row(wrap("label", "", t("scheduled-start"), when), schedule),
      subset.length
        ? paged(subset, (some) => wrap("div", "grid", ...some.map(card)))
        : node("p", t("no-exercises")),
    );
  }
  page.replaceChildren(
    title(t("puzzle-collections")),
    row(
      button(t("back"), () => navigate("Train")),
      node("small", joined(playerName(player), t("this-browser"))),
    ),
    box,
    row(
      choose(
        t("collection"),
        options,
        selected === null ? -1 : collections.indexOf(selected),
        (id) => collectionsPage(player, id === "-1" ? null : collections[Number(id)]),
      ).label,
      choose(
        t("goal"),
        [["", t("all")], ...goals.map((v) => /** @type {const} */ ([v, t(goalTexts[v])]))],
        "",
        render,
      ).label,
      button(t("new-puzzle"), () =>
        puzzleEditor({ name: selected ?? "", fen: game().fen }, -1, (name) =>
          collectionsPage(player, name),
        ),
      ),
    ),
    loadTeacher(player),
    cards,
  );
  render();
}
