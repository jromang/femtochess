import { parserText } from "./pgn.js";
import { parsePgn } from "./chess.js";
import { tutorHint } from "./training.js";

const timeTag = /\[%(clk|emt)\s+(\d+:[0-5]\d:[0-5]\d(?:\.\d+)?)\s*\]/gi;

// Index by ply, since the same position can occur with different clocks.
export function* mainLine(raw) {
  const { root, headers } = parsePgn(parserText(raw));
  let side = headers.FEN?.split(/\s+/)[1] === "b" ? "Black" : "White";
  let ply = 0;
  for (let m = root.variations[0]; m; m = m.variations[0]) {
    const comment = m.comment || "";
    const times = {};
    for (const [, key, value] of comment.matchAll(timeTag))
      times[key.toLowerCase()] = value;
    const mistake =
      m.nag?.some((n) => ["2", "4", "6"].includes(n)) ||
      ["?", "??", "?!"].includes(m.suffix?.join("")) ||
      !!tutorHint(comment);
    const marked =
      mistake ||
      m.nag?.some((n) => ["1", "3", "5"].includes(n)) ||
      !!m.suffix?.length;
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

function gameMarks(raw) {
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
  if (!annotated) marks.White.errors = marks.Black.errors = null;
  return marks;
}

function calendar(day) {
  if (!/^\d{4}\.\d\d\.\d\d$/.test(day)) return null;
  const iso = day.replaceAll(".", "-");
  const date = new Date(iso + "T00:00:00Z");
  return Number.isFinite(date.getTime()) && date.toISOString().startsWith(iso)
    ? iso
    : null;
}

function assistance(value) {
  if (value === "none") return "Unassisted";
  if (
    value &&
    value
      .split(/\s+/)
      .some((v) => ["undo", "hint", "switch", "now"].includes(v))
  )
    return "Assisted";
  return "Unknown";
}

export function addRecord(players, item) {
  if (item.unknown) return;
  const { h } = item;
  const utc = calendar(h.UTCDate);
  const date = calendar(h.Date) || utc;
  const time = /^(?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d$/.test(h.UTCTime)
    ? h.UTCTime
    : "";
  const order = (utc || date) + time;
  const opening =
    [h.ECO, h.Opening].filter((v) => v && v !== "?").join(" · ") || "?";
  const aids = assistance(h.FemtoAids);
  item.marks ??= gameMarks(item.raw);
  for (const side of ["White", "Black"]) {
    const player = h[side];
    if (!player || player === "?") continue;
    const other = side === "White" ? "Black" : "White";
    const opponent = h[other] || "?";
    const result =
      h.Result === "1/2-1/2"
        ? 1
        : ["1-0", "0-1"].includes(h.Result)
          ? (h.Result === "1-0") === (side === "White")
            ? 0
            : 2
          : 3;
    const elo = h[side + "Elo"];
    const rating = date && /^[1-9]\d{0,3}$/.test(elo) ? Number(elo) : null;
    const engine = h[other + "Type"]?.toLowerCase() === "program";
    if (!players.has(player)) players.set(player, []);
    players.get(player).push({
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

export function scorecard(records) {
  const counts = [0, 0, 0, 0];
  for (const record of records) counts[record.result]++;
  return counts;
}

export function totals(records, key) {
  const groups = new Map();
  for (const row of records) {
    const label = key(row);
    if (!groups.has(label)) groups.set(label, [0, 0, 0, 0]);
    groups.get(label)[row.result]++;
  }
  return groups;
}

export function summarize(records, filter) {
  const games = records.filter((r) => filter === "All" || r.aids === filter);
  const dated = games
    .filter((r) => r.date)
    .sort((a, b) => a.order.localeCompare(b.order));
  const annotated = games.filter((r) => r.errors !== null);
  return {
    games,
    undated: games.length - dated.length,
    history: dated.filter((r) => r.rating !== null),
    annotated: annotated.length,
    errors: annotated.reduce((sum, r) => sum + r.errors, 0),
  };
}
