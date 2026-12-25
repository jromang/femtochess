// Use chess.js for PGN syntax and legal moves, including every RAV.
// Limits mirror the card reader. Reject partial trees instead of saving a prefix.
import { Chess, parsePgn } from "./chess.js";
import { Refusal } from "./errors.js";
import { gamesOf, parserText } from "./pgn.js";
import { numbered } from "./position.js";

/** @import { PgnNode } from "./chess.js" */
/** @import { MessageId } from "./locale.js" */
/**
 * A position of a repertoire, and the moves written from it. The chapter's root has no move.
 * @typedef {{
 *   fen: string,
 *   children: Move[],
 *   comment: string,
 *   parent?: Line,
 *   lan?: string,
 *   san?: string,
 *   label?: string,
 *   marks?: string,
 *   before?: string,
 * }} Line
 */
/** @typedef {Line & { parent: Line, lan: string, san: string, label: string, marks: string }} Move */
/** @typedef {{ headers: Record<string, string>, result: string, root: Line }} Chapter */
/** @typedef {"white" | "black"} Side */
/** @typedef {{ index: number, at: Line }} Gap A position of the player's with no reply. */

/** The card reader's limits, in bytes. */
export const maxStudy = 2 * 1024 * 1024;
const maxChapter = 256 * 1024;
/** And in moves. */
export const maxMoves = 20000;

const start = new Chess().fen();
const limit = "repertoire-too-long";
const bytes = (/** @type {string} */ text) => new TextEncoder().encode(text).length;
const position = (/** @type {string} */ fen) => fen.split(" ").slice(0, 4).join(" ");
/**
 * The side that a study is seen from.
 * @param {Chapter} chapter
 * @returns {Side}
 */
export const sideOf = ({ headers }) =>
  headers.Orientation?.toLowerCase() === "black" ? "black" : "white";

/**
 * @param {string} event
 * @returns {Chapter}
 */
export function chapter(event) {
  return {
    headers: { Event: event },
    result: "*",
    root: { fen: start, children: [], comment: "" },
  };
}

/**
 * The position after a move, written once.
 * @param {Line} parent
 * @param {string} move
 */
export function addMove(parent, move) {
  const game = new Chess(parent.fen);
  const played = game.move(move);
  if (!played.from || played.san === "--") throw Error("Invalid move");
  const existing = parent.children.find((n) => n.lan === played.lan);
  if (existing) return existing;
  /** @type {Move} */
  const n = {
    parent,
    children: [],
    fen: game.fen(),
    lan: played.lan,
    san: played.san,
    label: numbered(parent.fen, played.san),
    comment: "",
    marks: "",
  };
  parent.children.push(n);
  return n;
}

// Chess.js stores the main move first and wraps sibling lines in a root
// node. Walk long main lines iteratively, recursing only for alternatives.
/**
 * @param {string} text
 * @returns {Chapter[]}
 */
export function readStudy(text) {
  if (bytes(text) >= maxStudy) throw new Refusal(limit);
  let count = 0;
  /**
   * @param {Line} parent
   * @param {Omit<PgnNode, "move">} source
   * @param {number} depth
   */
  function readLine(parent, source, depth) {
    if (depth >= 64) throw new Refusal(limit);
    /** @type {Move | undefined} */
    let first;
    for (let list = source.variations; list.length; ) {
      const [m, ...alternatives] = list;
      if (++count > maxMoves) throw new Refusal(limit);
      const before = parent.children.length;
      const n = addMove(parent, m.move);
      if (parent.children.length === before) throw new Refusal("duplicate-variation");
      first ??= n;
      n.comment = m.comment || "";
      n.marks = (m.suffix || []).join("") + (m.nag || []).map((id) => ` $${id}`).join("");
      for (const alt of alternatives) {
        if (!alt.variations.length) throw Error("Invalid move");
        const side = readLine(parent, alt, depth + 1);
        if (side) side.before = alt.comment;
      }
      list = m.variations;
      parent = n;
    }
    return first;
  }
  return gamesOf(text).map((raw) => {
    if (bytes(raw) > maxChapter) throw new Refusal(limit);
    let parsed;
    try {
      // The bundled parser does not unescape quoted tag values. Mask only
      // escaped headers for parsing and put their decoded values back.
      const escaped = new Map();
      const body = raw
        .trim()
        .replace(/^\[(\w+)\s+"((?:[^"\\\r\n]|\\.)*)"\]\s*$/gm, (tag, key, value) => {
          if (!value.includes("\\")) return tag;
          escaped.set(key, value.replace(/\\(["\\])/g, "$1"));
          return tag.replace(value, "?");
        });
      parsed = parsePgn(parserText(body));
      for (const [key, value] of escaped) parsed.headers[key] = value;
    } catch (e) {
      if (e instanceof RangeError) throw new Refusal(limit);
      throw e;
    }
    const { headers, root, result } = parsed;
    if (
      (headers.FEN && position(headers.FEN) !== position(start)) ||
      (headers.Variant && !/^(standard|chess|from position)$/i.test(headers.Variant))
    )
      throw new Refusal("unsupported-start");
    const entry = chapter("");
    entry.headers = headers;
    entry.root.comment = root.comment || "";
    entry.result = result || headers.Result || "*";
    readLine(entry.root, root, 0);
    if (!entry.root.children.length) throw Error("Invalid move");
    return entry;
  });
}

/** @param {string} text */
function comment(text) {
  if (!text) return "";
  if (text.includes("}")) throw new Refusal("invalid-comment");
  if ([...text].length > 240) throw new Refusal(limit);
  return ` {${text}}`;
}

/**
 * @param {Chapter[]} chapters
 * @param {Side} side
 */
export function writeStudy(chapters, side) {
  let count = 0;
  /**
   * @param {Move} from
   * @param {number} depth
   */
  function line(from, depth) {
    if (depth >= 64) throw new Refusal(limit);
    let out = "";
    /** @type {Move | undefined} */
    let n = from;
    while (n) {
      if (++count > maxMoves) throw new Refusal(limit);
      /** @type {Line} */
      const { fen, children } = n.parent;
      const [, turn, , , , number] = fen.split(" ");
      if (out) out += " ";
      // A variation can have a leading comment. After promotion it is
      // part of the main sequence and its note belongs to the move.
      const before = n.before ?? "";
      const leading = before && n !== children[0];
      if (leading) out += `${comment(before).trimStart()} `;
      out +=
        number +
        (turn === "w" ? ". " : "... ") +
        n.san +
        n.marks +
        comment(before && !leading ? [before, n.comment].filter(Boolean).join(" ") : n.comment);
      if (n === children[0]) {
        for (const other of children.slice(1)) out += ` (${line(other, depth + 1)})`;
      }
      n = n.children[0];
    }
    return out;
  }
  const pgn = chapters
    .map(({ headers, result, root }) => {
      if (!root.children.length) throw new Refusal("play-a-move-first");
      const tags = { ...headers, Orientation: side, Result: result };
      const head = Object.entries(tags)
        .map(([name, value]) => {
          const tag = `[${name} "${value.replace(/["\\]/g, "\\$&").replace(/[\r\n]/g, " ")}"]`;
          if (bytes(tag) > 1024) throw new Refusal(limit);
          return tag;
        })
        .join("\n");
      const body = `${comment(root.comment)} ${line(root.children[0], 0)}`.trim();
      const text = `${head}\n\n${body} ${result}\n`;
      if (bytes(text) + 1 > maxChapter) throw new Refusal(limit);
      return text;
    })
    .join("\n");
  if (bytes(pgn) >= maxStudy) throw new Refusal(limit);
  return pgn;
}

// A reply present after a transposition or in another chapter also covers
// this position. Terminal positions need no reply.
/**
 * @param {Chapter[]} chapters
 * @param {Side} side
 * @returns {{ moves: number, gaps: Gap[], ready: boolean }}
 */
export function coverage(chapters, side) {
  /** @type {Set<string>} */
  const covered = new Set();
  /** @type {Map<string, Gap>} */
  const ends = new Map();
  let moves = 0;
  for (const [index, { root }] of chapters.entries()) {
    /** @type {Line[]} */
    const pending = [root];
    for (let at = pending.pop(); at; at = pending.pop()) {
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
    if (!covered.has(key) && new Chess(gap.at.fen).moves().length) gaps.push(gap);
  return { moves, gaps, ready: covered.size > 0 };
}
