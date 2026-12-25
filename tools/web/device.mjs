// The board's Web service as the page sees it: the paths, headers and answers of crates/web and of
// crates/app/src/web.rs, over a card, a game and preferences kept in memory. Nothing listens on the
// network and no time passes by itself.
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";

export const START = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const PIN = "0123456789";
const OWNER = "a".repeat(32);
const GUEST = "b".repeat(32);

const sha256 = (data) => createHash("sha256").update(data).digest("hex");
const hexText = (hex) => Buffer.from(hex, "hex").toString("utf8");

const PROGRAMS = [
  {
    id: "microchess",
    name: "MicroChess",
    maker: "MOS",
    year: 1976,
    elo: 900,
    author: "Peter Jennings",
    installed: true,
    levels: [],
    modules: [],
  },
  {
    id: "mm4",
    name: "Mephisto MM IV",
    maker: "Hegener + Glaser",
    year: 1987,
    elo: 1900,
    author: "Ed Schröder",
    installed: true,
    levels: ["1 · 5 s", "2 · 15 s", "3 · 30 s"],
    modules: ["hg440"],
  },
  {
    id: "mk5",
    name: "Mark V",
    maker: "SciSys",
    year: 1981,
    elo: null,
    author: "David Levy",
    installed: false,
    levels: ["1", "2"],
    modules: [],
  },
];

export class Device {
  /** Every request in order, as `POST games`, and each action as its `op`. */
  log = [];
  /** Every action's whole body. */
  actions = [];
  /** Answers that replace the service's: a function of the action, by `op`. */
  overrides = {};
  /** Requests answered by a refusal, whatever they ask: by `op` or by path. */
  refused = new Set();
  offline = false;
  games = new Map();
  repertoires = new Map();
  config = new Map([["rating.toml", "games = 3\n"]]);
  roms = new Map();
  /** Chips known in place of those of roms.json. */
  known = null;
  sockets = [];
  revision = 1;
  pending = 0;
  pgn = '[White "Player"]\n[Black "Maia"]\n[Result "*"]\n\n*';
  /** What the opening tree and the engines say of a position. */
  explored = () => ({ lines: [], moves: [] });
  /** What the analyst says of a replayed game's position. */
  reviewed = () => ({ score: "0.0", share: 0.5 });
  state = {
    id: 7,
    ply: 0,
    fen: START,
    clock: [300000, 300000],
    running: null,
    timed: true,
    phase: "waiting",
    paused: false,
    opening: null,
    last: null,
    opponent: "Maia",
    human: 0,
    online: false,
    guest: false,
    result: "*",
    switchSides: false,
    moveNow: false,
    connected: true,
    actual: START.split(" ")[0],
    expected: START.split(" ")[0],
    pending: null,
    lines: [],
    reviewReady: true,
    practiceReady: true,
  };
  settings = {
    lights: true,
    wifi: true,
    lichess: true,
    uci: false,
    version: "0.1.0",
    language: "en",
    card: true,
    audio: true,
    free: 3 * 1073741824,
    sound: "Essential",
    talk: "Both",
    voices: ["Alan", "Christina"],
    voice: 1,
    zone: "Europe/Paris",
    tutor: "off",
    elo: 1500,
    color: "White",
    engine: "HumanLike",
    vintage: "microchess",
    module: "auto",
    level: 1,
    favorites: ["mk5"],
    engines: ["HumanLike", "Strong", "Vintage"],
    clockKeys: ["none", "3+0", "5+3"],
    clock: "5+3",
    voicePacks: ["alan", "christina"],
    bookFiles: ["a.bin", "b.bin"],
    profiles: { revision: 1, limit: 8, items: [] },
    updates: "Up to date",
    zones: ["Europe/Paris", "UTC"],
    books: ["Gambits", "Closed games"],
    book: 0,
    cadences: ["No clock", "3 min", "5 min + 3 s"],
    cadence: 2,
    humanTime: true,
    speed: "×1",
    display: ["1 min", null],
    network: "http://127.0.0.1:8647/",
  };
  updates = {
    revision: 4,
    version: "0.1.0",
    enabled: true,
    headline: "Up to date",
    text: "Checked today",
    problem: false,
    progress: null,
    checking: false,
    ready: false,
    page: 0,
    pages: 0,
    rows: [],
    choose: true,
    open: true,
    check: "Check",
    download: null,
    cancel: null,
  };

  /** The browser's `fetch`, for the page's own origin. */
  fetch = async (url, options = {}) => {
    options.signal?.throwIfAborted();
    this.pending++;
    try {
      const answer = await this.#respond(String(url), options);
      options.signal?.throwIfAborted();
      return answer;
    } finally {
      this.pending--;
    }
  };

  /** What the live socket sends every 400 ms. */
  push(changes = {}) {
    Object.assign(this.state, changes);
    for (const socket of this.sockets)
      if (socket.readyState === 1) {
        const guest = socket.token === GUEST;
        const { lines, connected, ...rest } = this.state;
        const seen = guest ? { ...rest, guest } : this.state;
        socket.onmessage?.({ data: JSON.stringify(seen) });
      }
  }

  drop() {
    for (const socket of this.sockets.splice(0)) {
      socket.readyState = 3;
      socket.onclose?.();
    }
  }

  async #respond(url, { method = "GET", headers = {}, body }) {
    if (this.offline) throw new TypeError("Failed to fetch");
    if (url === "/roms.json" && this.known) return json({ roms: this.known });
    if (url === "/roms.json")
      return new Response(await readFile(new URL("../installer/roms.json", import.meta.url)));
    const path = url.replace("/api/v1/", "");
    if (path === url) throw Error(`the page asked for ${url}`);
    const data = Buffer.from(body === undefined ? [] : await new Response(body).arrayBuffer());
    const get = (name) => headers[name] ?? "";
    if (path !== "action") this.log.push(`${method} ${path}`);
    if (this.refused.has(path)) return refuse(409);
    if (path === "pair") {
      if (get("X-Femto") !== "pair" || data.toString() !== PIN) return refuse(403);
      return json({ token: OWNER });
    }
    if (get("Authorization") !== `Bearer ${OWNER}`) return refuse(403);
    const folder = { games: this.games, repertoires: this.repertoires }[path];
    if (folder)
      return method === "GET"
        ? json([...folder.keys()].slice(+get("X-Offset"), +get("X-Offset") + 64))
        : this.#upload(folder, get, data);
    switch (path) {
      case "guest":
        return json({ token: GUEST });
      case "pgn":
        return json(this.pgn);
      case "settings":
        return json(this.settings);
      case "file": {
        const from = get("X-Collection") === "repertoires" ? this.repertoires : this.games;
        const file = from.get(data.toString());
        return file === undefined ? refuse(404) : bytes(file);
      }
      case "personal":
        return json([...(get("X-Collection") === "roms" ? this.roms : this.config).keys()]);
      case "record": {
        if (method === "POST") {
          this.config.set(get("X-Name"), data);
          return json(true);
        }
        const file =
          get("X-Collection") === "roms"
            ? this.roms.get(`${get("X-Name")}.rom`)
            : this.config.get(get("X-Name"));
        return file === undefined ? refuse(409) : bytes(file);
      }
      case "rom":
        this.roms.set(`${get("X-Name")}.rom`, data);
        return json(true);
      case "action": {
        const action = JSON.parse(data.toString());
        this.log.push(action.op);
        this.actions.push(action);
        const value = this.refused.has(action.op) ? null : this.#act(action);
        return value === null || value === undefined ? json(null, 409) : json(value);
      }
      default:
        return refuse(404);
    }
  }

  #upload(folder, get, data) {
    const restored = hexText(get("X-Restore-Name"));
    const original = get("X-Original");
    if (original && sha256(folder.get(restored) ?? "") !== original) return json(null, 409);
    if (restored && !original && folder.has(restored)) return json(null, 409);
    const name = restored || `${get("X-Name")}-${folder.size}.pgn`;
    folder.set(name, data);
    return json({ name, games: data.toString().split("\n\n[").length });
  }

  #act(action) {
    const { op, value } = action;
    if (Object.hasOwn(this.overrides, op)) return this.overrides[op](action);
    const { settings, state } = this;
    switch (op) {
      case "vintage":
        return PROGRAMS.slice(value, value + 32).map((p) => ({
          ...p,
          index: PROGRAMS.indexOf(p),
          archive: p.id,
          levels: p.levels.length,
        }));
      case "levels":
        return PROGRAMS.find((p) => p.id === value && p.installed)?.levels;
      case "validatePosition":
        return /k/.test(value) && /K/.test(value) && !/4R3\/4K3 w/.test(value);
      case "progress":
        return {
          elo: 1470,
          games: 3,
          provisional: true,
          history: [1450, 1460, 1470],
          puzzles: {
            elo: 1510,
            solved: 2,
            failed: 1,
            streak: 1,
            history: [1500, 1510],
          },
        };
      case "updateStatus":
        return this.updates;
      case "saveProfile":
      case "deleteProfile": {
        const { items } = settings.profiles;
        const { previous, revision, ...profile } = action;
        const gone = op === "deleteProfile" ? value : previous;
        settings.profiles.items = items.filter((p) => p.name !== gone);
        settings.profiles.revision++;
        if (op === "saveProfile")
          settings.profiles.items.push({ ...profile, name: value, missing: null });
        return true;
      }
      case "favorite": {
        const { id } = PROGRAMS[value];
        settings.favorites = settings.favorites.includes(id)
          ? settings.favorites.filter((other) => other !== id)
          : [...settings.favorites, id];
        return true;
      }
    }
    if (action.id !== state.id || action.ply !== state.ply || action.position !== state.fen)
      return null;
    switch (op) {
      case "pause":
      case "practice":
        state.paused = true;
        return true;
      case "resume":
        state.paused = false;
        return true;
      case "explore":
      case "reviewPosition":
        this.examined = action;
        return ++this.revision;
      case "exploreStatus":
        return this.examined.op === "reviewPosition"
          ? { busy: false, ...this.reviewed(this.examined.value) }
          : {
              revision: this.revision,
              busy: false,
              maia: [],
              sample: null,
              elo: this.examined.elo ?? null,
              maiaBusy: false,
              gameOver: false,
              sampleBusy: false,
              opening: null,
              depth: 0,
              source: "Gaia",
              ...this.explored(this.examined.value, this.examined),
            };
      default:
        return true;
    }
  }
}

function json(value, status = 200) {
  return new Response(JSON.stringify(value), { status });
}
function refuse(status) {
  return new Response("Access denied", { status });
}
function bytes(data) {
  const body = Buffer.from(data);
  return new Response(body, {
    headers: { "Content-Length": String(body.length) },
  });
}
export const pairing = `#pair=${PIN}`;
export const watching = `#watch=${GUEST}`;
