// FemtoChess's web installer: fills the SD card from sd-pack.json, each file downloaded from its
// own source and checked by SHA-256, written straight to the card (Chrome, Edge: the File System
// Access API) or into a ZIP to unpack onto it (other browsers). The firmware is flashed by ESP
// Web Tools (index.html). The card keeps a record of what it was filled with
// (femtochess/pack.json), which FemtoChess's updates read. The functions below the UI part are
// plain and tested with Node (test.mjs).

import { describe, megabytes, setupLanguage, t } from "./i18n.js";
import { sourceKind, downloadSource } from "./sources.js";
import { sharedMagnet } from "./webtorrent.js";

/** SHA-256 of bytes, in hex. */
export async function sha256Hex(bytes) {
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/** The opening names' parts as one list: the header once, then every part without its own. */
export function joinTsv(parts) {
  let out = "eco\tname\tpgn\n";
  for (const text of parts) {
    const firstLine = text.indexOf("\n");
    out += firstLine < 0 ? "" : text.slice(firstLine + 1);
  }
  return new TextEncoder().encode(out);
}

/** Downloads `url`, telling `onBytes(received, total)` as it comes. */
export async function download(url, onBytes = () => {}) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
  const total = Number(response.headers.get("content-length")) || 0;
  if (!response.body) return new Uint8Array(await response.arrayBuffer());
  const reader = response.body.getReader();
  const chunks = [];
  let received = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    chunks.push(value);
    received += value.length;
    onBytes(received, total);
  }
  const bytes = new Uint8Array(received);
  let at = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, at);
    at += chunk.length;
  }
  return bytes;
}

/** A file of the pack, downloaded (or joined from its parts) and checked. */
export async function fetchFile(file, onBytes = () => {}, get = download) {
  let bytes;
  if (file.parts) {
    const texts = [];
    for (const url of file.parts) {
      texts.push(new TextDecoder().decode(await get(url)));
      onBytes(texts.length, file.parts.length);
    }
    if (file.join !== "tsv") throw new Error(`${file.path}: unknown join ${file.join}`);
    bytes = joinTsv(texts);
  } else {
    bytes = await get(file.url, onBytes);
  }
  const sum = await sha256Hex(bytes);
  if (bytes.length !== file.size || sum !== file.sha256) {
    throw new Error(`${file.path} · ${t("invalid")} (SHA-256 ${sum.slice(0, 12)}…)`);
  }
  return bytes;
}

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
})();

/** The CRC-32 a ZIP file stores. */
export function crc32(bytes) {
  let c = 0xffffffff;
  for (let i = 0; i < bytes.length; i++) c = CRC_TABLE[(c ^ bytes[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

/** A ZIP archive of `entries` ({ path, bytes }), stored without compression (the files are
 * already compressed, or small). */
export function zip(entries) {
  const encoder = new TextEncoder();
  const locals = [];
  const centrals = [];
  let offset = 0;
  for (const { path, bytes } of entries) {
    const name = encoder.encode(path);
    const crc = crc32(bytes);
    const local = new DataView(new ArrayBuffer(30));
    local.setUint32(0, 0x04034b50, true);
    local.setUint16(4, 20, true); // version needed
    local.setUint16(6, 0x0800, true); // UTF-8 names
    local.setUint16(8, 0, true); // stored
    local.setUint32(14, crc, true);
    local.setUint32(18, bytes.length, true);
    local.setUint32(22, bytes.length, true);
    local.setUint16(26, name.length, true);
    const central = new DataView(new ArrayBuffer(46));
    central.setUint32(0, 0x02014b50, true);
    central.setUint16(4, 20, true);
    central.setUint16(6, 20, true);
    central.setUint16(8, 0x0800, true);
    central.setUint16(10, 0, true);
    central.setUint32(16, crc, true);
    central.setUint32(20, bytes.length, true);
    central.setUint32(24, bytes.length, true);
    central.setUint16(28, name.length, true);
    central.setUint32(42, offset, true);
    locals.push(new Uint8Array(local.buffer), name, bytes);
    centrals.push(new Uint8Array(central.buffer), name);
    offset += 30 + name.length + bytes.length;
  }
  const centralSize = centrals.reduce((n, part) => n + part.length, 0);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, entries.length, true);
  end.setUint16(10, entries.length, true);
  end.setUint32(12, centralSize, true);
  end.setUint32(16, offset, true);
  const parts = [...locals, ...centrals, new Uint8Array(end.buffer)];
  const out = new Uint8Array(parts.reduce((n, part) => n + part.length, 0));
  let at = 0;
  for (const part of parts) {
    out.set(part, at);
    at += part.length;
  }
  return out;
}

// ---- The user's ROMs ----
//
// FemtoChess cannot give the vintage machines' ROMs: it knows them by their hashes
// (roms.json) and finds them in whatever the user has, a MAME set, a collection of sets, zips
// within zips, read in slices so that a large archive is never loaded whole. Each one found is
// checked by its SHA-256 and goes on the card as MAME's set (engines/retro/rebel5.zip…).

/** Reads a part of a Blob or of bytes. */
function reader(source) {
  if (source instanceof Uint8Array) {
    return { size: source.length, read: async (at, n) => source.subarray(at, at + n) };
  }
  return {
    size: source.size,
    read: async (at, n) => new Uint8Array(await source.slice(at, at + n).arrayBuffer()),
  };
}

const u16 = (b, at) => b[at] | (b[at + 1] << 8);
const u32 = (b, at) => (b[at] | (b[at + 1] << 8) | (b[at + 2] << 16) | (b[at + 3] << 24)) >>> 0;

/** A zip's entries from its central directory; none if it is not a zip. */
async function zipEntries(r) {
  const tailSize = Math.min(r.size, 65536 + 22);
  const tail = await r.read(r.size - tailSize, tailSize);
  let end = -1;
  for (let at = tail.length - 22; at >= 0; at--) {
    if (u32(tail, at) === 0x06054b50) {
      end = at;
      break;
    }
  }
  if (end < 0) return [];
  const count = u16(tail, end + 10);
  const size = u32(tail, end + 12);
  const start = u32(tail, end + 16);
  const directory = await r.read(start, size);
  const entries = [];
  let at = 0;
  for (let i = 0; i < count && at + 46 <= directory.length; i++) {
    if (u32(directory, at) !== 0x02014b50) break;
    const nameLength = u16(directory, at + 28);
    entries.push({
      name: new TextDecoder().decode(directory.subarray(at + 46, at + 46 + nameLength)),
      method: u16(directory, at + 10),
      crc: u32(directory, at + 16),
      packed: u32(directory, at + 20),
      size: u32(directory, at + 24),
      local: u32(directory, at + 42),
    });
    at += 46 + nameLength + u16(directory, at + 30) + u16(directory, at + 32);
  }
  return entries;
}

/** An entry's bytes, unpacked and checked against its CRC-32; null if that fails. */
async function unpackEntry(r, entry) {
  const header = await r.read(entry.local, 30);
  if (u32(header, 0) !== 0x04034b50) return null;
  const data = entry.local + 30 + u16(header, 26) + u16(header, 28);
  const packed = await r.read(data, entry.packed);
  let bytes;
  if (entry.method === 0) {
    bytes = packed;
  } else if (entry.method === 8) {
    const stream = new Blob([packed]).stream().pipeThrough(new DecompressionStream("deflate-raw"));
    try {
      bytes = new Uint8Array(await new Response(stream).arrayBuffer());
    } catch {
      return null; // damaged
    }
  } else {
    return null;
  }
  return bytes.length === entry.size && crc32(bytes) === entry.crc ? bytes : null;
}

/** The ROMs of `known` (rows of roms.json) found in `source` (a Blob or bytes): the file
 * itself, or in a zip, a zip in a zip…; each checked by its SHA-256, one copy each. */
export async function scanRoms(source, known, depth = 4) {
  const found = new Map();
  const matches = async (bytes) => {
    const candidates = known.filter((k) => k.size === bytes.length);
    if (!candidates.length) return null;
    const sum = await sha256Hex(bytes);
    return candidates.find((k) => k.sha256 === sum) ?? null;
  };
  const look = async (src, depth) => {
    const r = reader(src);
    if (known.some((k) => k.size === r.size)) {
      const bytes = src instanceof Uint8Array ? src : await r.read(0, r.size);
      const rom = await matches(bytes);
      if (rom) {
        if (!found.has(rom.sha256)) found.set(rom.sha256, { rom, bytes });
        return;
      }
    }
    if (depth === 0) return;
    for (const entry of await zipEntries(r)) {
      if (entry.name.toLowerCase().endsWith(".zip") && entry.size <= 64 << 20) {
        const inner = await unpackEntry(r, entry);
        if (inner) await look(inner, depth - 1);
      } else if (known.some((k) => k.size === entry.size && parseInt(k.crc32, 16) === entry.crc)) {
        const bytes = await unpackEntry(r, entry);
        const rom = bytes && (await matches(bytes));
        if (rom && !found.has(rom.sha256)) found.set(rom.sha256, { rom, bytes });
      }
    }
  };
  await look(source, depth);
  return [...found.values()];
}

/** The ROMs of `known` found in files: those of a folder (a download, an emulator's ROMs), of
 * which only ROM-sized files and zips are searched, or the one file chosen or downloaded; each
 * as scanRoms does, one copy each. `onProgress(done, total)` follows the search. */
export async function scanFiles(files, known, onProgress = () => {}) {
  const worth =
    files.length === 1
      ? files
      : files.filter((f) => known.some((k) => k.size === f.size) || /\.zip$/i.test(f.name ?? ""));
  const found = new Map();
  const contents = new Set(known.map((k) => k.sha256)).size;
  for (const [i, file] of worth.entries()) {
    if (found.size === contents) break;
    onProgress(i, worth.length);
    let items = [];
    try {
      items = await scanRoms(file, known);
    } catch {
      // An unreadable file: the others may hold them.
    }
    for (const item of items) if (!found.has(item.rom.sha256)) found.set(item.rom.sha256, item);
  }
  onProgress(worth.length, worth.length);
  return [...found.values()];
}

/** The sets of `known` whose files were all found (`found`: items of scanRoms, one for each
 * content: a file several sets share counts for them all), each as the card's file: MAME's set,
 * its files in the machine's order. */
export function romSets(found, known) {
  const sets = [...new Set(known.map((k) => k.set))];
  return sets.flatMap((set) => {
    const files = known.filter((k) => k.set === set);
    const items = files.map((k) => found.find((f) => f.rom.sha256 === k.sha256));
    if (items.some((item) => !item)) return [];
    return [{
      set,
      name: files[0].name,
      path: `engines/retro/${set}.zip`,
      bytes: zip(items.map(({ bytes }, i) => ({ path: files[i].file, bytes }))),
    }];
  });
}

/** The folder of `path` under `root`, created as needed (File System Access API). */
async function folderOf(root, path) {
  const names = path.split("/");
  let folder = root;
  for (const name of names.slice(0, -1)) {
    folder = await folder.getDirectoryHandle(name, { create: true });
  }
  return { folder, name: names[names.length - 1] };
}

/** Whether the card already holds this very file. */
export async function alreadyThere(root, file) {
  try {
    const { folder, name } = await folderOf(root, file.path);
    const handle = await folder.getFileHandle(name);
    const blob = await handle.getFile();
    if (blob.size !== file.size) return false;
    return (await sha256Hex(await blob.arrayBuffer())) === file.sha256;
  } catch {
    return false;
  }
}

export async function writeFile(root, path, bytes) {
  const { folder, name } = await folderOf(root, path);
  const handle = await folder.getFileHandle(name, { create: true });
  const writable = await handle.createWritable();
  await writable.write(bytes);
  await writable.close();
}

// ---- The card's record ----
//
// The card keeps a record of what it holds, femtochess/pack.json: the manifest it was filled from
// (sd-pack.json, or a release's latest.json) with "installed": [item ids]. FemtoChess's updates
// compare it with a new release (crates/sdpack). It is written last, once every file is there.

export const CARD_RECORD = "femtochess/pack.json";

/** A semantic version's parts ("0.2.0-rc.1+abc"), or null. */
function semver(text) {
  const m = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+[0-9A-Za-z.-]+)?$/.exec(
    typeof text === "string" ? text : "",
  );
  return m && { core: [m[1], m[2], m[3]].map(Number), pre: m[4] ? m[4].split(".") : [] };
}

/** Compares two semantic versions as semver.org does: negative, zero or positive. */
export function compareVersions(a, b) {
  const [x, y] = [semver(a), semver(b)];
  if (!x || !y) throw new Error(`not a version: ${x ? b : a}`);
  for (let i = 0; i < 3; i++) if (x.core[i] !== y.core[i]) return x.core[i] - y.core[i];
  if (!x.pre.length || !y.pre.length) return y.pre.length - x.pre.length; // a release after its pre-releases
  for (let i = 0; i < Math.min(x.pre.length, y.pre.length); i++) {
    const [p, q] = [x.pre[i], y.pre[i]];
    const [pn, qn] = [/^\d+$/.test(p), /^\d+$/.test(q)];
    if (pn && qn && p !== q) return Number(p) - Number(q);
    if (pn !== qn) return pn ? -1 : 1;
    if (p !== q) return p < q ? -1 : 1;
  }
  return x.pre.length - y.pre.length;
}

/** The newer of two manifests: a release's is newer than none (the installer's first pack); the
 * first if they are as new. */
export function newestManifest(a, b) {
  const [x, y] = [semver(a.release), semver(b.release)];
  if (!y) return a;
  if (!x) return b;
  return compareVersions(a.release, b.release) >= 0 ? a : b;
}

/** The card's record: `manifest` with the ids of its items in `installed`, in its order. */
export function cardRecord(manifest, installed) {
  const { installed: _, ...rest } = manifest;
  return { ...rest, installed: manifest.items.filter((item) => installed.includes(item.id)).map((item) => item.id) };
}

/** The record's bytes, as the card keeps them. */
export function recordBytes(manifest, installed) {
  return new TextEncoder().encode(`${JSON.stringify(cardRecord(manifest, installed), null, 2)}\n`);
}

/** A record read from the card ({ manifest, installed }), or null if it is not one. */
export function parseCardRecord(text) {
  try {
    const { installed, ...manifest } = JSON.parse(text);
    if (!Array.isArray(manifest.items)) return null;
    return { manifest, installed: Array.isArray(installed) ? installed.filter((id) => typeof id === "string") : [] };
  } catch {
    return null;
  }
}

/** The card's record, if it has one (File System Access API), without creating anything. */
export async function readCardRecord(root) {
  try {
    const names = CARD_RECORD.split("/");
    let folder = root;
    for (const name of names.slice(0, -1)) folder = await folder.getDirectoryHandle(name);
    const handle = await folder.getFileHandle(names[names.length - 1]);
    return parseCardRecord(await (await handle.getFile()).text());
  } catch {
    return null;
  }
}

/** What to put on the card: the items `chosen` (ids of `pack`, the installer's), and those the
 * card's record (`previous`, or null) says it holds, so that they are brought up to date too;
 * each from the newer of the two manifests, which the record keeps. An item chosen that only the
 * installer's older pack has is written but not recorded. */
export function fillPlan(pack, previous, chosen) {
  const manifest = previous ? newestManifest(pack, previous.manifest) : pack;
  const wanted = new Set([...chosen, ...(previous?.installed ?? [])]);
  const items = manifest.items.filter((item) => wanted.has(item.id));
  const installed = items.map((item) => item.id);
  for (const id of chosen) {
    const item = installed.includes(id) ? null : pack.items.find((i) => i.id === id);
    if (item) items.push(item);
  }
  return { manifest, items, installed };
}

/** Fills the card at `root` as `plan` (fillPlan) says: each file unless it is already there,
 * then `extra` files ({ path, bytes }: the user's ROMs), then the card's record, last. A file
 * that fails stops it all, and the record stays as it was. `onStatus(item, text, done)` follows
 * each item; `get` downloads (tests give their own). */
export async function fillCard(root, plan, { extra = [], onStatus = () => {}, get = download } = {}) {
  for (const item of plan.items) {
    for (const file of item.files) {
      onStatus(item, t("checking"));
      if (await alreadyThere(root, file)) continue;
      const bytes = await fetchFile(
        file,
        (got, total) => onStatus(item, progressText(got, total)),
        get,
      );
      onStatus(item, t("writing"));
      await writeFile(root, file.path, bytes);
    }
    onStatus(item, t("written"), true);
  }
  for (const file of extra) await writeFile(root, file.path, file.bytes);
  await writeFile(root, CARD_RECORD, recordBytes(plan.manifest, plan.installed));
}

// ---- The page ----

function progressText(got, total) {
  return total ? `${t("downloading")} ${Math.round((100 * got) / total)} %` : t("downloading") + "…";
}

function element(tag, attributes = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(attributes)) {
    if (key === "class") node.className = value;
    else if (key in node) node[key] = value;
    else node.setAttribute(key, value);
  }
  node.append(...children);
  return node;
}

export async function start() {
  let refresh = () => {};
  setupLanguage(() => refresh());
  const pack = await (await fetch("sd-pack.json")).json();
  const known = (await (await fetch("roms.json")).json()).roms;
  /** The user's ROM files found so far, by set and file; the whole sets as card files. */
  const romFound = new Map();
  const romFiles = new Map();
  const list = document.getElementById("items");
  const rows = new Map();
  for (const item of pack.items) {
    const size = item.files.reduce((n, f) => n + f.size, 0);
    const box = element("input", { type: "checkbox", checked: item.default, id: `item-${item.id}` });
    const status = element("span", { class: "status" });
    const row = element(
      "li",
      {},
      box,
      element(
        "label",
        { htmlFor: box.id },
        element("strong", {}, item.title),
        element("span", { class: "detail" }, `${item.detail} · ${megabytes(size)}`),
      ),
      status,
    );
    list.append(row);
    rows.set(item.id, { item, box, status, row, size });
  }
  const chosen = () => [...rows.values()].filter((r) => r.box.checked);
  const toCard = document.getElementById("to-card");
  const toZip = document.getElementById("to-zip");
  const log = document.getElementById("sd-log");
  const romFetch = document.getElementById("rom-fetch");
  const romLink = document.getElementById("rom-link");
  const busy = (on) => {
    document.getElementById("language").disabled = on;
    romFetch.disabled = romLink.disabled = on;
    document.getElementById("rom-file").disabled = on;
    document.getElementById("rom-folder").disabled = on;
    toCard.disabled = on;
    toZip.disabled = on;
  };
  const say = (text, kind = "") => {
    log.textContent = text;
    log.className = kind;
  };

  if (!("showDirectoryPicker" in window)) {
    toCard.hidden = true;
    document.getElementById("no-card-access").hidden = false;
  }

  toCard.addEventListener("click", async () => {
    let root;
    try {
      root = await window.showDirectoryPicker({ id: "femtochess-sd", mode: "readwrite" });
    } catch {
      return; // the picker was closed
    }
    busy(true);
    try {
      // What the card already holds is brought up to date with the rest.
      const previous = await readCardRecord(root);
      const plan = fillPlan(pack, previous, chosen().map(({ item }) => item.id));
      await fillCard(root, plan, {
        extra: [...romFiles.values()],
        onStatus: (item, text, done) => {
          const status = rows.get(item.id)?.status;
          if (status) {
            status.textContent = text;
            if (done) status.className = "status done";
          } else {
            say(`${item.title}: ${text}`); // an item of the card's newer manifest, not listed here
          }
        },
      });
      say(t("ready"), "done");
    } catch (error) {
      say(`${t("stopped")} · ${error.message}`, "error");
    } finally {
      busy(false);
    }
  });

  toZip.addEventListener("click", async () => {
    busy(true);
    try {
      const entries = [];
      const plan = fillPlan(pack, null, chosen().map(({ item }) => item.id));
      for (const item of plan.items) {
        const { status } = rows.get(item.id);
        for (const file of item.files) {
          const bytes = await fetchFile(file, (got, total) => {
            status.textContent = progressText(got, total);
          });
          entries.push({ path: file.path, bytes });
        }
        status.textContent = t("zipped");
        status.className = "status done";
      }
      entries.push(...romFiles.values());
      // The card's record: unpacked over the card, it replaces the one there.
      entries.push({ path: CARD_RECORD, bytes: recordBytes(plan.manifest, plan.installed) });
      const url = URL.createObjectURL(new Blob([zip(entries)], { type: "application/zip" }));
      element("a", { href: url, download: "femtochess-sd.zip" }).click();
      setTimeout(() => URL.revokeObjectURL(url), 60_000);
      say(t("unzip"), "done");
    } catch (error) {
      say(`${t("stopped")} · ${error.message}`, "error");
    } finally {
      busy(false);
    }
  });

  // The user's ROMs: from a file, or a link when its site lets a page download it.
  const romLog = document.getElementById("rom-log");
  const romList = document.getElementById("roms-found");
  const lookFor = async (files) => {
    romLog.textContent = t("looking");
    romLog.className = "";
    try {
      const found = await scanFiles(files, known, (done, total) => {
        if (total > 1) romLog.textContent = `${t("looking")} ${done}/${total} ${t("files")}`;
      });
      for (const item of found) romFound.set(item.rom.sha256, item);
      const whole = romSets([...romFound.values()], known);
      romFiles.clear();
      for (const set of whole) romFiles.set(set.set, { path: set.path, bytes: set.bytes });
      // Each machine seen: ready, or which part of its set is missing.
      const seen = [...new Set(known.filter((k) => romFound.has(k.sha256)).map((k) => k.set))];
      romList.replaceChildren(
        ...seen.map((set) => {
          const files = known.filter((k) => k.set === set);
          const have = files.filter((k) => romFound.has(k.sha256)).length;
          return romFiles.has(set)
            ? element("li", {}, `✓ ${files[0].name}`)
            : element("li", { class: "missing" }, `${files[0].name} · ${have}/${files.length} ${t("files")}`);
        }),
      );
      const names = [...new Set(found.map((f) => f.rom.name))];
      romLog.textContent = found.length
        ? `${names.join(", ")}. ${t("found")}`
        : t("none");
      romLog.className = found.length ? "done" : "error";
    } catch (error) {
      romLog.textContent = `${t("readError")} · ${error.message}`;
      romLog.className = "error";
    }
  };
  for (const id of ["rom-file", "rom-folder"]) {
    document.getElementById(id).addEventListener("change", (event) => {
      const files = [...(event.target.files ?? [])];
      if (files.length) lookFor(files);
    });
  }
  const warning = document.getElementById("rom-warning");
  const transfer = document.getElementById("rom-transfer");
  const progress = document.getElementById("rom-progress");
  const cancel = document.getElementById("rom-cancel");
  const ipfsWarning = document.getElementById("ipfs-warning");
  const updateWarning = () => {
    const kind = sourceKind(romLink.value.trim());
    warning.hidden = kind !== "magnet";
    ipfsWarning.hidden = kind !== "ipfs";
    romFetch.textContent = kind === "magnet" ? t("via") + " P2P"
      : kind === "ipfs" ? t("via") + " IPFS" : t("fetch");
  };
  const shared = sharedMagnet(location.hash);
  if (shared) {
    romLink.value = shared;
    history.replaceState(null, "", location.pathname + location.search);
  }
  refresh = () => {
    updateWarning();
    for (const { item, size, row } of rows.values()) {
      const [title, detail] = describe(item);
      row.querySelector("strong").textContent = title;
      row.querySelector(".detail").textContent = detail + " · " + megabytes(size);
    }
    const versionLabel = document.getElementById("firmware-version");
    if (versionLabel.dataset.version) {
      versionLabel.textContent = t("version") + " " + versionLabel.dataset.version;
    }
  };
  refresh();
  romLink.addEventListener("input", updateWarning);
  romFetch.addEventListener("click", async () => {
    const link = romLink.value.trim();
    if (!link) return;
    const controller = new AbortController();
    const { signal } = controller;
    cancel.onclick = () => controller.abort();
    busy(true);
    romLog.className = "";
    try {
      transfer.hidden = false;
      progress.removeAttribute("value");
      romLog.textContent = sourceKind(link) === "magnet" ? t("peers") + "…" : t("downloading") + "…";
      const blob = await downloadSource(link, {
        signal,
        onProgress(got, total, speed, peers) {
          const parts = [megabytes(got), megabytes(speed) + "/s"];
          if (total) {
            progress.max = total;
            progress.value = got;
            parts[0] += " / " + megabytes(total);
            parts.unshift(Math.floor(100 * got / total) + "%");
          }
          if (peers !== undefined) parts.push(t("peers") + " " + peers);
          romLog.textContent = parts.join(" · ");
        },
      });
      signal.throwIfAborted();
      transfer.hidden = true;
      await lookFor([blob]);
    } catch (error) {
      romLog.textContent = signal.aborted ? t("cancelled")
        : document.documentElement.lang === "en" ? error.message
        : /2 GiB/.test(error.message) ? t("limit") : t("failed");
      romLog.className = signal.aborted ? "" : "error";
    } finally {
      transfer.hidden = true;
      cancel.onclick = null;
      busy(false);
    }
  });

  // The firmware: offered once it is built (tools/installer/build-firmware.sh).
  const manifest = await fetch("firmware/manifest.json").catch(() => null);
  if (manifest?.ok) {
    const version = (await manifest.json()).version;
    document.getElementById("firmware-version").dataset.version = version;
    refresh();
    document.getElementById("flash").hidden = false;
  } else {
    document.getElementById("no-firmware").hidden = false;
  }
}
