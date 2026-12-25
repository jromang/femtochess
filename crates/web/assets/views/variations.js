import { act } from "../api.js";
import { diagram, draw } from "../board.js";
import { Chess } from "../chess.js";
import { $, board, button, choose, locale, node, notice, page, panel, row, t } from "../dom.js";
import { navigate } from "../router.js";
import { hooks, store } from "../store.js";
import { branch, comparisonRows, drawArrows, notation, root } from "../variations.js";
import { personalExplorer } from "./explorer.js";
import { startReview } from "./replay.js";

export function temporary(fen, personal = false) {
  if (hooks.exitTrial || store.state.guest || store.state.online) return;
  if (!store.state.paused && !confirm(t("Pause the game to explore variations?"))) return;
  page.hidden = true;
  $("workspace").hidden = false;
  const tree = root(fen);
  const library = personalExplorer(move, async (pgn, ply) => {
    if (!anchor.paused && !confirm(t("Leave exploration and resume the game?"))) return;
    await hooks.exitTrial?.(true);
    if (store.tab === "Analyse" && store.state && !store.state.online && !store.state.guest)
      startReview(pgn, ply);
  });
  let current = tree,
    pick,
    annotate = false,
    best;
  const report = node("div", "", "report");
  const path = row(),
    next = row();
  const back = button("Back", () => go(current.parent));
  let compare = false,
    elo = 1600,
    band = false,
    epoch = 0;
  const filters = row(
    choose(
      "Maia Elo",
      Array.from({ length: 21 }, (_, i) => [600 + 100 * i, String(600 + 100 * i)]),
      elo,
      (value) => {
        elo = Number(value);
        go(current);
      },
    ),
    choose(
      "Played games",
      [
        ["all", "All ratings"],
        ["band", "Same Elo band"],
      ],
      "all",
      (value) => {
        band = value === "band";
        go(current);
      },
    ),
  );
  filters.hidden = true;
  const toggle = button("Compare moves", () => {
    compare = !compare;
    filters.hidden = !compare;
    toggle.setAttribute("aria-pressed", String(compare));
    toggle.classList.toggle("active", compare);
    go(current);
  });
  toggle.setAttribute("aria-pressed", "false");
  const pen = button("Arrows", () => {
    annotate = !annotate;
    pen.setAttribute("aria-pressed", String(annotate));
    pen.classList.toggle("active", annotate);
    pick = null;
    paintBoard();
  });
  const arrows = () => [
    ...(best ? [[best, "#006bbddd"]] : []),
    ...current.arrows.map((m) => [m, "#c4450cdd"]),
  ];
  function overlay() {
    board.querySelector("canvas")?.remove();
    if (!best && !current.arrows.length) return;
    const canvas = node("canvas");
    canvas.width = canvas.height = 800;
    drawArrows(canvas.getContext("2d"), store.reversed, arrows());
    board.append(canvas);
  }
  function paintBoard() {
    draw(current.fen, click, null, pick ? [pick] : []);
    overlay();
  }
  function move(uci) {
    let target;
    try {
      target = branch(tree, current, uci);
    } catch {
      paintBoard();
      return notice("Try again");
    }
    if (!target) return notice("Variation limit reached");
    go(target);
  }
  function click(sq) {
    const from = pick;
    pick = null;
    if (!from) pick = sq;
    else if (from !== sq) {
      const uci = from + sq;
      if (annotate) {
        const list = current.arrows,
          at = list.indexOf(uci);
        if (at >= 0) list.splice(at, 1);
        else if (list.length < 8) list.push(uci);
        else notice("Clear arrows");
      } else {
        const promote = new Chess(current.fen).get(from)?.type === "p" && /[18]$/.test(sq);
        const suffix = promote ? prompt("Q R B N", "Q")?.toLowerCase() : "";
        if (!promote || suffix) return move(uci + suffix);
      }
    }
    paintBoard();
  }
  function go(target) {
    epoch++;
    current = target;
    library.update(target.fen);
    best = pick = null;
    paintBoard();
    back.disabled = current === tree;
    const trail = [];
    for (let n = current; n.parent; n = n.parent)
      trail.unshift(button(n.label, () => go(n), n === current ? "quiet active" : "quiet"));
    path.replaceChildren(...trail);
    path.scrollLeft = path.scrollWidth;
    next.replaceChildren(...current.children.map((n) => button("↳ " + n.label, () => go(n))));
    report.replaceChildren(node("small", t("Analysing…")));
    if (!pending) schedule(180);
  }
  function comparison(data) {
    const sample = data.sample;
    const percent = (p) =>
      p == null
        ? "—"
        : p.toLocaleString(locale, {
            style: "percent",
            maximumFractionDigits: 1,
          });
    const table = node("table", "", "comparison");
    const header = table.createTHead().insertRow();
    for (const text of [t("Move"), data.source, "Maia " + data.elo, t("Played")])
      header.append(node("th", text));
    const body = table.createTBody();
    for (const r of comparisonRows(data)) {
      const san = notation(current.fen, [r.uci]);
      if (!san) continue;
      const tr = body.insertRow();
      tr.insertCell().append(button(san, () => move(r.uci)));
      tr.insertCell().textContent = r.score ?? "—";
      tr.insertCell().textContent = percent(r.probability);
      const played = tr.insertCell();
      played.textContent = percent(r.frequency);
      if (r.count != null) played.append(node("small", r.count.toLocaleString(locale)));
    }
    if (sample) {
      const [low, high] = sample.range || [];
      const range =
        low == null ? t("All ratings") : "Elo " + low + (high == null ? "+" : "–" + high);
      report.append(
        node(
          "small",
          [
            sample.source,
            range,
            sample.games ? t("Games") + " " + sample.games.toLocaleString(locale) : t("No games"),
          ]
            .filter(Boolean)
            .join(" · "),
        ),
      );
    } else if (!data.sampleBusy)
      report.append(node("small", t("Played games") + " · " + t("Unavailable")));
    if (!data.maiaBusy && !data.maia.length)
      report.append(node("small", "Maia · " + t("Unavailable")));
    if (!data.busy && !data.lines.length)
      report.append(node("small", data.source + " · " + t("Unavailable")));
    if (body.rows.length)
      report.append(
        table,
        node("small", t("Evaluation for White") + " · — " + t("Outside the selection")),
      );
  }
  function show(data) {
    library.update(current.fen, data);
    const side = current.fen.split(" ")[1] === "w" ? "White" : "Black";
    const lines = node("div");
    best = null;
    for (const line of data.lines) {
      const san = notation(current.fen, line.moves);
      if (!san) continue;
      best ??= line.moves[0];
      const dtz = line.dtz == null ? "" : " · DTZ " + line.dtz;
      lines.append(button(line.score + dtz + "  " + san, () => move(line.moves[0])));
    }
    overlay();
    const depth = data.depth ? " · " + t("Depth") + " " + data.depth : "";
    report.replaceChildren(node("strong", [t(side), data.opening].filter(Boolean).join(" · ")));
    if (compare && !data.gameOver) comparison(data);
    if (best)
      report.append(node("small", data.source + depth + " · " + t("Evaluation for White")), lines);
    if (data.busy) report.append(node("small", t("Analysing…")));
    else if (!best && (!compare || data.gameOver))
      report.append(
        node(
          "small",
          t(new Chess(current.fen).isGameOver() ? "Game over" : "No analysis available"),
        ),
      );
    if (data.moves.length) {
      report.append(
        node("small", t("Opening") + " · " + t("Wins / draws / losses") + " · " + t(side)),
      );
      for (const m of data.moves) {
        const san = notation(current.fen, [m.uci]);
        if (!san) continue;
        const rating = m.rating ? " · Elo " + m.rating : "";
        report.append(
          button(san + "  " + [m.wins, m.draws, m.losses].join(" / ") + rating, () => move(m.uci)),
        );
      }
    }
  }

  // Serialise position changes, polls and exit. Only the newest diagram matters.
  const anchor = {
    id: store.state.id,
    ply: store.state.ply,
    position: store.state.fen,
    paused: store.state.paused,
  };
  let rev,
    sent,
    timeout,
    pending,
    closed = false;
  async function update() {
    const target = current,
      version = epoch;
    if (sent !== version) {
      rev = await act("explore", target.fen, {
        ...anchor,
        ...(compare ? { elo, band } : {}),
        confirmed: true,
        revision: rev,
      });
      sent = version;
      if (closed || sent !== epoch) return 120;
    }
    const data = await act("exploreStatus", undefined, {
      ...anchor,
      revision: rev,
    });
    if (closed || sent !== epoch) return 120;
    show(data);
    return data.busy ? 450 : 3000;
  }
  function schedule(delay) {
    clearTimeout(timeout);
    timeout = setTimeout(async () => {
      pending = update();
      try {
        const delay = await pending;
        if (!closed) schedule(delay);
      } catch {
        if (!closed) {
          notice("Try again");
          await navigate("Play");
        }
      } finally {
        pending = null;
      }
    }, delay);
  }
  hooks.exitTrial = async (resume) => {
    hooks.exitTrial = null;
    closed = true;
    clearTimeout(timeout);
    panel.replaceChildren();
    board.replaceChildren();
    if (!resume) return;
    // A final position may still be awaiting its revision.
    try {
      await pending;
      if (rev !== undefined) await act("endExplore", undefined, { ...anchor, revision: rev });
    } catch {
      notice("Try again");
    }
  };
  store.tab = "Analyse";
  hooks.refreshGuide = store.revision = null;
  for (const b of $("nav").children) b.classList.toggle("active", b.textContent === t(store.tab));
  $("topSide").hidden = $("bottomSide").hidden = true;
  path.classList.add("trail");
  panel.replaceChildren(
    row(
      button("Return to game", () => navigate("Play"), ""),
      back,
      button("Flip", () => {
        store.reversed = !store.reversed;
        paintBoard();
      }),
    ),
    row(
      pen,
      button("Clear arrows", () => {
        current.arrows = [];
        pick = null;
        paintBoard();
      }),
      button("PNG", () => diagram(current.fen, arrows())),
      toggle,
      library.toggle,
    ),
    filters,
    path,
    next,
    library.box,
    report,
  );
  go(tree);
  schedule(0);
  if (personal) return library.open(true);
}
