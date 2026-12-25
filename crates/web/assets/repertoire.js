import { parserText } from "./pgn.js";
// Use chess.js for PGN syntax and legal moves, including every RAV.
// Limits mirror the card reader. Reject partial trees instead of saving a prefix.
import { Chess, parsePgn } from "./chess.js";

const start = new Chess().fen();
const limit = "Repertoire limit exceeded";
const bytes = (text) => new TextEncoder().encode(text).length;
const position = (fen) => fen.split(" ").slice(0, 4).join(" ");
export function chapter(event) {
  return {
    headers: { Event: event },
    result: "*",
    root: { fen: start, children: [], comment: "" },
  };
}

export function addMove(parent, move) {
  const game = new Chess(parent.fen);
  const played = game.move(move);
  if (!played.from || played.san === "--") throw Error("Invalid move");
  const existing = parent.children.find((n) => n.lan === played.lan);
  if (existing) return existing;
  const n = {
    parent,
    children: [],
    fen: game.fen(),
    lan: played.lan,
    san: played.san,
    label:
      parent.fen.split(" ")[5] +
      (played.color === "w" ? ". " : "… ") +
      played.san,
    comment: "",
    marks: "",
  };
  parent.children.push(n);
  return n;
}

// Chess.js stores the main move first and wraps sibling lines in a root
// node. Walk long main lines iteratively, recursing only for alternatives.
export function readStudy(text) {
  if (bytes(text) >= 2 * 1024 * 1024) throw Error(limit);
  let count = 0;
  function readLine(parent, source, depth) {
    if (depth >= 64) throw Error(limit);
    let first;
    for (let list = source.variations; list.length; ) {
      const [m, ...alternatives] = list;
      if (++count > 20000) throw Error(limit);
      const before = parent.children.length;
      const n = addMove(parent, m.move);
      if (parent.children.length === before) throw Error("Duplicate variation");
      first ??= n;
      n.comment = m.comment || "";
      n.marks =
        (m.suffix || []).join("") +
        (m.nag || []).map((id) => " $" + id).join("");
      for (const alt of alternatives) {
        if (!alt.variations.length) throw Error("Invalid move");
        const side = readLine(parent, alt, depth + 1);
        side.before = alt.comment;
      }
      list = m.variations;
      parent = n;
    }
    return first;
  }
  return text
    .trim()
    .split(/\r?\n\s*\r?\n(?=\[|\uFEFF\[)/)
    .map((raw) => {
      if (bytes(raw) > 256 * 1024) throw Error(limit);
      let parsed;
      try {
        // The bundled parser does not unescape quoted tag values. Mask only
        // escaped headers for parsing and put their decoded values back.
        const escaped = new Map();
        const body = raw
          .trim()
          .replace(
            /^\[(\w+)\s+"((?:[^"\\\r\n]|\\.)*)"\]\s*$/gm,
            (tag, key, value) => {
              if (!value.includes("\\")) return tag;
              escaped.set(key, value.replace(/\\(["\\])/g, "$1"));
              return tag.replace(value, "?");
            },
          );
        parsed = parsePgn(parserText(body));
        for (const [key, value] of escaped) parsed.headers[key] = value;
      } catch (e) {
        if (e instanceof RangeError) throw Error(limit);
        throw e;
      }
      const { headers, root, result } = parsed;
      if (
        (headers.FEN && position(headers.FEN) !== position(start)) ||
        (headers.Variant &&
          !/^(standard|chess|from position)$/i.test(headers.Variant))
      )
        throw Error("Unsupported starting position");
      const entry = chapter("");
      entry.headers = headers;
      entry.root.comment = root.comment || "";
      entry.result = result || headers.Result || "*";
      readLine(entry.root, root, 0);
      if (!entry.root.children.length) throw Error("Invalid move");
      return entry;
    });
}

function comment(text) {
  if (!text) return "";
  if (text.includes("}")) throw Error("Invalid comment");
  if ([...text].length > 240) throw Error(limit);
  return " {" + text + "}";
}

export function writeStudy(chapters, side) {
  let count = 0;
  function line(n, depth) {
    if (depth >= 64) throw Error(limit);
    let out = "";
    while (n) {
      if (++count > 20000) throw Error(limit);
      const { fen, children } = n.parent;
      const [, turn, , , , number] = fen.split(" ");
      if (out) out += " ";
      // A variation can have a leading comment. After promotion it is
      // part of the main sequence and its note belongs to the move.
      const leading = n.before && n !== children[0];
      if (leading) out += comment(n.before).trimStart() + " ";
      out +=
        number +
        (turn === "w" ? ". " : "... ") +
        n.san +
        n.marks +
        comment(
          n.before && !leading
            ? [n.before, n.comment].filter(Boolean).join(" ")
            : n.comment,
        );
      if (n === children[0]) {
        for (const other of children.slice(1))
          out += " (" + line(other, depth + 1) + ")";
      }
      n = n.children[0];
    }
    return out;
  }
  const pgn = chapters
    .map(({ headers, result, root }) => {
      if (!root.children.length) throw Error("Play a move first");
      const tags = { ...headers, Orientation: side, Result: result };
      const head = Object.entries(tags)
        .map(([name, value]) => {
          const tag =
            "[" +
            name +
            ' "' +
            value.replace(/["\\]/g, "\\$&").replace(/[\r\n]/g, " ") +
            '"]';
          if (bytes(tag) > 1024) throw Error(limit);
          return tag;
        })
        .join("\n");
      const body = (
        comment(root.comment) +
        " " +
        line(root.children[0], 0)
      ).trim();
      const text = head + "\n\n" + body + " " + result + "\n";
      if (bytes(text) + 1 > 256 * 1024) throw Error(limit);
      return text;
    })
    .join("\n");
  if (bytes(pgn) >= 2 * 1024 * 1024) throw Error(limit);
  return pgn;
}

// A reply present after a transposition or in another chapter also covers
// this position. Terminal positions need no reply.
export function coverage(chapters, side) {
  const covered = new Set(),
    ends = new Map();
  let moves = 0;
  for (const [index, { root }] of chapters.entries()) {
    const pending = [root];
    while (pending.length) {
      const at = pending.pop();
      moves += at.children.length;
      for (const child of at.children) pending.push(child);
      if (at.fen.split(" ")[1] !== side[0]) continue;
      const key = position(at.fen);
      if (at.children.length) covered.add(key);
      else if (!at.san?.endsWith("#")) ends.set(key, { index, at });
    }
  }
  const gaps = [];
  for (const [key, gap] of ends)
    if (!covered.has(key) && new Chess(gap.at.fen).moves().length)
      gaps.push(gap);
  return { moves, gaps, ready: covered.size > 0 };
}
