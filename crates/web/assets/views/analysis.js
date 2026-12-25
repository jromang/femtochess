import { act } from "../api.js";
import { button, node, notice, row, t } from "../dom.js";
import { analyseGame, maxPlies, plot, plyAt, turningPoints } from "../review.js";
import { navigate } from "../router.js";
import { hooks, save, store, stored } from "../store.js";
import { mergeReviews, reviewExercises } from "../training.js";
import { notation } from "../variations.js";

export function reviewAnalysis(moves, initial, go, headers) {
  const block = node("div", "", "game-analysis");
  if (moves.length > maxPlies) {
    block.append(node("small", t("Analysis limited to 512 half-moves")));
    return { block, select: () => {} };
  }
  const positions = [initial, ...moves.map((m) => m.after)];
  const points = [];
  let selected = 0,
    controller,
    task,
    message = "";
  const chart = node("canvas");
  chart.width = 800;
  chart.height = 208;
  chart.tabIndex = 0;
  chart.setAttribute("role", "slider");
  chart.setAttribute("aria-label", t("Evaluation for White"));
  chart.setAttribute("aria-valuemin", "0");
  chart.setAttribute("aria-valuemax", moves.length);
  const jump = (ply) => {
    const focus = document.activeElement === chart;
    go(ply);
    if (focus) chart.focus({ preventScroll: true });
  };
  chart.onclick = (e) => {
    const box = chart.getBoundingClientRect();
    jump(plyAt((e.clientX - box.left) / box.width, moves.length));
  };
  chart.onkeydown = (e) => {
    const keys = {
      ArrowLeft: selected - 1,
      ArrowDown: selected - 1,
      ArrowRight: selected + 1,
      ArrowUp: selected + 1,
      Home: 0,
      End: moves.length,
    };
    if (Object.hasOwn(keys, e.key)) {
      e.preventDefault();
      jump(Math.max(0, Math.min(moves.length, keys[e.key])));
    }
  };
  const action = button("Analyse game", () => (controller ? stop() : start()), "");
  const status = node("small");
  status.setAttribute("role", "status");
  const detail = node("div");
  const turns = node("div", "", "turns");
  const label = (i) => {
    if (!i) return t("Start");
    const m = moves[i - 1];
    return m.before.split(" ")[5] + (m.color === "w" ? ". " : "… ") + m.san;
  };
  let savedCount = 0;
  const add = button("Add to training", () => {
    if (savedCount === points.length) return navigate("Train");
    const additions = reviewExercises(moves, points, headers);
    if (!additions.length) return notice("No exercises");
    save("practiceReviews", mergeReviews(stored("practiceReviews"), additions));
    savedCount = points.length;
    notice("Changes saved");
    paint();
  });
  block.append(row(action, status), chart, detail, turns, add);
  function paint() {
    action.textContent = t(
      controller ? "Cancel analysis" : points.length ? "Resume analysis" : "Analyse game",
    );
    action.hidden = !controller && points.length === positions.length;
    const progress = points.length + " / " + positions.length;
    status.textContent = [t(message), controller || points.length ? progress : ""]
      .filter(Boolean)
      .join(" · ");
    add.hidden = true;
    chart.hidden = detail.hidden = points.length === 0;
    if (!points.length) return;
    const changes = turningPoints(moves, points);
    add.hidden =
      !!controller ||
      !changes.some(
        ({ ply }) => points[ply - 1].best && points[ply - 1].best !== moves[ply - 1].lan,
      );
    add.textContent = t(savedCount === points.length ? "Train" : "Add to training");
    plot(chart, points, moves.length, selected, changes);
    const value = points[selected]?.score || "…";
    chart.setAttribute("aria-valuenow", selected);
    chart.setAttribute("aria-valuetext", label(selected) + " · " + value);
    detail.replaceChildren(
      node("small", t("Evaluation for White") + " · "),
      node("strong", label(selected) + " · " + value),
    );
    const before = points[selected - 1];
    if (points[selected] && before?.best && before.best !== moves[selected - 1].lan) {
      const best = notation(positions[selected - 1], [before.best]);
      if (best) detail.append(node("div", t("Alternative") + " · " + best, "muted"));
    }
    turns.replaceChildren();
    if (changes.length) {
      turns.append(node("small", t("Turning points")));
      for (const { ply } of changes)
        turns.append(
          button(
            label(ply) + " · " + points[ply - 1].score + " → " + points[ply].score,
            () => go(ply),
            ply === selected ? "quiet active" : "quiet",
          ),
        );
    }
  }
  function stop() {
    controller?.abort();
    return task;
  }
  function start() {
    if (!store.state.reviewReady) {
      message = "Wait until the board is idle";
      paint();
      return;
    }
    const anchor = { id: store.state.id, ply: store.state.ply, position: store.state.fen };
    const send = (op, value, more) => act(op, value, { ...anchor, ...more });
    controller = new AbortController();
    message = "Analysing…";
    paint();
    hooks.exitReview = stop;
    task = analyseGame(positions, points, send, controller.signal, paint)
      .then((result) => (message = result))
      .catch(
        () =>
          (message = store.state?.reviewReady
            ? "Analysis stopped"
            : "Wait until the board is idle"),
      )
      .finally(() => {
        if (hooks.exitReview === stop) hooks.exitReview = null;
        controller = null;
        paint();
      });
    return task;
  }
  return {
    block,
    select: (i) => {
      selected = i;
      paint();
    },
  };
}
