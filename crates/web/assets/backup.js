// A portable archive contains original PGNs, selected card records and
// browser data. No arbitrary card paths, credentials or session storage.
import { Refusal } from "./errors.js";
import { sha256 } from "./hash.min.js";
import { maxFile, noteId, tags } from "./pgn.js";

/** @import { Folder, Profile } from "./api-types.d.ts" */
/** @import { Entry, Rom } from "./roms.js" */
/** @typedef {Folder | "config" | "roms"} Kind A folder of the archive. */
/** @typedef {{ profiles: Record<string, Partial<Profile>>, notes: Record<string, string>, headers: Record<string, Record<string, string>> }} Local What this browser keeps. */
/** @typedef {Local & { version: 1 | 2, files: Record<string, { sha256: string }> }} Meta */
/** @typedef {{ path: string, folder: Kind, name: string, data: Uint8Array<ArrayBuffer>, state: "new" | "same" | "conflict" }} Found */
/** @typedef {(folder: Kind, name: string) => Promise<Uint8Array<ArrayBuffer>>} Read */
/** @typedef {typeof import("./roms.js")} Archive */

const utf8 = new TextEncoder();
const manifest = "femtochess.json";
export const records = ["settings.toml", "rating.toml", "puzzles.toml", "repertoires.toml"];
const maxSets = 1024;
const maxPgns = 2048;
const limit = {
  maxBytes: 64 * 1024 * 1024,
  maxFiles: maxPgns + maxSets + records.length + 1, // Include the manifest.
};
/** @type {Folder[]} */
export const collections = ["games", "repertoires"];
/** @type {(folder: string) => folder is Folder} */
export const isCollection = (folder) => folder === "games" || folder === "repertoires";
export const hex = (/** @type {Uint8Array} */ bytes) =>
  Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const hash = (/** @type {Uint8Array} */ bytes) => hex(sha256(bytes));
/** @param {unknown} v */
const object = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
/**
 * @param {unknown} value
 * @returns {asserts value}
 */
function valid(value) {
  if (!value) throw new Refusal("invalid-backup");
}
/**
 * @param {unknown} value
 * @returns {asserts value}
 */
function fits(value) {
  if (!value) throw new Refusal("file-too-large");
}
const safeKey = (/** @type {string} */ k) =>
  k && !Object.hasOwn(Object.prototype, k) && k !== "prototype";
const profileKeys = [
  "engine",
  "color",
  "vintage",
  "module",
  "elo",
  "level",
  "cadence",
  "clock",
  "voicePack",
  "bookFile",
  "bookSelection",
  "bookMinimum",
  "bookMoves",
  "tutor",
];

/** Check the inventory before asking the board to read any files.
 * @param {string[]} paths
 */
function withinLimits(paths) {
  if (paths.length >= limit.maxFiles) return false;
  let sets = 0;
  let pgns = 0;
  for (const path of paths) {
    const folder = path.split("/", 1)[0];
    if (folder === "roms" && ++sets > maxSets) return false;
    if (isCollection(folder) && ++pgns > maxPgns) return false;
  }
  return true;
}

/** @param {string} name */
export function romName(name) {
  valid(/^[a-z0-9_]+\.rom$/.test(name));
  return name.slice(0, -4);
}

// A personal ROM file is the concatenation of the catalogue's chips, in
// catalogue order. Both the browser and the board verify every chip.
/**
 * @param {string} name
 * @param {Uint8Array} bytes
 * @param {Rom[]} catalogue
 */
export function checkSet(name, bytes, catalogue) {
  const set = romName(name);
  let at = 0;
  for (const chip of catalogue) {
    if (chip.set !== set) continue;
    const end = at + chip.size;
    valid(end <= bytes.length && hash(bytes.subarray(at, end)) === chip.sha256);
    at = end;
  }
  valid(at > 0 && at === bytes.length);
}

/**
 * @param {string} path
 * @param {number} version
 * @returns {{ folder: Kind, name: string }}
 */
function checkPath(path, version) {
  const [folder, name, ...rest] = path.split("/");
  valid(!rest.length);
  if (version === 2 && folder === "config") {
    valid(records.includes(name));
    return { folder, name };
  }
  if (version === 2 && folder === "roms") {
    romName(name);
    return { folder, name };
  }
  valid(
    isCollection(folder) &&
      name &&
      utf8.encode(name).length <= 255 &&
      !name.startsWith(".") &&
      !/[\\:*?"<>|\p{Cc}]/u.test(name) &&
      !/^(?:con|prn|aux|nul|com\d|lpt\d)\s*\./i.test(name) &&
      /\.pgn$/i.test(name),
  );
  return { folder, name };
}

/**
 * @param {any} profiles
 * @returns {Local["profiles"]}
 */
function profilesForTransfer(profiles) {
  valid(object(profiles));
  /** @type {Local["profiles"]} */
  const result = Object.create(null);
  for (const [key, p] of Object.entries(profiles)) {
    valid(
      safeKey(key) &&
        object(p) &&
        ["HumanLike", "Strong", "Vintage"].includes(p.engine) &&
        ["White", "Black", "Random"].includes(p.color),
    );
    for (const k of ["elo", "level", "cadence"]) valid(p[k] == null || Number.isSafeInteger(p[k]));
    for (const k of ["vintage", "module", "clock", "voicePack", "bookFile", "tutor"])
      valid(p[k] == null || typeof p[k] === "string");
    if (Object.hasOwn(p, "bookSelection")) valid(["weighted", "highest"].includes(p.bookSelection));
    if (Object.hasOwn(p, "bookMinimum"))
      valid(Number.isInteger(p.bookMinimum) && p.bookMinimum >= 0 && p.bookMinimum <= 100);
    if (p.bookMoves != null)
      valid(Number.isInteger(p.bookMoves) && p.bookMoves > 0 && p.bookMoves <= 255);
    result[key] = Object.fromEntries(
      profileKeys.filter((k) => Object.hasOwn(p, k)).map((k) => [k, p[k]]),
    );
  }
  return result;
}

/**
 * @param {any} meta
 * @returns {asserts meta is Meta}
 */
function checkMetadata(meta) {
  valid(object(meta) && [1, 2].includes(meta.version) && object(meta.files));
  meta.profiles = profilesForTransfer(meta.profiles);
  /** @type {Set<string>} */
  const keys = new Set();
  valid(withinLimits(Object.keys(meta.files)));
  for (const [path, file] of Object.entries(meta.files)) {
    const { folder, name } = checkPath(path, meta.version);
    valid(object(file) && typeof file.sha256 === "string");
    if (isCollection(folder)) keys.add(noteId(folder, name, ""));
  }
  for (const group of ["headers", "notes"]) {
    valid(object(meta[group]));
    for (const [id, value] of Object.entries(meta[group])) {
      valid(/-\d+$/.test(id) && keys.has(id.slice(0, id.lastIndexOf("-") + 1)));
      if (group === "notes") valid(typeof value === "string");
      else
        valid(
          object(value) &&
            Object.entries(value).every(([k, v]) => tags.includes(k) && typeof v === "string"),
        );
    }
  }
}

/**
 * Of what is kept by game (`noteId`), the part of these files.
 * @template T
 * @param {Record<string, T>} all
 * @param {Set<string>} files
 * @returns {Record<string, T>}
 */
const ofFiles = (all, files) =>
  Object.fromEntries(
    Object.entries(all).filter(([id]) => files.has(id.slice(0, id.lastIndexOf("-") + 1))),
  );

// ROMs also pass checkSet, which enforces the exact size of each catalogue entry.
const maxSize = (/** @type {Kind} */ folder) => (folder === "config" ? 65536 : maxFile);

/**
 * @param {Pick<Archive, "zip">} archive
 * @param {string[]} paths
 * @param {Local} local
 * @param {Read} read
 */
export async function createBackup({ zip }, paths, local, read) {
  fits(withinLimits(paths));
  const version = paths.every((path) => isCollection(path.split("/")[0])) ? 1 : 2;
  /** @type {Entry[]} */
  const entries = [];
  /** @type {Meta["files"]} */
  const files = Object.create(null);
  /** @type {Set<string>} */
  const keys = new Set();
  let total = 0;
  for (const path of paths) {
    const { folder, name } = checkPath(path, version);
    valid(!Object.hasOwn(files, path));
    const bytes = await read(folder, name);
    total += bytes.length;
    fits(bytes.length > 0 && bytes.length <= maxSize(folder) && total < limit.maxBytes);
    files[path] = { sha256: hash(bytes) };
    if (isCollection(folder)) keys.add(noteId(folder, name, ""));
    entries.push({ path, bytes });
  }
  const meta = {
    version,
    files,
    profiles: local.profiles,
    notes: ofFiles(local.notes, keys),
    headers: ofFiles(local.headers, keys),
  };
  checkMetadata(meta);
  const bytes = utf8.encode(JSON.stringify(meta));
  fits(bytes.length <= 4 * 1024 * 1024);
  entries.push({ path: manifest, bytes });
  const data = zip(entries);
  fits(data.length <= limit.maxBytes);
  return data;
}

/**
 * @param {Archive["readStoredZip"]} readStoredZip
 * @param {Blob | Uint8Array} source
 * @returns {Promise<{ archive: Map<string, Uint8Array<ArrayBuffer>>, meta: any }>}
 */
async function open(readStoredZip, source) {
  const archive = await readStoredZip(source, limit);
  const bytes = archive.get(manifest);
  valid(bytes && bytes.length <= 4 * 1024 * 1024);
  return {
    archive,
    meta: JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes)),
  };
}

/**
 * @param {Pick<Archive, "readStoredZip">} archive
 * @param {Blob | Uint8Array} source
 * @param {string[] | ((config: boolean, roms: boolean) => Promise<string[]>)} existing
 * @param {Read} read
 * @param {Rom[] | (() => Promise<Rom[]>)} [catalogue]
 * @returns {Promise<{ files: Found[], meta: Meta }>}
 */
export async function previewBackup({ readStoredZip }, source, existing, read, catalogue = []) {
  const { archive, meta } = await open(readStoredZip, source).catch((cause) => {
    throw new Refusal("invalid-backup", { cause });
  });
  checkMetadata(meta);
  archive.delete(manifest);
  valid(archive.size === Object.keys(meta.files).length);
  if (typeof existing === "function") {
    const paths = Array.from(archive.keys());
    const has = (/** @type {Kind} */ folder) => paths.some((path) => path.startsWith(`${folder}/`));
    existing = await existing(has("config"), has("roms"));
  }
  const occupied = new Set(existing.map((path) => path.toLowerCase()));
  /** @type {Found[]} */
  const files = [];
  for (const [path, data] of archive) {
    const { folder, name } = checkPath(path, meta.version);
    valid(
      data.length > 0 && data.length <= maxSize(folder) && meta.files[path]?.sha256 === hash(data),
    );
    if (folder === "roms") {
      if (typeof catalogue === "function") catalogue = await catalogue();
      checkSet(name, data, catalogue);
    }
    const key = path.toLowerCase();
    /** @type {Found["state"]} */
    let state = "new";
    if (occupied.has(key)) {
      state = "conflict";
      if (existing.includes(path)) {
        // An unreadable record is occupied too. Keep it as a conflict.
        try {
          if (hash(await read(folder, name)) === meta.files[path].sha256) state = "same";
        } catch (error) {
          if (error instanceof Error && error.name === "AbortError") throw error;
        }
      }
    }
    occupied.add(key);
    files.push({ path, folder, name, data, state });
  }
  return { files, meta };
}

/**
 * Only attach annotations to an identical file or one the board just accepted.
 * Keep any personal changes made on this browser since the snapshot.
 * @param {Meta} meta
 * @param {Pick<Found, "folder" | "name">[]} accepted
 * @param {Local} local
 * @returns {Local}
 */
export function mergedData(meta, accepted, local) {
  const ids = new Set(accepted.map(({ folder, name }) => noteId(folder, name, "")));
  return {
    profiles: { ...meta.profiles, ...local.profiles },
    notes: { ...ofFiles(meta.notes, ids), ...local.notes },
    headers: { ...ofFiles(meta.headers, ids), ...local.headers },
  };
}
