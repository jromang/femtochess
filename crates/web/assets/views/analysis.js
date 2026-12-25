import { act } from "../api.js";
import { button, node, notice, row } from "../dom.js";
import { t } from "../locale.js";
import { analyseGame, maxPlies, plot, plyAt, turningPoints } from "../review.js";
import { navigate } from "../router.js";
import { hooks, save, store, stored } from "../store.js";
import { mergeReviews, reviewExercises } from "../training.js";
import { notation } from "../variations.js";

export function reviewAnalysis(moves, initial, go, headers) {
  const block = node("div", "", "game-analysis");
  if (moves.length > maxPlies) {
    block.append(node("small", t("analysis-too-long")));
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
  chart.setAttribute("aria-label", t("evaluation-for-white"));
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
  const action = button(t("analyse-game"), () => (controller ? stop() : start()), "");
  const status = node("small");
  status.setAttribute("role", "status");
  const detail = node("div");
  const turns = node("div", "", "turns");
  const label = (i) => {
    if (!i) return t("start");
    const m = moves[i - 1];
    return m.before.split(" ")[5] + (m.color === "w" ? ". " : "… ") + m.san;
  };
  let savedCount = 0;
  const add = button(t("add-to-training"), () => {
    if (savedCount === points.length) return navigate("Train");
    const additions = reviewExercises(moves, points, headers);
    if (!additions.length) return notice(t("no-exercises"));
    save("practiceReviews", mergeReviews(stored("practiceReviews"), additions));
    savedCount = points.length;
    notice(t("changes-saved"));
    paint();
  });
  block.append(row(action, status), chart, detail, turns, add);
  function paint() {
    action.textContent = t(
      controller ? "cancel-analysis" : points.length ? "resume-analysis" : "analyse-game",
    );
    action.hidden = !controller && points.length === positions.length;
    const progress = points.length + " / " + positions.length;
    status.textContent = [message && t(message), controller || points.length ? progress : ""]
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
    add.textContent = t(savedCount === points.length ? "train" : "add-to-training");
    plot(chart, points, moves.length, selected, changes);
    const value = points[selected]?.score || "…";
    chart.setAttribute("aria-valuenow", selected);
    chart.setAttribute("aria-valuetext", label(selected) + " · " + value);
    detail.replaceChildren(
      node("small", t("evaluation-for-white") + " · "),
      node("strong", label(selected) + " · " + value),
    );
    const before = points[selected - 1];
    if (points[selected] && before?.best && before.best !== moves[selected - 1].lan) {
      const best = notation(positions[selected - 1], [before.best]);
      if (best) detail.append(node("div", t("alternative") + " · " + best, "muted"));
    }
    turns.replaceChildren();
    if (changes.length) {
      turns.append(node("small", t("turning-points")));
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
      message = "board-busy";
      paint();
      return;
    }
    const anchor = { id: store.state.id, ply: store.state.ply, position: store.state.fen };
    const send = (op, value, more) => act(op, value, { ...anchor, ...more });
    controller = new AbortController();
    message = "analysing";
    paint();
    hooks.exitReview = stop;
    task = analyseGame(positions, points, send, controller.signal, paint)
      .then((result) => (message = result))
      .catch((error) => {
        console.warn(error);
        message = store.state?.reviewReady ? "analysis-stopped" : "board-busy";
      })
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
