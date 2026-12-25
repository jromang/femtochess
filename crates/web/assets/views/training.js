import { button, node, notice, row, run, wrap } from "../dom.js";
import { playerName, t } from "../locale.js";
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
    player.add(new Option(playerName(name), name));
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
  const add = button(t("new-player"), () => {
    if (names.size >= 16) return notice(t("player-limit-reached"));
    const name = prompt(t("player"))?.trim();
    if (!name || name.length > 32) return;
    if (!names.has(name)) {
      names.add(name);
      option(name);
    }
    player.value = name;
    select();
  });
  const start = button(t("start"), () => begin(false), "");
  const repeat = button(t("repeat-missed"), () => begin(true));
  start.disabled = repeat.disabled = true;
  const summary = node("small");
  const controls = wrap(
    "div",
    "",
    row(
      wrap("label", "", t("player"), player),
      add,
      button(t("puzzle-collections"), () => collectionsPage(player.value)),
    ),
    sessions,
    row(start, repeat),
    summary,
  );
  async function begin(onlyMissed) {
    const items = await collect();
    if (!items) return;
    const queue = practiceOrder(items, history, onlyMissed);
    if (!queue.length) return notice(t("no-exercises"));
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
        t("solved") +
        " " +
        solved +
        " / " +
        items.length +
        " · " +
        t("to-review") +
        " " +
        missed +
        " · " +
        t("this-browser");
      start.disabled = repeat.disabled = busy;
    },
    card(item) {
      const score = history[item.key];
      const fields = item.fen.split(" ");
      const side = t(fields[1] === "w" ? "white" : "black");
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
                t(score.missed ? "to-review" : "solved") +
                  " · " +
                  score.correct +
                  " / " +
                  score.tries,
              ),
            ]
          : []),
        row(
          button(t("train"), () => play([item]), ""),
          button(t("save-as-puzzle"), () => puzzleEditor(item)),
        ),
      );
    },
  };
}
