import { Denied, Refusal } from "./errors.js";
import { game } from "./store.js";

/** @import { Actions, Folder, Program, Settings } from "./api-types.d.ts" */
/** @import { Rom } from "./roms.js" */

/** What the board asks of this browser with each request: given once, against the PIN. */
let token = sessionStorage.getItem("access");

/** @param {string | null} key */
export function setToken(key) {
  token = key;
  if (key) sessionStorage.setItem("access", key);
  else sessionStorage.removeItem("access");
}
export const hasToken = () => token;

/**
 * @param {string} url
 * @param {RequestInit} options
 */
async function ask(url, options) {
  let response;
  try {
    response = await fetch(url, options);
  } catch (cause) {
    if (options.signal?.aborted) throw cause;
    throw new Refusal("board-unreachable", { cause });
  }
  if (!response.ok) throw new Denied(response.status);
  return response;
}

/**
 * @param {string} path
 * @param {BodyInit} [body] Sent with a POST.
 * @param {Record<string, string>} [headers]
 * @param {AbortSignal} [signal]
 */
const request = (path, body, headers, signal) =>
  ask(`/api/v1/${path}`, {
    method: body === undefined ? "GET" : "POST",
    headers: { Authorization: `Bearer ${token}`, ...headers },
    signal,
    body,
  });

/**
 * @param {Parameters<typeof request>} args
 * @returns {Promise<any>}
 */
const answer = async (...args) => (await request(...args)).json();

// ---- The game and the device ----

/**
 * One command, for the position that the player sees: the board refuses it once the game has gone
 * on.
 * @template {keyof Actions} K
 * @param {K} op
 * @param {string | number | null} [value]
 * @param {Record<string, unknown>} [more]
 * @returns {Promise<Actions[K]>}
 */
export function act(op, value, more = {}) {
  const { id, ply, fen } = game();
  return answer("action", JSON.stringify({ op, value, id, ply, position: fen, ...more }));
}

/** @returns {Promise<Settings>} */
export const settings = () => answer("settings");

/** @returns {Promise<string>} */
export const pgn = () => answer("pgn");

/**
 * The key that a PIN gives.
 * @param {string} pin
 * @returns {Promise<string>}
 */
export const pairWith = async (pin) =>
  (await answer("pair", pin.toLowerCase(), { "X-Femto": "pair" })).token;

/** A key that only lets one watch. @returns {Promise<string>} */
export const spectatorToken = async () => (await answer("guest")).token;

/** @param {string} key */
export const liveSocket = (key) => new WebSocket(`ws://${location.host}/api/v1/live`, key);

/** @type {Promise<Program[]> | null} */
let programs = null;

async function readPrograms() {
  const all = [];
  for (let i = 0; ; i += 32) {
    const batch = await act("vintage", i);
    all.push(...batch);
    if (batch.length < 32) return all;
  }
}

/** The vintage programs, asked for once: until `forgetPrograms`, after a ROM is installed. */
export function catalogue() {
  programs ??= readPrograms().catch((error) => {
    programs = null;
    throw error;
  });
  return programs;
}
export function forgetPrograms() {
  programs = null;
}
export const hasPrograms = () => programs !== null;

/**
 * The chips of every ROM that FemtoChess knows.
 * @param {AbortSignal} signal
 * @returns {Promise<Rom[]>}
 */
export const knownRoms = async (signal) =>
  (await (await ask("/roms.json", { signal })).json()).roms;

// ---- The card ----

/**
 * The files of a collection, the latest first.
 * @param {Folder} folder
 * @param {() => boolean} wanted Whether to go on.
 * @param {number} [limit]
 */
export async function listFiles(folder, wanted, limit = Infinity) {
  /** @type {string[]} */
  const names = [];
  while (wanted() && names.length < limit) {
    /** @type {string[]} */
    const batch = await answer(folder, undefined, { "X-Offset": String(names.length) });
    names.push(...batch);
    if (batch.length < 64) break;
  }
  return names.sort().reverse();
}

/**
 * @param {Folder} folder
 * @param {string} name
 * @param {AbortSignal} [signal]
 */
export const openFile = (folder, name, signal) =>
  request("file", name, { "X-Collection": folder }, signal);

/** The size that an answer announces. @param {Response} response */
export const sizeOf = (response) => Number(response.headers.get("content-length"));

/**
 * Adds a file, under a name that the board completes.
 * @param {Folder} folder
 * @param {string} name
 * @param {BodyInit} data
 * @param {AbortSignal} [signal]
 * @returns {Promise<{ name: string }>}
 */
export const addFile = (folder, name, data, signal) =>
  answer(folder, data, { "X-Name": name }, signal);

/** @param {string} text */
const hexText = (text) =>
  Array.from(new TextEncoder().encode(text), (b) => b.toString(16).padStart(2, "0")).join("");

/**
 * Writes a file under this very name: a new one, or in place of the one with this SHA-256.
 * @param {Folder} folder
 * @param {string} name
 * @param {BodyInit} data
 * @param {{ original?: string, signal?: AbortSignal }} [options]
 * @returns {Promise<{ name: string }>}
 */
export const writeFile = (folder, name, data, { original, signal } = {}) =>
  answer(
    folder,
    data,
    { "X-Restore-Name": hexText(name), ...(original ? { "X-Original": original } : {}) },
    signal,
  );

/**
 * The names of the player's records, or of their ROMs.
 * @param {"config" | "roms"} kind
 * @returns {Promise<string[]>}
 */
export const listPersonal = (kind) => answer("personal", undefined, { "X-Collection": kind });

/**
 * @param {"config" | "roms"} kind
 * @param {string} name
 * @param {AbortSignal} signal
 */
export const openPersonal = (kind, name, signal) =>
  request("record", undefined, { "X-Collection": kind, "X-Name": name }, signal);

/**
 * @param {string} name
 * @param {BodyInit} data
 * @param {AbortSignal} signal
 * @returns {Promise<true>}
 */
export const writeRecord = (name, data, signal) =>
  answer("record", data, { "X-Name": name }, signal);

/**
 * @param {string} name The set's.
 * @param {BodyInit} data Its chips, in the catalogue's order.
 * @param {AbortSignal} [signal]
 * @returns {Promise<true>}
 */
export const installRom = (name, data, signal) => answer("rom", data, { "X-Name": name }, signal);
