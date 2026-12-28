// The same generated declarations check the example and the paired browser.
/** @import {Access, State, Page, Read, ErrorBody} from "../../crates/web/assets/api-types.d.ts" */

/** @param {string} address @param {string} key */
export function reader(address, key) {
  const board = new URL(address);
  if (
    board.protocol !== "http:" ||
    board.username ||
    board.password ||
    board.pathname !== "/" ||
    board.search ||
    board.hash ||
    !/^[0-9a-f]{32}$/.test(key)
  )
    throw new Error("invalidAddressOrKey");

  /** @param {string} name @param {Read | Page} [args] */
  async function get(name, args) {
    const url = new URL(`/api/v1/${name}`, board);
    if (args)
      url.search = new URLSearchParams(
        Object.entries(args).map(([k, v]) => [k, String(v)]),
      ).toString();
    const response = await fetch(url, {
      headers: { Authorization: `Bearer ${key}` },
      redirect: "error",
      signal: AbortSignal.timeout(30000),
    });
    if (!response.ok) {
      /** @type {ErrorBody} */
      const error = await response.json();
      throw new Error(error.code);
    }
    return response;
  }

  return {
    /** @returns {Promise<Access>} */
    async access() {
      const info = await (await get("access")).json();
      if (info.version !== 1) throw new Error("unknownVersion");
      return info;
    },
    /** @returns {Promise<State>} */
    async state() {
      return (await get("state")).json();
    },
    /** @param {number} offset @returns {Promise<string[]>} */
    async games(offset) {
      return (await get("games", { offset })).json();
    },
    /** @param {string} name */
    async pgn(name) {
      const response = await get("file", { folder: "games", name });
      const size = Number(response.headers.get("content-length"));
      if (
        !Number.isSafeInteger(size) ||
        size <= 0 ||
        size > 16 * 1024 * 1024 ||
        response.headers.get("content-type") !== "application/x-chess-pgn"
      )
        throw new Error("invalidFile");
      const bytes = new Uint8Array(await response.arrayBuffer());
      if (bytes.length !== size) throw new Error("incompleteFile");
      return bytes;
    },
  };
}
