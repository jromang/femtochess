import { Denied, Refusal } from "./errors.js";
import { game, store } from "./store.js";

/** @import * as Api from "./api-types.d.ts" */
/** @import { Rom } from "./roms.js" */

/**
 * The name of a question or a command: the whole of it, or that of what it holds.
 * @template Said
 * @typedef {Said extends string ? Said : keyof Said} NameOf
 */
/**
 * What the board answers to a question or a command: nothing, unless `Answer` has its name.
 * @template {PropertyKey} Name
 * @typedef {[Extract<Api.Answer, Record<Name, unknown>>] extends [never]
 *   ? undefined
 *   : Extract<Api.Answer, Record<Name, unknown>>[Name]} Answered
 */

/** How many programs an answer holds, unless they are the last. */
const PROGRAMS = 32;
/** And how many files. */
const FILES = 64;

/** The session key that accompanies each request. */
let token = sessionStorage.getItem("access");

/** @param {string | null} key */
export function setToken(key, remember = true) {
  token = key;
  if (key && remember) sessionStorage.setItem("access", key);
  else sessionStorage.removeItem("access");
}
export const hasToken = () => token;

/** Why the board refuses. @param {Response} response */
async function refusal(response) {
  const { code } = await response.json().catch(() => ({ code: "notUnderstood" }));
  return new Denied(code);
}

/**
 * @param {string} url
 * @param {RequestInit} options
 */
async function send(url, options) {
  if (store.library && options.headers && "Authorization" in options.headers) {
    options.headers = { ...options.headers, "X-Femto-Player": store.library };
  }
  let response;
  try {
    response = await fetch(url, options);
  } catch (cause) {
    if (options.signal?.aborted) throw cause;
    throw new Refusal("board-unreachable", { cause });
  }
  if (!response.ok) throw await refusal(response);
  return response;
}

/**
 * @param {string} name
 * @param {object} query
 */
function address(name, query) {
  const said = Object.entries(query).map(([key, value]) => [key, String(value)]);
  return `/api/v1/${name}${said.length ? `?${new URLSearchParams(said)}` : ""}`;
}

/**
 * @param {Api.Readable} name
 * @param {object} [query]
 * @param {AbortSignal} [signal]
 */
const read = (name, query = {}, signal) =>
  send(address(name, query), { headers: { Authorization: `Bearer ${token}` }, signal });

/**
 * @param {Api.Writable} name
 * @param {BodyInit} body
 * @param {object} [query]
 * @param {AbortSignal} [signal]
 * @returns {Promise<any>} What the board answers: nothing is `null`.
 */
const write = async (name, body, query = {}, signal) => {
  const headers = { Authorization: `Bearer ${token}` };
  return (await send(address(name, query), { method: "POST", headers, body, signal })).json();
};

/** @param {Api.Question | Api.Command} said */
const nameOf = (said) => (typeof said === "string" ? said : Object.keys(said)[0]);

// ---- The game and the device ----

/**
 * What needs no game and changes nothing.
 * @template {Api.Question} Said
 * @param {Said} question
 * @returns {Promise<Answered<NameOf<Said>>>}
 */
export const ask = async (question) =>
  (await write("ask", JSON.stringify(question)))?.[nameOf(question)];

/** The game that the player sees. @returns {Api.Anchor} */
export function seen() {
  const { id, ply, fen } = game();
  return { id, ply, fen };
}

/**
 * What the player does, for the game that they see: the board refuses it once the game has gone
 * on.
 * @template {Api.Command} Said
 * @param {Said} command
 * @param {Api.Anchor} [anchor]
 * @returns {Promise<Answered<NameOf<Said>>>}
 */
export const command = async (command, anchor = seen()) =>
  (await write("command", JSON.stringify({ game: anchor, command })))?.[nameOf(command)];

/** @param {boolean} white @param {Api.Anchor} game @returns {Promise<Api.Key>} */
export const invite = (white, game) =>
  write("command", JSON.stringify({ game, command: { invite: { white } } }));

/** @returns {Promise<Api.Key>} */
export const invitation = async () => (await read("invitation")).json();

/**
 * @param {string} key
 * @param {{game: Api.Anchor, notation: string}} [move]
 * @returns {Promise<Api.State>}
 */
export async function opponent(key, move) {
  const headers = { Authorization: `Bearer ${key}` };
  const method = move ? "POST" : "GET";
  const response = await send(address("opponent", {}), {
    method,
    headers,
    body: JSON.stringify(move),
  });
  return response.json();
}

/** Trains a repertoire on the board. @param {Omit<Api.Training, "game">} training */
export const train = (training) => write("train", JSON.stringify({ game: seen(), ...training }));

/** @returns {Promise<Api.Settings>} */
export const settings = async () => (await read("settings")).json();

/** @param {string} pack @param {"index" | "sound"} part @param {AbortSignal} signal */
export const openVoice = (pack, part, signal) => read("voice", { pack, part }, signal);

/** @returns {Promise<string>} */
export const pgn = async () => (await read("pgn")).json();

/** @returns {Promise<Api.Key|null>} A protected server asks for a PIN instead. */
export async function directAccess() {
  const headers = { "X-Femto": "direct" };
  const response = await send(address("pair", {}), { method: "POST", headers });
  return response.json();
}

/**
 * The key that a PIN gives.
 * @param {string} pin
 * @returns {Promise<string>}
 */
export async function pairWith(pin) {
  // The board hears no page of another site: that one cannot send this header.
  const headers = { "X-Femto": "pair" };
  const body = pin.toLowerCase();
  const response = await send(address("pair", {}), { method: "POST", headers, body });
  /** @type {Api.Key} */
  const key = await response.json();
  return key.token;
}

/** @returns {Promise<Api.Permission[]>} */
export async function readers() {
  return (await read("readers")).json();
}

/**
 * @param {Api.ReaderChange} change
 * @returns {Promise<Api.Key|null>}
 */
export const changeReader = (change) => write("readers", JSON.stringify(change));

/** A key that only lets one watch. */
export async function spectatorToken() {
  /** @type {Api.Key} */
  const key = await (await read("guest")).json();
  return key.token;
}

/** @param {string} key */
export const liveSocket = (key) => new WebSocket(`ws://${location.host}/api/v1/live`, key);

/** @returns {Promise<boolean[][]>} */
export async function spectatorQr() {
  return (await read("guest-qr")).json();
}

/** @param {string} host @param {string} key */
export const clubSocket = (host, key) => new WebSocket(`ws://${host}/api/v1/club`, key);

/** Each view can stop at the current page. Two views share any read already in flight.
 * @type {Map<number,Promise<Api.Program[]>>} */
let programs = new Map();

export async function* cataloguePages() {
  const pages = programs;
  for (let offset = 0; ; offset += PROGRAMS) {
    let request = pages.get(offset);
    if (!request) {
      request = ask({ programs: { offset } }).catch((error) => {
        pages.delete(offset);
        throw error;
      });
      pages.set(offset, request);
    }
    const batch = await request;
    yield batch;
    if (batch.length < PROGRAMS) return;
  }
}

export async function catalogue() {
  const all = [];
  for await (const batch of cataloguePages()) all.push(...batch);
  return all;
}
export function forgetPrograms() {
  programs = new Map();
}
export const hasPrograms = () => programs.size > 0;

/** @param {Api.Program} program */
export const playable = ({ availability }) =>
  availability === "builtIn" || availability === "complete";

/**
 * The chips of every ROM that FemtoChess knows.
 * @param {AbortSignal} signal
 * @returns {Promise<Rom[]>}
 */
export const knownRoms = async (signal) =>
  (await (await send("/roms.json", { signal })).json()).roms;

// ---- The card ----

/**
 * The files of a collection, the latest first.
 * @param {Api.Folder} folder
 * @param {() => boolean} wanted Whether to go on.
 * @param {number} [limit]
 */
export async function listFiles(folder, wanted, limit = Infinity) {
  /** @type {string[]} */
  const names = [];
  while (wanted() && names.length < limit) {
    /** @type {Api.Page} */
    const page = { offset: names.length };
    /** @type {string[]} */
    const batch = await (await read(folder, page)).json();
    names.push(...batch);
    if (batch.length < FILES) break;
  }
  return names.sort().reverse();
}

/**
 * @param {Api.Folder} folder
 * @param {string} name
 * @param {AbortSignal} [signal]
 */
export function openFile(folder, name, signal) {
  /** @type {Api.Read} */
  const file = { folder, name };
  return read("file", file, signal);
}

/** The size that an answer announces. @param {Response} response */
export const sizeOf = (response) => Number(response.headers.get("content-length"));

/**
 * Sends a file, new or in place of another: `upload` says which, and under what name.
 * @param {Api.Folder} folder
 * @param {Api.Upload} upload
 * @param {BodyInit} data
 * @param {AbortSignal} [signal]
 * @returns {Promise<Api.Uploaded>}
 */
export const sendFile = (folder, upload, data, signal) => write(folder, data, upload, signal);

/**
 * The names of the player's records, or of their ROMs.
 * @param {Api.PersonalKind} kind
 * @returns {Promise<string[]>}
 */
export async function listPersonal(kind) {
  /** @type {Api.Personal} */
  const query = { kind };
  return (await read("personal", query)).json();
}

/** A record's address. @param {string} name @returns {Api.Record} */
const record = (name) => ({ name });

/** A ROM's. @param {string} set @returns {Api.Rom} */
const rom = (set) => ({ set });

/**
 * @param {string} name
 * @param {AbortSignal} signal
 */
export const openRecord = (name, signal) => read("record", record(name), signal);

/**
 * @param {string} name
 * @param {BodyInit} data
 * @param {AbortSignal} signal
 */
export const writeRecord = (name, data, signal) => write("record", data, record(name), signal);

/**
 * @param {string} set
 * @param {AbortSignal} signal
 */
export const openRom = (set, signal) => read("rom", rom(set), signal);

/**
 * @param {string} set
 * @param {BodyInit} data Its chips, in the catalogue's order.
 * @param {AbortSignal} [signal]
 */
export const installRom = (set, data, signal) => write("rom", data, rom(set), signal);
