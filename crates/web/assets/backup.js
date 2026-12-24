// A portable archive contains original PGNs, selected card records and
// browser data. No arbitrary card paths, credentials or session storage.
import { sha256 } from "./hash.min.js";
const utf8 = new TextEncoder();
const manifest = "femtochess.json";
const limit = { maxBytes: 64 * 1024 * 1024, maxFiles: 2565 };
export const collections = ["games", "repertoires"];
export const maxFile = 16 * 1024 * 1024;
export const hex = (bytes) =>
  Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const hash = (bytes) => hex(sha256(bytes));
const object = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const valid = (value) => {
  if (!value) throw Error("Invalid backup");
};
const safeKey = (k) =>
  k && !Object.hasOwn(Object.prototype, k) && k !== "prototype";
export const noteId = (folder, name, part) =>
  (folder === "games" ? "" : "repertoires/") + name + "-" + part;
export const tags = [
  "White",
  "Black",
  "Event",
  "Date",
  "Site",
  "Round",
  "Opening",
];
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
  "tutor",
];

export const records = [
  "settings.toml",
  "rating.toml",
  "puzzles.toml",
  "repertoires.toml",
];
export function romName(name) {
  valid(/^[a-z0-9_]+\.rom$/.test(name));
  return name.slice(0, -4);
}

// A personal ROM file is the concatenation of the catalogue's chips, in
// catalogue order. Both the browser and the board verify every chip.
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
    collections.includes(folder) &&
      name &&
      utf8.encode(name).length <= 255 &&
      !name.startsWith(".") &&
      !/[\\:*?"<>|\p{Cc}]/u.test(name) &&
      !/^(?:con|prn|aux|nul|com\d|lpt\d)\s*\./i.test(name) &&
      /\.pgn$/i.test(name),
  );
  return { folder, name };
}

function profilesForTransfer(profiles) {
  valid(object(profiles));
  const result = Object.create(null);
  for (const [key, p] of Object.entries(profiles)) {
    valid(
      safeKey(key) &&
        object(p) &&
        ["HumanLike", "Strong", "Vintage"].includes(p.engine) &&
        ["White", "Black", "Random"].includes(p.color),
    );
    for (const k of ["elo", "level", "cadence"])
      valid(p[k] == null || Number.isSafeInteger(p[k]));
    for (const k of [
      "vintage",
      "module",
      "clock",
      "voicePack",
      "bookFile",
      "tutor",
    ])
      valid(p[k] == null || typeof p[k] === "string");
    result[key] = Object.fromEntries(
      profileKeys.filter((k) => Object.hasOwn(p, k)).map((k) => [k, p[k]]),
    );
  }
  return result;
}

function checkMetadata(meta) {
  valid(object(meta) && [1, 2].includes(meta.version) && object(meta.files));
  meta.profiles = profilesForTransfer(meta.profiles);
  const keys = new Set();
  let sets = 0;
  for (const [path, file] of Object.entries(meta.files)) {
    const { folder, name } = checkPath(path, meta.version);
    if (folder === "roms") valid(++sets <= 512);
    if (collections.includes(folder)) valid(keys.size < 2048);
    valid(object(file) && typeof file.sha256 === "string");
    if (collections.includes(folder)) keys.add(noteId(folder, name, ""));
  }
  for (const group of ["headers", "notes"]) {
    valid(object(meta[group]));
    for (const [id, value] of Object.entries(meta[group])) {
      valid(/-\d+$/.test(id) && keys.has(id.slice(0, id.lastIndexOf("-") + 1)));
      if (group === "notes") valid(typeof value === "string");
      else
        valid(
          object(value) &&
            Object.entries(value).every(
              ([k, v]) => tags.includes(k) && typeof v === "string",
            ),
        );
    }
  }
}

const maxSize = (folder) =>
  folder === "config" ? 65536 : folder === "roms" ? 2 * 1024 * 1024 : maxFile;

export async function createBackup({ zip }, paths, local, read) {
  valid(paths.length < limit.maxFiles);
  const version = paths.every((path) =>
    collections.includes(path.split("/")[0]),
  )
    ? 1
    : 2;
  const entries = [],
    files = Object.create(null),
    keys = new Set();
  let total = 0;
  for (const path of paths) {
    const { folder, name } = checkPath(path, version);
    valid(!Object.hasOwn(files, path));
    const bytes = await read(folder, name);
    total += bytes.length;
    valid(
      bytes.length > 0 &&
        bytes.length <= maxSize(folder) &&
        total < limit.maxBytes,
    );
    files[path] = { sha256: hash(bytes) };
    if (collections.includes(folder)) keys.add(noteId(folder, name, ""));
    entries.push({ path, bytes });
  }
  const linked = (all) =>
    Object.fromEntries(
      Object.entries(all).filter(([id]) =>
        keys.has(id.slice(0, id.lastIndexOf("-") + 1)),
      ),
    );
  const meta = {
    version,
    files,
    profiles: local.profiles,
    notes: linked(local.notes),
    headers: linked(local.headers),
  };
  checkMetadata(meta);
  const bytes = utf8.encode(JSON.stringify(meta));
  valid(bytes.length <= 4 * 1024 * 1024);
  entries.push({ path: manifest, bytes });
  const data = zip(entries);
  valid(data.length <= limit.maxBytes);
  return data;
}

export async function previewBackup(
  { readStoredZip },
  source,
  existing,
  read,
  catalogue = [],
) {
  const archive = await readStoredZip(source, limit);
  const bytes = archive.get(manifest);
  valid(bytes && bytes.length <= 4 * 1024 * 1024);
  const meta = JSON.parse(
    new TextDecoder("utf-8", { fatal: true }).decode(bytes),
  );
  checkMetadata(meta);
  archive.delete(manifest);
  valid(archive.size === Object.keys(meta.files).length);
  if (typeof existing === "function") {
    const paths = Array.from(archive.keys());
    const has = (folder) => paths.some((path) => path.startsWith(folder + "/"));
    existing = await existing(has("config"), has("roms"));
  }
  const occupied = new Set(existing.map((path) => path.toLowerCase()));
  const files = [];
  for (const [path, data] of archive) {
    const { folder, name } = checkPath(path, meta.version);
    valid(
      data.length > 0 &&
        data.length <= maxSize(folder) &&
        meta.files[path]?.sha256 === hash(data),
    );
    if (folder === "roms") {
      if (typeof catalogue === "function") catalogue = await catalogue();
      checkSet(name, data, catalogue);
    }
    const key = path.toLowerCase();
    let state = "new";
    if (occupied.has(key)) {
      state = "conflict";
      if (existing.includes(path)) {
        // An unreadable record is occupied too. Keep it as a conflict.
        try {
          if (hash(await read(folder, name)) === meta.files[path].sha256)
            state = "same";
        } catch (error) {
          if (error.name === "AbortError") throw error;
        }
      }
    }
    occupied.add(key);
    files.push({ path, folder, name, data, state });
  }
  return { files, meta };
}

// Only attach annotations to an identical file or one the board just accepted.
// Keep any personal changes made on this browser since the snapshot.
export function mergedData(meta, accepted, local) {
  const ids = new Set(
    accepted.map(({ folder, name }) => noteId(folder, name, "")),
  );
  const merge = (group) => {
    const values = Object.entries(meta[group]).filter(([id]) =>
      ids.has(id.slice(0, id.lastIndexOf("-") + 1)),
    );
    return { ...Object.fromEntries(values), ...local[group] };
  };
  return {
    profiles: { ...meta.profiles, ...local.profiles },
    notes: merge("notes"),
    headers: merge("headers"),
  };
}
