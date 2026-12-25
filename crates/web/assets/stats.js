import { parsePgn } from "./chess.js";
import { parserText } from "./pgn.js";
import { tutorHint } from "./training.js";

/** @import { Headers, Text } from "./pgn.js" */
/** @typedef {"White" | "Black"} Side */
/** @typedef {"Unassisted" | "Assisted" | "Unknown"} Aids */
/** @typedef {{ errors: number | null, firstError?: number, firstTime?: number }} Marks */
/** @typedef {[wins: number, draws: number, losses: number, unfinished: number]} Counts */
/** @typedef {Text & { h: Headers, marks?: Record<Side, Marks> }} Item A game of the library. */
/**
 * A game from the point of view of one of its players. `result` is a place in `Counts`.
 * @typedef {Marks & {
 *   item: Item,
 *   side: Side,
 *   opponent: string,
 *   engine: boolean,
 *   date: string | null,
 *   order: string,
 *   opening: string,
 *   aids: Aids,
 *   result: 0 | 1 | 2 | 3,
 *   rating: number | null,
 * }} Played
 */
/**
 * A move of the main line, with its notes and its times.
 * @typedef {{
 *   ply: number,
 *   side: Side,
 *   marked: boolean,
 *   mistake: boolean,
 *   comment: string,
 *   clk?: string,
 *   emt?: string,
 * }} Note
 */

const timeTag = /\[%(clk|emt)\s+(\d+:[0-5]\d:[0-5]\d(?:\.\d+)?)\s*\]/gi;

// Index by ply, since the same position can occur with different clocks.
/**
 * @param {string} raw
 * @returns {Generator<Note>}
 */
export function* mainLine(raw) {
  const { root, headers } = parsePgn(parserText(raw));
  /** @type {Side} */
  let side = headers.FEN?.split(/\s+/)[1] === "b" ? "Black" : "White";
  let ply = 0;
  for (let m = root.variations[0]; m; m = m.variations[0]) {
    const comment = m.comment || "";
    /** @type {Record<string, string>} */
    const times = {};
    for (const [, key, value] of comment.matchAll(timeTag)) times[key.toLowerCase()] = value;
    const mistake =
      m.nag?.some((n) => ["2", "4", "6"].includes(n)) ||
      ["?", "??", "?!"].includes(m.suffix?.join("") ?? "") ||
      !!tutorHint(comment);
    const marked = mistake || m.nag?.some((n) => ["1", "3", "5"].includes(n)) || !!m.suffix?.length;
    yield {
      ply: ++ply,
      side,
      marked,
      mistake,
      ...times,
      comment: comment.replace(timeTag, "").trim(),
    };
    side = side === "White" ? "Black" : "White";
  }
}

/**
 * @param {string} raw
 * @returns {Record<Side, Marks>}
 */
function gameMarks(raw) {
  /** @type {Record<Side, { errors: number, firstError?: number, firstTime?: number }>} */
  const marks = { White: { errors: 0 }, Black: { errors: 0 } };
  let annotated = false;
  for (const m of mainLine(raw)) {
    const row = marks[m.side];
    if (m.marked) annotated = true;
    if (m.mistake) {
      row.errors++;
      row.firstError ??= m.ply;
    }
    if (m.clk || m.emt) row.firstTime ??= m.ply;
  }
  // A game nobody annotated is not a game without a mistake.
  if (!annotated)
    return { White: { ...marks.White, errors: null }, Black: { ...marks.Black, errors: null } };
  return marks;
}

/** @param {string | undefined} day */
function calendar(day) {
  if (!day || !/^\d{4}\.\d\d\.\d\d$/.test(day)) return null;
  const iso = day.replaceAll(".", "-");
  const date = new Date(`${iso}T00:00:00Z`);
  return Number.isFinite(date.getTime()) && date.toISOString().startsWith(iso) ? iso : null;
}

/**
 * @param {string | undefined} value
 * @returns {Aids}
 */
function assistance(value) {
  if (value === "none") return "Unassisted";
  if (value?.split(/\s+/).some((v) => ["undo", "hint", "switch", "now"].includes(v)))
    return "Assisted";
  return "Unknown";
}

/**
 * @param {Map<string, Played[]>} players
 * @param {Item} item
 */
export function addRecord(players, item) {
  if (item.unknown) return;
  const { h } = item;
  const utc = calendar(h.UTCDate);
  const date = calendar(h.Date) || utc;
  const time = /^(?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d$/.test(h.UTCTime ?? "") ? h.UTCTime : "";
  const order = `${utc || date}${time}`;
  const opening = [h.ECO, h.Opening].filter((v) => v && v !== "?").join(" · ") || "?";
  const aids = assistance(h.FemtoAids);
  item.marks ??= gameMarks(item.raw);
  for (const side of /** @type {const} */ (["White", "Black"])) {
    const player = h[side];
    if (!player || player === "?") continue;
    const other = side === "White" ? "Black" : "White";
    const opponent = h[other] || "?";
    /** @type {Played["result"]} */
    const result =
      h.Result === "1/2-1/2"
        ? 1
        : h.Result === "1-0" || h.Result === "0-1"
          ? (h.Result === "1-0") === (side === "White")
            ? 0
            : 2
          : 3;
    const elo = h[`${side}Elo`] ?? "";
    const rating = date && /^[1-9]\d{0,3}$/.test(elo) ? Number(elo) : null;
    const engine = h[`${other}Type`]?.toLowerCase() === "program";
    const records = players.get(player) ?? [];
    players.set(player, records);
    records.push({
      item,
      side,
      opponent,
      engine,
      date,
      order,
      opening,
      aids,
      result,
      rating,
      ...item.marks[side],
    });
  }
}

/**
 * @param {Played[]} records
 */
export function scorecard(records) {
  /** @type {Counts} */
  const counts = [0, 0, 0, 0];
  for (const record of records) counts[record.result]++;
  return counts;
}

/**
 * @param {Played[]} records
 * @param {(record: Played) => string} key
 */
export function totals(records, key) {
  /** @type {Map<string, Counts>} */
  const groups = new Map();
  for (const row of records) {
    const label = key(row);
    const counts = groups.get(label) ?? [0, 0, 0, 0];
    counts[row.result]++;
    groups.set(label, counts);
  }
  return groups;
}

/**
 * @param {Played[]} records
 * @param {string} filter
 */
export function summarize(records, filter) {
  const games = records.filter((r) => filter === "All" || r.aids === filter);
  const dated = games.filter((r) => r.date).sort((a, b) => a.order.localeCompare(b.order));
  const annotated = games.flatMap((r) => r.errors ?? []);
  return {
    games,
    undated: games.length - dated.length,
    history: dated.filter((r) => r.rating !== null),
    annotated: annotated.length,
    errors: annotated.reduce((sum, errors) => sum + errors, 0),
  };
}
