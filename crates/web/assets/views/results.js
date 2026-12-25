import { $, button, choose, node, paged, row, wrap } from "../dom.js";
import { locale, playerName, t } from "../locale.js";
import { gameText } from "../pgn.js";
import { scorecard, summarize, totals } from "../stats.js";
import { startReview } from "./replay.js";

// Charts run in the browser. The board returns only its bounded rating histories.
function ratingPlot(values, caption) {
  const box = node("div", "", "rating-plot");
  if (!values.length) return box;
  const canvas = node("canvas");
  canvas.width = 760;
  canvas.height = 120;
  canvas.setAttribute("role", "img");
  canvas.setAttribute("aria-label", values.join(", "));
  const ctx = canvas.getContext("2d");
  const low = Math.min(...values),
    high = Math.max(...values),
    delta = values.at(-1) - values[0];
  ctx.strokeStyle = getComputedStyle(document.documentElement).getPropertyValue("--accent");
  ctx.lineWidth = 4;
  values.forEach((value, i) => {
    const x = 10 + (i * 740) / (values.length - 1 || 1),
      y = high === low ? 60 : 110 - (100 * (value - low)) / (high - low);
    ctx.lineTo(x, y);
  });
  ctx.stroke();
  if (values.length > 1) box.append(canvas);
  const change = values.length > 1 ? " (" + (delta > 0 ? "+" : "") + delta + ")" : "";
  box.prepend(row(node("small", caption), node("strong", values.at(-1) + change)));
  return box;
}

function deviceProgress(data) {
  const box = wrap("details", "", node("summary", t("on-device") + " · " + t("rating")));
  box.append(node("small", t("rated-games") + " " + data.games));
  if (data.elo)
    box.append(
      ratingPlot(
        data.history.length ? data.history : [data.elo],
        "Elo" + (data.provisional ? " · " + t("provisional") : ""),
      ),
    );
  const p = data.puzzles;
  if (p) {
    box.append(
      node("h4", t("puzzles")),
      node(
        "small",
        [
          t("solved") + " " + p.solved,
          t("failed") + " " + p.failed,
          t("streak") + " " + p.streak,
        ].join(" · "),
      ),
    );
    if (p.solved + p.failed)
      box.append(ratingPlot(p.history.length ? p.history : [p.elo], t("rating")));
  }
  return box;
}

function standings(label, groups) {
  return paged([...groups], (rows) => {
    const table = node("table");
    table.append(wrap("tr", "", ...[label, "+", "=", "−", "*"].map((c) => node("th", c))));
    for (const [name, counts] of rows)
      table.append(wrap("tr", "", ...[name, ...counts].map((c) => node("td", c))));
    return table;
  });
}

const sides = { White: "white", Black: "black" };
const aids = { Unassisted: "unassisted", Assisted: "assisted", Unknown: "unknown" };

export function playerStats(players, device) {
  const box = node("div", "", "stats");
  if (device) box.append(deviceProgress(device));
  if (!players.size) {
    box.append(node("p", t("no-games")));
    return box;
  }
  const who = node("select");
  for (const name of players.keys()) who.add(new Option(playerName(name), name));
  if (players.has("Player")) who.value = "Player";
  const report = node("div");
  let filter = "All";
  who.onchange = refresh;
  box.append(
    row(
      wrap("label", "", t("player"), who),
      choose(
        t("assistance"),
        [["All", t("all")], ...Object.entries(aids).map(([key, id]) => [key, t(id)])],
        filter,
        (v) => {
          filter = v;
          refresh();
        },
      ),
    ),
    report,
  );
  const others = node("details");
  box.append(others);
  function refresh() {
    const scores = [];
    for (const [name, records] of players) {
      const included = filter === "All" ? records : records.filter((r) => r.aids === filter);
      if (included.length) scores.push([playerName(name), scorecard(included)]);
    }
    others.replaceChildren(node("summary", t("players")), standings(t("players"), scores));
    others.hidden = !scores.length;
    const { games, undated, annotated, errors, history } = summarize(
      players.get(who.value),
      filter,
    );
    report.replaceChildren();
    if (!games.length) return report.append(node("p", t("no-games")));
    const scoreBySide = totals(games, (r) => t(sides[r.side]));
    scoreBySide.set(t("all"), scorecard(games));
    const section = (key, content) => wrap("details", "", node("summary", key), content);
    report.append(
      node("small", t("wins-draws-losses") + " · * " + t("unfinished")),
      standings(t("side"), scoreBySide),
      node("small", t("games") + " " + games.length + " · " + t("unknown-date") + " " + undated),
    );
    if (history.length) {
      const recent = history.slice(-64);
      const range =
        recent.length > 1 ? recent[0].date + " → " + recent.at(-1).date : recent[0].date;
      report.append(
        ratingPlot(
          recent.map((g) => g.rating),
          "Elo · " + range,
        ),
      );
    }
    const average = annotated
      ? (errors / annotated).toLocaleString(locale, {
          maximumFractionDigits: 2,
        })
      : "—";
    report.append(
      node(
        "p",
        t("errors-per-game") + " " + average + " · " + t("annotated-games") + " " + annotated,
      ),
      section(
        t("assistance"),
        standings(
          t("assistance"),
          totals(games, (r) => t(aids[r.aids])),
        ),
      ),
      section(
        t("opponent"),
        standings(
          t("opponent"),
          totals(games, (r) => (r.engine ? t("engine") + " · " : "") + playerName(r.opponent)),
        ),
      ),
      section(
        t("opening"),
        standings(
          t("opening"),
          totals(games, (r) => r.opening),
        ),
      ),
      section(
        t("replay"),
        paged(games, (rows) =>
          wrap(
            "div",
            "game-log",
            ...rows.map((g) => {
              const link = button(t("replay"), () => {
                $("modal").close();
                startReview(gameText(g.item), g.firstError ?? g.firstTime ?? 0);
              });
              link.replaceChildren(
                node(
                  "strong",
                  [g.date || "?", playerName(g.opponent), g.item.h.Result || "*"].join(" · "),
                ),
                node(
                  "small",
                  [
                    t(sides[g.side]),
                    t(aids[g.aids]),
                    t("mistakes") + " " + (g.errors ?? "—"),
                    ...(g.firstTime ? [t("clock")] : []),
                  ].join(" · "),
                ),
              );
              return link;
            }),
          ),
        ),
      ),
    );
  }
  refresh();
  return box;
}
