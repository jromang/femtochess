import { act } from "../api.js";
import { draw } from "../board.js";
import {
  $,
  button,
  choose,
  input,
  modal,
  node,
  notice,
  page,
  paged,
  panel,
  row,
  title,
  wrap,
} from "../dom.js";
import { locale, playerName, t } from "../locale.js";
import {
  endgames,
  goals,
  goalTexts,
  maxPuzzles,
  newSession,
  puzzle,
  restoreSession,
} from "../puzzles.js";
import { navigate } from "../router.js";
import { hooks, save, store, stored } from "../store.js";
import { playExercises } from "./practice.js";

// Collections are shared by this browser. Each player keeps an independent
// session snapshot, so editing a puzzle cannot change an attempt in progress.
function puzzleLibrary() {
  const data = stored("puzzles");
  if (!Array.isArray(data)) return [];
  return data.slice(0, maxPuzzles).flatMap((entry) => {
    try {
      if (typeof entry.name !== "string" || !entry.name.trim() || entry.name.length > 40) return [];
      return [
        {
          ...puzzle(entry.fen, entry.line.join(" "), entry.goal),
          name: entry.name,
        },
      ];
    } catch {
      return [];
    }
  });
}

export function puzzleEditor(initial, index = -1, after) {
  const items = puzzleLibrary();
  if (index < 0 && items.length >= maxPuzzles) return notice(t("exercise-limit-reached"));
  const name = input(t("collection"), initial.name || t("my-puzzles"));
  name.maxLength = 40;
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
  const confirmSave = button(
    t("save"),
    async () => {
      error.textContent = "";
      if (!name.value.trim()) return name.focus();
      const fen = position.value.trim().replace(/\s+/g, " ");
      confirmSave.disabled = true;
      try {
        if (!(await act("validatePosition", fen))) {
          error.textContent = t("invalid-position");
          return;
        }
        if (
          !position.isConnected ||
          !$("modal").open ||
          position.value.trim().replace(/\s+/g, " ") !== fen
        )
          return;
        let item;
        try {
          item = puzzle(fen, solution.value, goal.lastChild.value);
        } catch {
          error.textContent = t("invalid-solution");
          return;
        }
        item.name = name.value.trim();
        if (items.some((m, i) => i !== index && m.name === item.name && m.key === item.key)) {
          error.textContent = t("already-in-collection");
          return;
        }
        items[index < 0 ? items.length : index] = item;
        save("puzzles", items);
        $("modal").close();
        notice(t("changes-saved"));
        after?.(item.name);
      } finally {
        confirmSave.disabled = false;
      }
    },
    "",
  );
  modal(
    title(index < 0 ? t("new-puzzle") : t("edit")),
    wrap("label", "", t("collection"), name, list),
    wrap("label", "", "FEN", position),
    goal,
    wrap("label", "", t("solution"), solution),
    node("small", t("solution-help") + " 1. e4 e5 2. Nf3 · c7c8r"),
    error,
    confirmSave,
  );
}

export function sessionControls(player, back) {
  const storage = "puzzleSession." + player;
  const pending = restoreSession(stored(storage));
  const box = row();
  function checkpoint(session) {
    save(storage, session.queue.length ? session : null);
  }
  function launch(session) {
    session.due = 0;
    checkpoint(session);
    playExercises(session, player, stored("practice." + player), back, checkpoint);
  }
  if (pending) {
    const scheduled = pending.due > 0;
    box.append(
      node(
        "small",
        [
          scheduled ? new Date(pending.due).toLocaleString(locale) : t("resume-session"),
          pending.queue.length + " / " + pending.total,
        ].join(" · "),
      ),
      button(scheduled ? t("start-session") : t("resume-session"), () => launch(pending), ""),
      button(t("discard"), () => {
        if (!confirm(t("discard-session"))) return;
        save(storage, null);
        back();
      }),
    );
  }
  function start(session) {
    if (!session) return notice(t("no-exercises"));
    if (pending && !confirm(t("replace-session"))) return;
    if (session.due) {
      checkpoint(session);
      notice(t("changes-saved"));
      back();
    } else launch(session);
  }
  return { box, start };
}

export function collectionsPage(player, selected = "") {
  store.tab = "Puzzles";
  hooks.refreshGuide = null;
  page.hidden = false;
  $("workspace").hidden = true;
  panel.replaceChildren();
  const items = puzzleLibrary(),
    names = [...new Set(items.map((item) => item.name))];
  if (!names.includes(selected)) selected = "";
  const history = stored("practice." + player);
  const back = () => collectionsPage(player, selected);
  const { box, start } = sessionControls(player, back);
  const collection = choose(
    t("collection"),
    [["", t("endgames")], ...names.map((n) => [n, n])],
    selected,
    (v) => collectionsPage(player, v),
  );
  const size = choose(
    t("session-length"),
    [1, 3, 5, 10, 20].map((n) => [n, String(n)]),
    5,
  );
  const when = input(t("scheduled-start"));
  when.type = "datetime-local";
  const list = selected ? items.filter((i) => i.name === selected) : endgames;
  const cards = node("div");
  function edit(item) {
    puzzleEditor(item, items.indexOf(item), (name) => collectionsPage(player, name));
  }
  function render(goal = "") {
    const subset = list.filter((item) => !goal || item.goal === goal);
    function begin(repeat, due = 0) {
      start(newSession(subset, history, Number(size.lastChild.value), repeat, due));
    }
    const schedule = button(t("schedule"), () => {
      const due = new Date(when.value).getTime();
      if (!Number.isFinite(due) || due <= Date.now()) return notice(t("choose-future-time"));
      begin(false, due);
    });
    const retry = button(t("repeat-missed"), () => begin(true));
    retry.disabled = !subset.some((i) => history[i.key]?.missed);
    cards.replaceChildren(
      row(
        size,
        button(t("start-session"), () => begin(false), ""),
        retry,
      ),
      row(wrap("label", "", t("scheduled-start"), when), schedule),
    );
    if (!subset.length) return cards.append(node("p", t("no-exercises")));
    cards.append(
      paged(subset, (rows) =>
        wrap(
          "div",
          "grid",
          ...rows.map((item) => {
            const score = history[item.key];
            const preview = node("div", "", "mini-board");
            preview.setAttribute("role", "img");
            preview.setAttribute("aria-label", item.fen);
            draw(item.fen, null, null, [], preview);
            const card = wrap(
              "article",
              "puzzle-card",
              preview,
              node(
                "strong",
                t(goalTexts[item.goal]) +
                  " · " +
                  t(item.fen.split(" ")[1] === "w" ? "white" : "black"),
              ),
              node(
                "small",
                score
                  ? t(score.missed ? "to-review" : "solved") +
                      " · " +
                      score.correct +
                      " / " +
                      score.tries
                  : "",
              ),
              row(
                button(t("train"), () => start(newSession([item], history, 1)), ""),
                button(selected ? t("edit") : t("save-a-copy"), () => edit(item)),
              ),
            );
            if (selected)
              card.lastChild.append(
                button(t("delete"), () => {
                  if (!confirm(t("delete-puzzle"))) return;
                  save(
                    "puzzles",
                    items.filter((i) => i !== item),
                  );
                  back();
                }),
              );
            return card;
          }),
        ),
      ),
    );
  }
  page.replaceChildren(
    title(t("puzzle-collections")),
    row(
      button(t("back"), () => navigate("Train")),
      node("small", playerName(player) + " · " + t("this-browser")),
    ),
    box,
    row(
      collection,
      choose(t("goal"), [["", t("all")], ...goals.map((v) => [v, t(goalTexts[v])])], "", render),
      button(t("new-puzzle"), () => edit({ name: selected, fen: store.state.fen })),
    ),
    cards,
  );
  render();
}
