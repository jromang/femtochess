import { Chess } from "./chess.js";
import { Refusal } from "./errors.js";

/** @import { MessageId } from "./locale.js" */
/** @typedef {Record<string, string | undefined>} Headers */
/** @typedef {{ raw: string, edits: Record<string, string>, unknown?: boolean }} Text A game as saved, and what this browser changes in it. */
/** @typedef {{ name: string, url: string }} Source */
/**
 * A chapter to import. `problem` keeps it out, `custom` keeps it out of the repertoires.
 * @typedef {{
 *   raw: string,
 *   title: string,
 *   moves: string,
 *   problem: MessageId | null,
 *   custom: boolean,
 *   checked: boolean,
 * }} Chapter
 */

// Lichess can put a separate { [%cal ...] } or { [%clk ...] } comment after prose.
// chess.js accepts just one. Keep the original text for export and SD storage.
/** @param {string} raw */
export function parserText(raw) {
  return raw.replace(/^\[[^\r\n]*\]|;[^\r\n]*|}\s*{/gm, (token) =>
    token[0] === "}" ? " " : token,
  );
}

/**
 * The games of a file: a blank line, then a header, starts the next.
 * @param {string} text
 * @param {number} [limit]
 */
export const gamesOf = (text, limit) => text.trim().split(/\r?\n\s*\r?\n(?=\[|\uFEFF\[)/, limit);

/** The largest file of games that the board gives, in bytes. */
export const maxFile = 16 * 1024 * 1024;

/**
 * What the notes and corrected headers of a game are kept under.
 * @param {string} folder
 * @param {string} name
 * @param {number | ""} part The game's place in its file.
 */
export const noteId = (folder, name, part) =>
  `${(folder === "games" ? "" : "repertoires/") + name}-${part}`;

// The headers that this browser may correct, and what the player reads.
/** @type {Record<string, MessageId>} */
export const tagTexts = {
  White: "white",
  Black: "black",
  Event: "event",
  Date: "date",
  Site: "place",
  Round: "round",
  Opening: "opening",
};
export const tags = Object.keys(tagTexts);

// Keep original PGN (including variations, NAGs and comments) until a plain
// main line is explicitly requested. Local header edits never replace the SD file.
/**
 * @param {Text} item
 */
export function gameText(item, plain = false) {
  let raw = item.raw;
  for (const [key, value] of Object.entries(item.edits)) {
    if (!tags.includes(key)) continue;
    const tag = `[${key} "${value.replace(/["\\\r\n]/g, " ")}"]`;
    const match = new RegExp(`^\\[${key}\\s+.*\\]`, "m");
    raw = match.test(raw) ? raw.replace(match, () => tag) : `${tag}\n${raw}`;
  }
  if (!plain || item.unknown) return raw;
  const game = new Chess();
  game.loadPgn(parserText(raw));
  game.removeComments();
  return game.pgn();
}

const invalid = "lichess-link-invalid";
const unavailable = "lichess-private";
const limit = "lichess-too-long";
const maxBytes = 2 * 1024 * 1024;

// Never forward a share link's query, fragment or private player suffix.
/**
 * @param {string} link
 * @returns {Source}
 */
export function lichessSource(link) {
  const match = /^(?:https:\/\/)?lichess\.org\/([^?#\s]+?)(?:\/)?(?:[?#].*)?$/i.exec(link.trim());
  if (!match) throw new Refusal(invalid);
  const study = /^(?:api\/)?study\/([A-Za-z0-9]{8})(?:\/([A-Za-z0-9]{8}))?(?:\.pgn)?$/.exec(
    match[1],
  );
  if (study) {
    const [, id, chapter] = study;
    const path = chapter ? `${id}/${chapter}` : id;
    return {
      name: `lichess-${path.replace("/", "-")}`,
      url: `https://lichess.org/api/study/${path}.pgn?orientation=true`,
    };
  }
  const game =
    /^(?:game\/(?:export\/)?)?([A-Za-z0-9]{8})(?:[A-Za-z0-9]{4})?(?:\/(?:white|black))?$/.exec(
      match[1],
    );
  if (!game) throw new Refusal(invalid);
  return {
    name: `lichess-${game[1]}`,
    url: `https://lichess.org/game/export/${game[1]}?opening=true`,
  };
}

/**
 * @param {string} raw
 * @returns {Chapter}
 */
export function previewChapter(raw) {
  /** @type {Chapter} */
  const entry = { raw, title: "", moves: "", problem: null, custom: false, checked: false };
  if (new TextEncoder().encode(raw).length + 2 > 256 * 1024) return { ...entry, problem: limit };
  try {
    const game = new Chess();
    game.loadPgn(parserText(raw));
    const h = game.getHeaders();
    entry.title =
      h.ChapterName ||
      (h.White && h.Black && h.White !== "?" && h.Black !== "?"
        ? `${h.White} – ${h.Black}`
        : h.Event === "?"
          ? ""
          : h.Event);
    const moves = game.history();
    entry.moves = moves.slice(0, 8).join(" ") + (moves.length > 8 ? " …" : "");
    if (h.Variant && !/^(standard|chess|from position)$/i.test(h.Variant))
      entry.problem = "unsupported-start";
    else if (!moves.length) entry.problem = "no-moves";
    entry.custom =
      !!h.FEN &&
      h.FEN.split(" ").slice(0, 4).join(" ") !== new Chess().fen().split(" ").slice(0, 4).join(" ");
  } catch {
    entry.problem = "invalid-request";
  }
  return entry;
}

let retryAt = 0;
const rateLimit = "lichess-busy";
/**
 * @param {Source} source
 * @param {AbortSignal} signal
 */
export async function fetchLichess(source, signal) {
  signal.throwIfAborted();
  if (Date.now() < retryAt) throw new Refusal(rateLimit);
  const response = await fetch(source.url, {
    headers: { Accept: "application/x-chess-pgn" },
    credentials: "omit",
    redirect: "error",
    referrerPolicy: "no-referrer",
    signal,
  });
  /** @param {MessageId} id */
  const refusal = (id) => {
    // Its answer is already of no use.
    response.body?.cancel().catch(() => {});
    return new Refusal(id);
  };
  if (response.status === 429) {
    const delay = response.headers.get("Retry-After");
    const until = Number.isFinite(Number(delay))
      ? Date.now() + Number(delay) * 1000
      : Date.parse(delay ?? "");
    retryAt = Math.max(Date.now() + 60000, until || 0);
    throw refusal(rateLimit);
  }
  if (
    !response.ok ||
    !response.body ||
    !/^application\/x-chess-pgn(?:;|$)/i.test(response.headers.get("Content-Type") || "")
  )
    throw refusal(unavailable);
  if (Number(response.headers.get("Content-Length")) > maxBytes) throw refusal(limit);
  const reader = response.body.getReader();
  const decoder = new TextDecoder("utf-8", { fatal: true });
  let text = "",
    size = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      size += value.byteLength;
      if (size > maxBytes) throw new Refusal(limit);
      text += decoder.decode(value, { stream: true });
    }
    text = (text + decoder.decode()).trim();
  } finally {
    reader.cancel().catch(() => {});
  }
  if (!text.startsWith("[")) throw new Refusal(unavailable);
  const chapters = gamesOf(text, 129);
  if (chapters.length > 128) throw new Refusal(limit);
  const items = [];
  for (const raw of chapters) {
    signal.throwIfAborted();
    items.push(previewChapter(raw));
    if (chapters.length > 1) await new Promise((resolve) => setTimeout(resolve, 0));
  }
  signal.throwIfAborted();
  return items;
}
