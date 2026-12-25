import { Chess } from "./chess.js";

// Lichess can put a separate { [%cal ...] } or { [%clk ...] } comment after prose.
// chess.js accepts just one. Keep the original text for export and SD storage.
export function parserText(raw) {
  return raw.replace(/^\[[^\r\n]*\]|;[^\r\n]*|}\s*{/gm, (token) =>
    token[0] === "}" ? " " : token,
  );
}

// The headers that this browser may correct.
export const tags = ["White", "Black", "Event", "Date", "Site", "Round", "Opening"];

// Keep original PGN (including variations, NAGs and comments) until a plain
// main line is explicitly requested. Local header edits never replace the SD file.
export function gameText(item, plain = false) {
  let raw = item.raw;
  for (const [key, value] of Object.entries(item.edits)) {
    if (!tags.includes(key)) continue;
    const tag = "[" + key + ' "' + value.replace(/["\\\r\n]/g, " ") + '"]';
    const match = new RegExp("^\\[" + key + "\\s+.*\\]", "m");
    raw = match.test(raw) ? raw.replace(match, () => tag) : tag + "\n" + raw;
  }
  if (!plain || item.unknown) return raw;
  const game = new Chess();
  game.loadPgn(parserText(raw));
  game.removeComments();
  return game.pgn();
}

const invalid = "Invalid Lichess link";
const unavailable = "Private or unavailable on Lichess";
const limit = "Lichess import limit exceeded";
const maxBytes = 2 * 1024 * 1024;

// Never forward a share link's query, fragment or private player suffix.
export function lichessSource(link) {
  const match = /^(?:https:\/\/)?lichess\.org\/([^?#\s]+?)(?:\/)?(?:[?#].*)?$/i.exec(link.trim());
  if (!match) throw Error(invalid);
  const study = /^(?:api\/)?study\/([A-Za-z0-9]{8})(?:\/([A-Za-z0-9]{8}))?(?:\.pgn)?$/.exec(
    match[1],
  );
  if (study) {
    const [, id, chapter] = study;
    const path = chapter ? id + "/" + chapter : id;
    return {
      name: "lichess-" + path.replace("/", "-"),
      url: "https://lichess.org/api/study/" + path + ".pgn?orientation=true",
    };
  }
  const game =
    /^(?:game\/(?:export\/)?)?([A-Za-z0-9]{8})(?:[A-Za-z0-9]{4})?(?:\/(?:white|black))?$/.exec(
      match[1],
    );
  if (!game) throw Error(invalid);
  return {
    name: "lichess-" + game[1],
    url: "https://lichess.org/game/export/" + game[1] + "?opening=true",
  };
}

export function previewChapter(raw) {
  const entry = { raw, title: "", moves: "", problem: "" };
  if (new TextEncoder().encode(raw).length + 2 > 256 * 1024) return { ...entry, problem: limit };
  try {
    const game = new Chess();
    game.loadPgn(parserText(raw));
    const h = game.getHeaders();
    entry.title =
      h.ChapterName ||
      (h.White && h.Black && h.White !== "?" && h.Black !== "?"
        ? h.White + " – " + h.Black
        : h.Event === "?"
          ? ""
          : h.Event);
    const moves = game.history();
    entry.moves = moves.slice(0, 8).join(" ") + (moves.length > 8 ? " …" : "");
    if (h.Variant && !/^(standard|chess|from position)$/i.test(h.Variant))
      entry.problem = "Unsupported starting position";
    else if (!moves.length) entry.problem = "No moves";
    entry.custom =
      !!h.FEN &&
      h.FEN.split(" ").slice(0, 4).join(" ") !== new Chess().fen().split(" ").slice(0, 4).join(" ");
  } catch {
    entry.problem = "Invalid file or request";
  }
  return entry;
}

let retryAt = 0;
const rateLimit = "Lichess is busy. Wait before trying again.";
export async function fetchLichess(source, signal) {
  signal.throwIfAborted();
  if (Date.now() < retryAt) throw Error(rateLimit);
  const response = await fetch(source.url, {
    headers: { Accept: "application/x-chess-pgn" },
    credentials: "omit",
    redirect: "error",
    referrerPolicy: "no-referrer",
    signal,
  });
  const reject = (message) => {
    response.body?.cancel().catch(() => {});
    throw Error(message);
  };
  if (response.status === 429) {
    const delay = response.headers.get("Retry-After");
    const until = Number.isFinite(Number(delay))
      ? Date.now() + Number(delay) * 1000
      : Date.parse(delay);
    retryAt = Math.max(Date.now() + 60000, until || 0);
    reject(rateLimit);
  }
  if (
    !response.ok ||
    !response.body ||
    !/^application\/x-chess-pgn(?:;|$)/i.test(response.headers.get("Content-Type") || "")
  )
    reject(unavailable);
  if (Number(response.headers.get("Content-Length")) > maxBytes) reject(limit);
  const reader = response.body.getReader();
  const decoder = new TextDecoder("utf-8", { fatal: true });
  let text = "",
    size = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      size += value.byteLength;
      if (size > maxBytes) throw Error(limit);
      text += decoder.decode(value, { stream: true });
    }
    text = (text + decoder.decode()).trim();
  } finally {
    reader.cancel().catch(() => {});
  }
  if (!text.startsWith("[")) throw Error(unavailable);
  const chapters = text.split(/\r?\n\s*\r?\n(?=\[|\uFEFF\[)/, 129);
  if (chapters.length > 128) throw Error(limit);
  const items = [];
  for (const raw of chapters) {
    signal.throwIfAborted();
    items.push(previewChapter(raw));
    if (chapters.length > 1) await new Promise((resolve) => setTimeout(resolve, 0));
  }
  signal.throwIfAborted();
  return items;
}
