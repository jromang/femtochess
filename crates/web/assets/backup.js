// A portable archive contains only original PGNs and explicitly selected
// browser data. No arbitrary card paths, credentials or session storage.
import { sha256 } from "./hash.min.js";
const utf8 = new TextEncoder();
const manifest = "femtochess.json";
const limit = { maxBytes: 64 * 1024 * 1024, maxFiles: 2049 };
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
];

function checkPath(path) {
  const [folder, name, ...rest] = path.split("/");
  valid(
    !rest.length &&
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
    for (const k of ["vintage", "module"])
      valid(p[k] == null || typeof p[k] === "string");
    result[key] = Object.fromEntries(
      profileKeys.filter((k) => Object.hasOwn(p, k)).map((k) => [k, p[k]]),
    );
  }
  return result;
}

function checkMetadata(meta) {
  valid(object(meta) && meta.version === 1 && object(meta.files));
  meta.profiles = profilesForTransfer(meta.profiles);
  const keys = new Set();
  for (const [path, file] of Object.entries(meta.files)) {
    const { folder, name } = checkPath(path);
    valid(object(file) && typeof file.sha256 === "string");
    keys.add(noteId(folder, name, ""));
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

export async function createBackup({ zip }, paths, local, read) {
  valid(paths.length < limit.maxFiles);
  const entries = [],
    files = Object.create(null),
    keys = new Set();
  let total = 0;
  for (const path of paths) {
    const { folder, name } = checkPath(path);
    valid(!Object.hasOwn(files, path));
    const bytes = await read(folder, name);
    total += bytes.length;
    valid(
      bytes.length > 0 && bytes.length <= maxFile && total < limit.maxBytes,
    );
    files[path] = { sha256: hash(bytes) };
    keys.add(noteId(folder, name, ""));
    entries.push({ path, bytes });
  }
  const linked = (all) =>
    Object.fromEntries(
      Object.entries(all).filter(([id]) =>
        keys.has(id.slice(0, id.lastIndexOf("-") + 1)),
      ),
    );
  const meta = {
    version: 1,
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

export async function previewBackup({ readStoredZip }, source, existing, read) {
  const archive = await readStoredZip(source, limit);
  const bytes = archive.get(manifest);
  valid(bytes && bytes.length <= 4 * 1024 * 1024);
  const meta = JSON.parse(
    new TextDecoder("utf-8", { fatal: true }).decode(bytes),
  );
  checkMetadata(meta);
  archive.delete(manifest);
  valid(archive.size === Object.keys(meta.files).length);
  const occupied = new Set(existing.map((path) => path.toLowerCase()));
  const files = [];
  for (const [path, data] of archive) {
    const { folder, name } = checkPath(path);
    valid(
      data.length > 0 &&
        data.length <= maxFile &&
        meta.files[path]?.sha256 === hash(data),
    );
    const key = path.toLowerCase();
    let state = "new";
    if (occupied.has(key)) {
      state = "conflict";
      if (
        existing.includes(path) &&
        hash(await read(folder, name)) === meta.files[path].sha256
      )
        state = "same";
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
