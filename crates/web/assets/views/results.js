import { paper } from "../board.js";
import { $, button, choose, joined, node, paged, row, wrap } from "../dom.js";
import { locale, playerName, t } from "../locale.js";
import { gameText } from "../pgn.js";
import { scorecard, summarize, totals } from "../stats.js";
import { startReview } from "./replay.js";

/** @import { Progress } from "../api-types.d.ts" */
/** @import { MessageId } from "../locale.js" */
/** @import { Aids, Counts, Played, Side } from "../stats.js" */

/** @type {Record<Side, MessageId>} */
const sideTexts = { White: "white", Black: "black" };
/** @type {Record<Aids, MessageId>} */
const aidTexts = { Unassisted: "unassisted", Assisted: "assisted", Unknown: "unknown" };

/** How many of the last ratings are drawn. */
const RATINGS = 64;

/**
 * A curve of ratings, the last one written. The board returns only its bounded histories.
 * @param {number[]} values
 * @param {string} caption
 */
function ratingPlot(values, caption) {
  const box = node("div", "", "rating-plot");
  const last = values.at(-1);
  if (last === undefined) return box;
  if (values.length === 1) {
    box.append(row(node("small", caption), node("strong", last)));
    return box;
  }
  const change = last - values[0];
  const canvas = node("canvas");
  canvas.width = 760;
  canvas.height = 120;
  canvas.setAttribute("role", "img");
  canvas.setAttribute("aria-label", values.join(", "));
  const ctx = paper(canvas);
  const low = Math.min(...values),
    high = Math.max(...values);
  ctx.lineWidth = 4;
  for (const [i, value] of values.entries()) {
    const x = 10 + (i * 740) / (values.length - 1),
      y = high === low ? 60 : 110 - (100 * (value - low)) / (high - low);
    ctx.lineTo(x, y);
  }
  const paint = () => {
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.strokeStyle = getComputedStyle(document.documentElement).getPropertyValue("--accent");
    ctx.stroke();
  };
  canvas.addEventListener("palettechange", paint);
  paint();
  const text = `${last} (${change > 0 ? "+" : ""}${change})`;
  box.append(row(node("small", caption), node("strong", text)), canvas);
  return box;
}

/** The ratings that the board keeps. @param {Progress} data */
function deviceProgress({ games, elo, history, provisional, puzzles }) {
  const box = wrap("details", "", node("summary", joined(t("on-device"), t("rating"))));
  box.append(node("small", `${t("rated-games")} ${games}`));
  if (elo)
    box.append(
      ratingPlot(history.length ? history : [elo], joined("Elo", provisional && t("provisional"))),
    );
  if (!puzzles) return box;
  const { solved, failed, streak } = puzzles;
  const counts = [t("solved"), solved, "·", t("failed"), failed, "·", t("streak"), streak];
  box.append(node("h4", t("puzzles")), node("small", counts.join(" ")));
  if (solved + failed)
    box.append(ratingPlot(puzzles.history.length ? puzzles.history : [puzzles.elo], t("rating")));
  return box;
}

/**
 * @param {string} heading
 * @param {Iterable<[string, Counts]>} groups
 */
function standings(heading, groups) {
  return paged([...groups], (rows) => {
    const table = node("table");
    table.append(wrap("tr", "", ...[heading, "+", "=", "−", "*"].map((c) => node("th", c))));
    for (const [name, counts] of rows)
      table.append(wrap("tr", "", ...[name, ...counts].map((c) => node("td", c))));
    return table;
  });
}

/**
 * @param {string} heading
 * @param {Node} content
 */
const section = (heading, content) => wrap("details", "", node("summary", heading), content);

/** A game to replay, from its first mistake if it has one. @param {Played} game */
function gameLink(game) {
  const link = button("", () => {
    $("modal").close();
    startReview(gameText(game.item), game.firstError ?? game.firstTime ?? 0);
  });
  link.append(
    node("strong", joined(game.date || "?", playerName(game.opponent), game.item.h.Result || "*")),
    node(
      "small",
      joined(
        t(sideTexts[game.side]),
        t(aidTexts[game.aids]),
        `${t("mistakes")} ${game.errors ?? "—"}`,
        game.firstTime !== undefined && t("clock"),
      ),
    ),
  );
  return link;
}

/**
 * What a player did in these games.
 * @param {Played[]} records
 * @param {string} filter
 * @returns {Node[]}
 */
function playerReport(records, filter) {
  const { games, undated, annotated, errors, history } = summarize(records, filter);
  if (!games.length) return [node("p", t("no-games"))];
  const bySide = totals(games, (r) => t(sideTexts[r.side]));
  bySide.set(t("all"), scorecard(games));
  const recent = history.slice(-RATINGS);
  const [first, last] = [recent[0]?.date, recent.at(-1)?.date];
  const dates = recent.length > 1 ? `${first} → ${last}` : first;
  const average = annotated
    ? (errors / annotated).toLocaleString(locale, { maximumFractionDigits: 2 })
    : "—";
  /** @type {(id: MessageId, key: (record: Played) => string) => Node} */
  const by = (id, key) => section(t(id), standings(t(id), totals(games, key)));
  return [
    node("small", joined(t("wins-draws-losses"), `* ${t("unfinished")}`)),
    standings(t("side"), bySide),
    node("small", joined(`${t("games")} ${games.length}`, `${t("unknown-date")} ${undated}`)),
    ...(recent.length
      ? [
          ratingPlot(
            recent.flatMap((g) => g.rating ?? []),
            `Elo · ${dates}`,
          ),
        ]
      : []),
    node("p", joined(`${t("errors-per-game")} ${average}`, `${t("annotated-games")} ${annotated}`)),
    by("assistance", (r) => t(aidTexts[r.aids])),
    by("opponent", (r) => joined(r.engine && t("engine"), playerName(r.opponent))),
    by("opening", (r) => r.opening),
    section(
      t("replay"),
      paged(games, (rows) => wrap("div", "game-log", ...rows.map(gameLink))),
    ),
  ];
}

/**
 * The results of each player of these games, and the board's own ratings.
 * @param {Map<string, Played[]>} players
 * @param {Progress | null} device
 */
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
  who.onchange = () => refresh();
  let filter = "All";
  const report = node("div");
  const others = node("details");
  function refresh() {
    const scores = [...players].flatMap(([name, records]) => {
      const { games } = summarize(records, filter);
      return games.length
        ? [/** @type {[string, Counts]} */ ([playerName(name), scorecard(games)])]
        : [];
    });
    others.hidden = !scores.length;
    others.replaceChildren(node("summary", t("players")), standings(t("players"), scores));
    report.replaceChildren(...playerReport(players.get(who.value) ?? [], filter));
  }
  box.append(
    row(
      wrap("label", "", t("player"), who),
      choose(
        t("assistance"),
        [
          ["All", t("all")],
          ...Object.entries(aidTexts).map(([key, id]) => /** @type {const} */ ([key, t(id)])),
        ],
        filter,
        (value) => {
          filter = value;
          refresh();
        },
      ).label,
    ),
    report,
    others,
  );
  refresh();
  return box;
}
