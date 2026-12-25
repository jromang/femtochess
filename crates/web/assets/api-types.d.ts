// What the board and the page say to each other: crates/web/src/lib.rs, and in crates/app/src
// web.rs, variations.rs and profiles.rs. Written by hand; to be generated from the Rust types by
// #293.

export type Color = "White" | "Black";
export type Engine = "HumanLike" | "Strong" | "Vintage";
export type Folder = "games" | "repertoires";

/** What the live socket sends, and `GET state`. Some fields are left out for a spectator. */
export interface State {
  id: number;
  ply: number;
  fen: string;
  /** Milliseconds left, White's then Black's. */
  clock: [number, number];
  /** Whose clock runs: 0 is White. */
  running: 0 | 1 | null;
  timed: boolean;
  phase: "waiting" | "turn" | "thinking" | "move" | "end";
  paused: boolean;
  opening: string | null;
  last: string | null;
  opponent: string;
  human: 0 | 1;
  online: boolean;
  guest: boolean;
  /** As in a PGN: `*` while the game lasts. */
  result: string;
  highlight?: (string | null)[];
  switchSides?: boolean;
  moveNow?: boolean;
  connected?: boolean;
  /** The placement that the board reads, when it recognises the pieces. */
  actual?: string | null;
  /** 64 digits from a8 to h1, when the board only tells which squares are taken. */
  occupied?: string | null;
  expected?: string;
  /** The engine's move that the player has yet to play on the board. */
  pending?: string | null;
  lines?: string[];
  reviewReady?: boolean;
  practiceReady?: boolean;
}

/** How to play: a game to start, or a profile. */
export interface Profile {
  engine: Engine;
  color: Color | "Random";
  elo: number;
  vintage: string;
  level: number;
  module: string;
  clock: string;
  voicePack: string;
  bookFile: string;
  tutor: "off" | "mistakes" | "players";
}
/** A profile kept on the device, with what it needs that is not there. */
export type DeviceProfile = Profile & { name: string; missing: string | null };

export interface Settings {
  lights: boolean;
  wifi: boolean;
  lichess: boolean;
  uci: boolean;
  version: string;
  language: string;
  card: boolean;
  audio: boolean;
  free: number | null;
  sound: "Off" | "Essential" | "All";
  talk: "Opponent" | "Both";
  voices: string[];
  /** Counted from 1: 0 is no voice. */
  voice: number;
  zone: string;
  tutor: Profile["tutor"];
  elo: number;
  color: Profile["color"];
  engine: Engine;
  vintage: string;
  module: string;
  level: number;
  favorites: string[];
  engines: Engine[];
  clockKeys: string[];
  clock: string;
  voicePacks: string[];
  bookFiles: string[];
  profiles: { revision: number | null; limit: number; items: DeviceProfile[] };
  updates: string;
  zones: string[];
  books: string[];
  book: number | null;
  /** The names of `clockKeys`, in the device's language. */
  cadences: string[];
  cadence: number | null;
  humanTime: boolean;
  speed: string;
  display: [string | null, string | null];
  network: string | null;
}

export interface Program {
  index: number;
  id: string;
  archive: string;
  name: string;
  maker: string;
  year: number;
  elo: number | null;
  author: string;
  installed: boolean;
  levels: number;
  modules: string[];
}

export interface Progress {
  elo: number | null;
  games: number;
  provisional: boolean;
  history: number[];
  puzzles: {
    elo: number;
    solved: number;
    failed: number;
    streak: number;
    history: number[];
  } | null;
}

export interface Updates {
  revision: number;
  version: string;
  enabled: boolean;
  headline: string;
  text: string;
  problem: boolean;
  progress: number | null;
  checking: boolean;
  ready: boolean;
  page: number;
  pages: number;
  rows: { label: string; value: string; offer: number | null; selected: boolean | null }[];
  choose: boolean;
  open: boolean;
  check: string | null;
  download: string | null;
  cancel: string | null;
}

/** Results from the point of view of the side to move. */
export interface TreeMove {
  uci: string;
  wins: number;
  draws: number;
  losses: number;
  rating: number | null;
}

/** What the board knows of an explored position. */
export interface Exploration {
  revision: number;
  busy: boolean;
  maia: { uci: string; probability: number }[];
  maiaBusy: boolean;
  sample: { source: string; range: [number, number | null] | null; games: number } | null;
  sampleBusy: boolean;
  elo: number | null;
  gameOver: boolean;
  opening: string | null;
  moves: TreeMove[];
  depth: number;
  lines: { moves: string[]; score: string; dtz: number | null }[];
  source: string;
}

/** What the analyst says of a replayed position, once it is no longer busy. */
export interface Sample {
  busy: boolean;
  score?: string;
  /** White's, from 0 to 1. */
  share?: number | null;
  best?: string | null;
}

/** The position a command is meant for. */
export interface Anchor {
  id: number;
  ply: number;
  position: string;
}

/** What each action answers. A refusal is an HTTP 409. */
export interface Actions {
  analyse: true;
  book: true;
  cancelUpdate: true;
  check: true;
  computers: true;
  deleteProfile: true;
  downloadUpdate: true;
  editOpening: boolean;
  endExplore: true;
  explore: number;
  exploreStatus: Exploration & Sample;
  favorite: true;
  language: true;
  levels: string[];
  lichess: true;
  lights: true;
  now: true;
  pause: true;
  position: true;
  practice: true;
  progress: Progress;
  rest: true;
  resume: true;
  reviewPosition: number;
  sample: true;
  saveProfile: true;
  screen: true;
  sound: true;
  speak: true;
  speed: true;
  start: true;
  switch: true;
  time: true;
  trainOpening: true;
  tutor: true;
  undo: true;
  updateChoice: true;
  updateStatus: Updates;
  updates: true;
  validatePosition: boolean;
  vintage: Program[];
  voice: true;
  wifi: true;
  zone: true;
}
