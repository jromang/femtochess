import { Denied, Refusal } from "./errors.js";
import { store } from "./store.js";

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

export const request = (path, body, extra = {}, signal) =>
  ask("/api/v1/" + path, {
    method: body === undefined ? "GET" : "POST",
    headers: { Authorization: "Bearer " + store.token, ...extra },
    signal,
    body,
  });

/** The chips of every ROM that FemtoChess knows. */
export const knownRoms = async (signal) =>
  (await (await ask("/roms.json", { signal })).json()).roms;

export async function api(path, body, extra) {
  const response = await request(path, body, extra);
  return path === "file" ? response.text() : response.json();
}

export const act = (op, value, more = {}) =>
  api(
    "action",
    JSON.stringify({
      op,
      value,
      id: store.state.id,
      ply: store.state.ply,
      position: store.state.fen,
      ...more,
    }),
  );

export async function listFiles(folder, current, limit = Infinity) {
  const names = [];
  while (current() && names.length < limit) {
    const batch = await api(folder, undefined, {
      "X-Offset": String(names.length),
    });
    names.push(...batch);
    if (batch.length < 64) break;
  }
  return names.sort().reverse();
}

export async function catalogue() {
  if (!store.collection) {
    const programs = [];
    for (let i = 0; ; i += 32) {
      const batch = await act("vintage", i);
      programs.push(...batch);
      if (batch.length < 32) break;
    }
    store.collection = programs;
  }
  return store.collection;
}
