import { button, node, notice, row, run, t, wrap } from "../dom.js";
import { navigate } from "../router.js";
import { save, stored } from "../store.js";
import { practiceOrder } from "../training.js";
import { playExercises } from "./practice.js";
import { collectionsPage, puzzleEditor, sessionControls } from "./puzzles.js";

export function trainingTools(refresh, collect) {
  const saved = stored("trainees");
  const names = new Set(["Player", "Guest"]);
  if (Array.isArray(saved.names))
    for (const name of saved.names.slice(0, 16))
      if (typeof name === "string" && name.length <= 32) names.add(name);
  const player = node("select");
  function option(name) {
    player.add(new Option(name === "Player" || name === "Guest" ? t(name) : name, name));
  }
  names.forEach(option);
  if (names.has(saved.current)) player.value = saved.current;
  let history;
  const sessions = node("div");
  function sessionMenu() {
    sessions.replaceChildren(sessionControls(player.value, () => navigate("Train")).box);
  }
  sessionMenu();
  function select() {
    sessionMenu();
    history = stored("practice." + player.value);
    refresh();
    save("trainees", { names: [...names], current: player.value });
  }
  player.onchange = () => run(select);
  history = stored("practice." + player.value);
  const add = button("New player", () => {
    if (names.size >= 16) return notice("Player limit reached");
    const name = prompt(t("Player"))?.trim();
    if (!name || name.length > 32) return;
    if (!names.has(name)) {
      names.add(name);
      option(name);
    }
    player.value = name;
    select();
  });
  const start = button("Start", () => begin(false), "");
  const repeat = button("Repeat missed", () => begin(true));
  start.disabled = repeat.disabled = true;
  const summary = node("small");
  const controls = wrap(
    "div",
    "",
    row(
      wrap("label", "", t("Player"), player),
      add,
      button("Puzzle collections", () => collectionsPage(player.value)),
    ),
    sessions,
    row(start, repeat),
    summary,
  );
  async function begin(onlyMissed) {
    const items = await collect();
    if (!items) return;
    const queue = practiceOrder(items, history, onlyMissed);
    if (!queue.length) return notice("No exercises");
    play(queue);
  }
  function play(queue) {
    const items = queue.map((item) => ({
      ...item,
      line: [item.answer],
      notation: [item.san],
    }));
    playExercises({ queue: items, ply: 0, missed: false }, player.value, history, () =>
      navigate("Train"),
    );
  }
  return {
    controls,
    update(items, busy) {
      const solved = items.filter((i) => history[i.key]?.missed === false).length;
      const missed = items.filter((i) => history[i.key]?.missed).length;
      summary.textContent =
        t("Solved") +
        " " +
        solved +
        " / " +
        items.length +
        " · " +
        t("To review") +
        " " +
        missed +
        " · " +
        t("This browser");
      start.disabled = repeat.disabled = busy;
    },
    card(item) {
      const score = history[item.key];
      const fields = item.fen.split(" ");
      const side = t(fields[1] === "w" ? "White" : "Black");
      return wrap(
        "article",
        "",
        node(
          "small",
          item.player + " · " + side + " · " + fields[5] + (fields[1] === "w" ? "." : "…"),
        ),
        ...(score
          ? [
              node(
                "p",
                t(score.missed ? "To review" : "Solved") +
                  " · " +
                  score.correct +
                  " / " +
                  score.tries,
              ),
            ]
          : []),
        row(
          button("Train", () => play([item]), ""),
          button("Save as puzzle", () => puzzleEditor(item)),
        ),
      );
    },
  };
}
