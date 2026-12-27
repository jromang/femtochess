import { ask, command, seen } from "../api.js";
import { clockText, draw } from "../board.js";
import { Chess } from "../chess.js";
import {
  button,
  choose,
  comparisonTable,
  download,
  input,
  joined,
  node,
  page,
  report,
  row,
  title,
  wrap,
} from "../dom.js";
import { controls, defaults, Match, pair, playReply, timeControl } from "../duel.js";
import { Refusal } from "../errors.js";
import { t } from "../locale.js";
import { navigate } from "../router.js";
import { isOwner, localPlayer, save, store, stored } from "../store.js";

/** @import { Anchor, Program, VintageMachine, VintageTurn } from "../api-types.d.ts" */
/** @import { Names } from "../duel.js" */
/** @typedef {{ host: HTMLElement, names: Names, here: ()=>boolean, info: HTMLElement, remove: HTMLButtonElement, keep: (match:Match|null)=>void }} View */

const key = "vintageMatch";

/** @param {Program[]} machines */
export function tournament(machines) {
  /** @param {VintageMachine} id */
  function name(id) {
    const program = machines.find((m) => m.id === id && m.availability === "builtIn");
    if (!program) throw new Refusal("choice-gone");
    return program.name;
  }
  const names = { microchess: name("microchess"), turochamp: name("turochamp") };
  const host = node("div", "", "duel");
  page.replaceChildren(
    row(
      title(t("duel")),
      button(t("back"), () => navigate("Vintage")),
    ),
    host,
  );
  const player = store.library;
  const here = () => host.isConnected && isOwner() && store.library === player;
  const persistent = localPlayer() !== "guest";
  let snapshot = JSON.stringify(stored(key));
  /** @param {Match | null} match */
  function keep(match) {
    if (!persistent) return;
    if (JSON.stringify(stored(key)) !== snapshot) throw new Refusal("duel-changed");
    const sheet = match?.sheet() ?? {};
    try {
      save(key, sheet);
      snapshot = JSON.stringify(sheet);
    } catch (cause) {
      throw new Refusal("could-not-save-progress", { cause });
    }
  }

  function discard() {
    if (!confirm(t("duel-discard"))) return;
    keep(null);
    setup(view);
  }
  const remove = button(t("discard"), discard);
  const info = node("p", t(persistent ? "duel-clock" : "duel-guest"), "muted");
  const view = { host, names, here, info, remove, keep };
  if (snapshot === "{}") setup(view);
  else {
    try {
      scoreboard(view, Match.restore(JSON.parse(snapshot)), false);
    } catch (error) {
      report(error);
      host.replaceChildren(node("p", t("invalid-record")), remove);
    }
  }
}

/** @param {View} view */
function setup(view) {
  const { host, names, info, here, keep } = view;
  const fen = input("FEN", defaults.fen);
  const lines = node("textarea");
  lines.rows = 3;
  lines.maxLength = 512;
  lines.value = defaults.lines;
  const clock = choose(
    t("time-control"),
    controls.map((c) => [timeControl(c), `${clockText(c.seconds)} + ${c.increment}`]),
    defaults.control,
  );
  const preview = node("div", "", "mini-board");
  const output = node("div");
  const compare = button(t("compare-moves"), () => begin(true));
  const start = button(t("start"), () => begin(false), "");
  const form = wrap(
    "article",
    "",
    node("h3", joined(names.microchess, names.turochamp)),
    node("p", t("duel-openings")),
    wrap("label", "", "FEN", fen),
    wrap("label", "", t("opening"), lines),
    row(clock.label, compare, start),
    output,
  );
  host.replaceChildren(info, wrap("div", "duel-layout", form, preview));
  const read = () =>
    new Match({ fen: fen.value.trim(), lines: lines.value, control: clock.select.value });
  function update() {
    output.replaceChildren();
    try {
      draw(read().current.game.fen(), null, { target: preview });
    } catch (error) {
      if (!(error instanceof Refusal)) throw error;
      preview.replaceChildren();
    }
  }
  update();
  lines.oninput = fen.oninput = update;
  /** @param {boolean} comparing */
  async function begin(comparing) {
    const match = read();
    const controls = [compare, start, fen, lines, clock.select];
    for (const field of controls) field.disabled = true;
    output.replaceChildren(node("p", t("phase-thinking")));
    try {
      if (!(await ask({ isLegal: { fen: match.setup.fen } })))
        throw new Refusal("invalid-position");
      if (!here()) return;
      if (comparing) await comparison(match, names, output, here);
      else {
        keep(match);
        scoreboard(view, match, true);
      }
    } finally {
      for (const field of controls) field.disabled = false;
      if (!output.querySelector("table")) output.replaceChildren();
    }
  }
}

/** @param {View} view @param {Match} match @param {boolean} start */
function scoreboard({ host, names, info, here, keep, remove }, match, start) {
  const results = node("div");
  const preview = node("div", "", "mini-board");
  const state = node("div", "", "duel-state");
  const toggle = button(t("resume"), () => (running ? pause() : play()), "");
  const pgn = button("PGN", () => download("Vintage.pgn", match.pgn(names, t("duel"))));
  const active = wrap("article", "", state, preview, row(pgn, toggle, remove));
  host.replaceChildren(info, wrap("div", "duel-layout", active, results));
  let running = false;
  function refresh() {
    const round = match.current;
    draw(round.game.fen(), null, { target: preview });
    const position = Math.min(match.finished + 1, match.rounds.length);
    const clocks = (/** @type {"w"|"b"} */ side) =>
      `${names[round.players[side]]} ${clockText(Math.ceil(round.left[side] / 1000))}`;
    state.replaceChildren(
      node(
        "strong",
        joined(
          `${t("round")} ${position}/${match.rounds.length}`,
          `${clockText(match.clock.seconds)} + ${match.clock.increment}`,
        ),
      ),
      node("div", joined(t("white"), clocks("w"))),
      node("div", joined(t("black"), clocks("b"))),
      node(
        "div",
        joined(round.last, running && !match.done ? t("phase-thinking") : round.outcome?.result),
      ),
    );
    results.replaceChildren(standings(match, names), scores(match, names));
    toggle.hidden = match.done;
    toggle.textContent = t(running ? "pause" : "resume");
    remove.disabled = running;
  }
  function pause() {
    running = false;
    toggle.disabled = true;
    refresh();
  }
  async function play() {
    running = true;
    refresh();
    const anchor = seen();
    const live = () => here() && active.isConnected && running;
    try {
      while (live() && !match.done) {
        const reply = await turn(
          match.current.request(),
          anchor,
          () => here() && active.isConnected,
        );
        if (!reply || !live()) break;
        match.record(reply);
        keep(match);
        refresh();
      }
    } finally {
      running = false;
      toggle.disabled = false;
      if (here() && active.isConnected) refresh();
    }
  }
  refresh();
  if (start) return play().catch(report);
}

/** @param {VintageTurn} vintageTurn @param {Anchor} anchor @param {()=>boolean} live */
async function turn(vintageTurn, anchor, live) {
  const ticket = await command({ vintageTurn }, anchor);
  while (live()) {
    await new Promise((resolve) => setTimeout(resolve, 100));
    if (!live()) break;
    const reply = await command({ vintageStatus: { ticket } }, anchor);
    if (reply) return reply;
  }
  return null;
}

/** @param {Match} match @param {Names} names @param {HTMLElement} output @param {()=>boolean} live */
async function comparison(match, names, output, live) {
  const anchor = seen();
  const { table, body } = comparisonTable([t("engine"), t("move"), t("move-time")]);
  for (const id of pair) {
    const reply = await turn(match.current.request(id), anchor, live);
    if (!reply || !live()) return;
    const game = new Chess(match.current.game.fen());
    const move = playReply(game, reply);
    body
      .insertRow()
      .append(
        node("td", names[id]),
        node("td", move?.san ?? t("duel-resigns")),
        node("td", `${reply.elapsedMs} ms`),
      );
  }
  output.replaceChildren(table);
}

/** @param {Match} match @param {Names} names */
function standings(match, names) {
  const { table, body } = comparisonTable([t("engine"), t("games"), t("duel-points")]);
  for (const { machine, points } of match.standings())
    body
      .insertRow()
      .append(node("td", names[machine]), node("td", match.finished), node("td", points));
  return table;
}

/** @param {Match} match @param {Names} names */
function scores(match, names) {
  const { table, body } = comparisonTable([t("round"), t("white"), t("results")]);
  for (const [index, round] of match.rounds.entries()) {
    if (!round.outcome) break;
    const result = node("td", round.outcome.result);
    result.append(node("small", t(round.outcome.reason)));
    body.insertRow().append(node("td", index + 1), node("td", names[round.players.w]), result);
  }
  return table;
}
