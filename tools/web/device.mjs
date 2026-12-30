// The board's Web service as the page sees it: the addresses, requests and answers that
// crates/web/src/api describes, over a card, a game and preferences kept in memory. Nothing listens
// on the network and no time passes by itself.
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";

export const START = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const PIN = "0123456789";
const OWNER = "a".repeat(32);
const GUEST = "b".repeat(32);

const sha256 = (data) => createHash("sha256").update(data).digest("hex");

const PROGRAMS = [
  {
    id: "microchess",
    name: "MicroChess",
    maker: "MOS",
    year: 1976,
    elo: 900,
    author: "Peter Jennings",
    processor: "6502",
    availability: "builtIn",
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
    processor: "65C02",
    availability: "complete",
    levels: ["1 · 5 s", "2 · 15 s", "3 · 30 s"],
    first_level: 2,
    modules: ["hg440"],
  },
  {
    id: "mk5",
    name: "Mark V",
    maker: "SciSys",
    year: 1981,
    elo: null,
    author: "David Levy",
    processor: "6502",
    availability: "missing",
    levels: ["1", "2"],
    modules: [],
  },
];

export class Device {
  /** Every request in order, as `POST games`; each question and command as its `op`. */
  log = [];
  /** Every question and command, its name as `op`, a command with its `game`. */
  actions = [];
  /** The code of the refusal that answers a request, whatever it asks: by `op` or by address. */
  refused = new Map();
  offline = false;
  direct = false;
  games = new Map();
  repertoires = new Map();
  config = new Map([["rating.toml", "games = 3\n"]]);
  roms = new Map();
  romImport = "idle";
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
    theme: "green",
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
    computers: false,
    networks: null,
    account: null,
    bridges: [],
    computer: null,
    version: "0.1.0",
    language: "en",
    card: true,
    audio: true,
    free: 3 * 1073741824,
    sound: "essential",
    talk: "both",
    voices: [
      { id: "alan", name: "Alan" },
      { id: "christina", name: "Christina" },
    ],
    voice: "alan",
    zone: "Europe/Paris",
    tutor: "off",
    elo: 1500,
    color: "White",
    engine: "HumanLike",
    vintage: "microchess",
    module: "auto",
    level: 1,
    favourites: ["mk5"],
    engines: ["HumanLike", "Strong", "Vintage"],
    clock: "5+3",
    clocks: [
      { id: "none", name: "No clock" },
      { id: "3+0", name: "3 min" },
      { id: "5+3", name: "5 min + 3 s" },
    ],
    profiles: { revision: 1, limit: 8, items: [] },
    updates: "Up to date",
    zones: ["Europe/Paris", "UTC"],
    books: [
      { id: "a.bin", name: "Gambits" },
      { id: "b.bin", name: "Closed games" },
    ],
    book: "a.bin",
    bookPlays: {},
    humanTime: true,
    speed: "×1",
    clockAtRest: 1,
    screenOff: null,
    network: "http://127.0.0.1:8647/",
  };
  updates = {
    installed: [],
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
    const { pathname, searchParams } = new URL(url, "http://board");
    const path = pathname.replace("/api/v1/", "");
    if (path === pathname) throw Error(`the page asked for ${url}`);
    const query = Object.fromEntries(searchParams);
    const data = Buffer.from(body === undefined ? [] : await new Response(body).arrayBuffer());
    const spoken = ["ask", "command", "train"].includes(path);
    if (!spoken) this.log.push(`${method} ${path}`);
    if (this.refused.has(path)) return refuse(this.refused.get(path));
    if (path === "pair") {
      if (headers["X-Femto"] === "direct" && !data.length)
        return json(this.direct ? { token: OWNER } : null);
      if (this.direct || headers["X-Femto"] !== "pair" || data.toString() !== PIN)
        return refuse("wrongPin");
      return json({ token: OWNER });
    }
    if (headers.Authorization !== `Bearer ${OWNER}`) return refuse("accessEnded");
    if (spoken) return this.#hear(path, JSON.parse(data.toString()));
    return method === "GET" ? this.#read(path, query) : this.#write(path, query, data);
  }

  #folder(name) {
    return { games: this.games, repertoires: this.repertoires }[name];
  }

  #read(path, { offset, folder, name, kind, set }) {
    switch (path) {
      case "games":
      case "repertoires":
        return json([...this.#folder(path).keys()].slice(+offset, +offset + 64));
      case "file":
        return bytes(this.#folder(folder).get(name));
      case "guest":
        return json({ token: GUEST });
      case "guest-qr":
        return json([
          [true, false],
          [false, true],
        ]);
      case "pgn":
        return json(this.pgn);
      case "settings":
        return json(this.settings);
      case "personal":
        return json([...(kind === "roms" ? this.roms : this.config).keys()]);
      case "record":
        return bytes(this.config.get(name));
      case "rom":
        return bytes(this.roms.get(`${set}.rom`));
      default:
        throw Error(`no address ${path}`);
    }
  }

  #write(path, query, data) {
    switch (path) {
      case "games":
      case "repertoires":
        return this.#upload(this.#folder(path), query, data);
      case "record":
        this.config.set(query.name, data);
        return json(null);
      case "rom":
        this.roms.set(`${query.set}.rom`, data);
        return json(null);
      default:
        throw Error(`no address ${path}`);
    }
  }

  #upload(folder, { as, name, original }, data) {
    if (as === "replacement" && sha256(folder.get(name) ?? "") !== original)
      return refuse("fileChanged");
    if (as === "copy" && folder.has(name)) return refuse("fileExists");
    const file = as === "import" ? `${name}-${folder.size}.pgn` : name;
    folder.set(file, data);
    return json({ name: file, games: data.toString().split("\n\n[").length });
  }

  /** A question, a command or a training, answered under its name. */
  #hear(path, body) {
    const { game, command = body } = body;
    const [op, fields] =
      path === "train"
        ? [path, body]
        : typeof command === "string"
          ? [command]
          : Object.entries(command)[0];
    const said = { op, ...fields, ...(game && { game }) };
    this.log.push(op);
    this.actions.push(said);
    if (this.refused.has(op)) return refuse(this.refused.get(op));
    if (path === "ask") return json({ [op]: this.#answer(said) });
    const { id, ply, fen } = this.state;
    if (said.game.id !== id || said.game.ply !== ply || said.game.fen !== fen)
      return refuse("staleGame");
    const answer = this.#act(said);
    return json(answer === undefined ? null : { [op]: answer });
  }

  #answer({ op, fen, program, offset, before }) {
    switch (op) {
      case "romImport":
        return this.romImport;
      case "diagnostics":
        return {
          before: before === null ? 3 : null,
          entries: [{ seconds: before === null ? 5 : 2, event: { memory: { dma: 8192 } } }],
          warnings: [],
          dropped: 1,
        };
      case "programs":
        return PROGRAMS.slice(offset, offset + 32).map(({ levels, ...p }) => ({
          first_level: 1,
          ...p,
          archive: p.id,
        }));
      case "levels":
        return PROGRAMS.find(
          (p) => p.id === program && ["complete", "builtIn"].includes(p.availability),
        ).levels;
      case "isLegal":
        return /k/.test(fen) && /K/.test(fen) && !/4R3\/4K3 w/.test(fen);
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
      case "updates":
        return this.updates;
      default:
        throw Error(`no question ${op}`);
    }
  }

  #act(command) {
    const { settings, state } = this;
    const { profiles } = settings;
    switch (command.op) {
      case "importRoms":
        this.romImport = { finished: { installed: ["mm4"], existing: [] } };
        return;
      case "takeSpeech":
      case "returnSpeech":
        return;
      case "saveProfile":
      case "deleteProfile": {
        const { op, name, replaces, profile } = command;
        const gone = op === "deleteProfile" ? name : replaces;
        profiles.items = profiles.items.filter((p) => p.name !== gone);
        profiles.revision++;
        if (op === "saveProfile") profiles.items.push({ name, ...profile, missing: null });
        return;
      }
      case "toggleFavourite": {
        const { program } = command;
        settings.favourites = settings.favourites.includes(program)
          ? settings.favourites.filter((other) => other !== program)
          : [...settings.favourites, program];
        return;
      }
      case "pause":
      case "practice":
        state.paused = true;
        return;
      case "resume":
        state.paused = false;
        return;
      case "explore":
      case "review":
        this.examined = command;
        return ++this.revision;
      case "exploreStatus": {
        const { fen, compare } = this.examined;
        return {
          busy: false,
          opening: null,
          gameOver: false,
          elo: compare?.elo ?? null,
          maia: [],
          maiaBusy: false,
          sample: null,
          sampleBusy: false,
          depth: 0,
          source: "Gaia",
          computers: [],
          maxExtra: 3,
          otherEngines: [],
          elapsedMs: null,
          ...this.explored(fen, compare),
        };
      }
      case "reviewStatus":
        return { best: null, ...this.reviewed(this.examined.fen) };
    }
  }
}

function json(value, status = 200) {
  return new Response(JSON.stringify(value), { status });
}
function refuse(code) {
  return json({ code }, 409);
}
function bytes(data) {
  if (data === undefined) return refuse("fileNotFound");
  const body = Buffer.from(data);
  return new Response(body, {
    headers: { "Content-Length": String(body.length) },
  });
}
export const pairing = `#pair=${PIN}`;
export const watching = `#watch=${GUEST}`;
