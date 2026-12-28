// Shared by the HTTPS installer and the local, offline web interface.
import { chessMachineImages, diskCrc, diskSize } from "./chessmachine.js";

/** SHA-256 of bytes, in hex. */
export async function sha256Hex(bytes) {
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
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
export function crc32(bytes, previous = 0) {
  let c = previous ^ 0xffffffff;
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
  if (start + size > r.size - tailSize + end || size > 16 << 20) return [];
  const directory = await r.read(start, size);
  const entries = [];
  let at = 0;
  for (let i = 0; i < count && at + 46 <= directory.length; i++) {
    if (u32(directory, at) !== 0x02014b50) break;
    const nameLength = u16(directory, at + 28);
    const next = at + 46 + nameLength + u16(directory, at + 30) + u16(directory, at + 32);
    if (next > directory.length) return [];
    entries.push({
      name: new TextDecoder().decode(directory.subarray(at + 46, at + 46 + nameLength)),
      method: u16(directory, at + 10),
      crc: u32(directory, at + 16),
      packed: u32(directory, at + 20),
      size: u32(directory, at + 24),
      local: u32(directory, at + 42),
    });
    at = next;
  }
  return entries;
}

/** A bounded view into the parent, including for a stored ZIP inside another ZIP. */
async function payload(r, entry) {
  if (entry.local + 30 > r.size) return null;
  const header = await r.read(entry.local, 30);
  if (header.length !== 30 || u32(header, 0) !== 0x04034b50 || u16(header, 8) !== entry.method) return null;
  const data = entry.local + 30 + u16(header, 26) + u16(header, 28);
  if (data + entry.packed > r.size) return null;
  if (entry.method === 0 && entry.packed !== entry.size) return null;
  return {
    size: entry.packed,
    read: (at, n) => r.read(data + at, Math.max(0, Math.min(n, entry.packed - at))),
  };
}

async function storedArchive(r, entry) {
  const view = await payload(r, entry);
  if (!view) return null;
  let crc = 0;
  const chunk = 256 * 1024;
  for (let at = 0; at < view.size; at += chunk) {
    const bytes = await view.read(at, chunk);
    if (bytes.length !== Math.min(chunk, view.size - at)) return null;
    crc = crc32(bytes, crc);
  }
  return crc === entry.crc ? view : null;
}

/** An entry's bytes, unpacked and checked against its CRC-32; null if that fails. */
async function unpackEntry(r, entry) {
  const view = await payload(r, entry);
  if (!view || entry.packed > entry.size * 2 + 65536) return null;
  const packed = await view.read(0, view.size);
  if (packed.length !== view.size) return null;
  let bytes;
  if (entry.method === 0) {
    bytes = packed;
  } else if (entry.method === 8) {
    const stream = new Blob([packed]).stream().pipeThrough(new DecompressionStream("deflate-raw"));
    const chunks = stream.getReader();
    try {
      bytes = new Uint8Array(entry.size);
      let written = 0;
      for (;;) {
        const { done, value } = await chunks.read();
        if (done) break;
        if (value.length > bytes.length - written) {
          await chunks.cancel();
          return null;
        }
        bytes.set(value, written);
        written += value.length;
      }
      if (written !== entry.size) return null;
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
export async function scanRoms(source, known, depth = 4, digest = sha256Hex) {
  const found = new Map();
  const floppy = known.some((k) => k.set === "chessm31");
  const add = async (bytes) => {
    const candidates = known.filter((k) => k.size === bytes.length);
    if (!candidates.length) return false;
    const sum = await digest(bytes);
    const rom = candidates.find((k) => k.sha256 === sum);
    if (rom && !found.has(rom.sha256)) found.set(rom.sha256, { rom, bytes });
    return !!rom;
  };
  const addDisk = async (bytes) => {
    const images = await chessMachineImages(bytes, digest);
    for (const image of images) await add(image);
    return images.length > 0;
  };
  const look = async (r, depth) => {
    if (floppy && r.size === diskSize) {
      if (await addDisk(await r.read(0, r.size))) return;
    }
    if (known.some((k) => k.size === r.size)) {
      if (await add(await r.read(0, r.size))) return;
    }
    if (depth === 0) return;
    for (const entry of await zipEntries(r)) {
      if (entry.name.toLowerCase().endsWith(".zip") && entry.method === 0) {
        const inner = await storedArchive(r, entry);
        if (inner) await look(inner, depth - 1);
      } else if (entry.name.toLowerCase().endsWith(".zip") && entry.size <= 64 << 20) {
        const inner = await unpackEntry(r, entry);
        if (inner) await look(reader(inner), depth - 1);
      } else if (floppy && entry.size === diskSize && entry.crc === diskCrc) {
        const disk = await unpackEntry(r, entry);
        if (disk) await addDisk(disk);
      } else if (known.some((k) => k.size === entry.size && parseInt(k.crc32, 16) === entry.crc)) {
        const bytes = await unpackEntry(r, entry);
        if (bytes) await add(bytes);
      }
    }
  };
  await look(reader(source), depth);
  return [...found.values()];
}

/** The ROMs of `known` found in files: those of a folder (a download, an emulator's ROMs), of
 * which only ROM-sized files and zips are searched, or the one file chosen or downloaded; each
 * as scanRoms does, one copy each. `onProgress(done, total)` follows the search. */
export async function scanFiles(files, known, onProgress = () => {}, digest = sha256Hex) {
  const worth =
    files.length === 1
      ? files
      : files.filter((f) => f.size === diskSize || known.some((k) => k.size === f.size) || /\.zip$/i.test(f.name ?? ""));
  const found = new Map();
  const contents = new Set(known.map((k) => k.sha256)).size;
  for (const [i, file] of worth.entries()) {
    if (found.size === contents) break;
    onProgress(i, worth.length);
    let items = [];
    try {
      items = await scanRoms(file, known, 4, digest);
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

/** Inverse of zip() for the companion's backups. Check the directory and all
 * allocation limits before reading any payload. A backup only uses stored
 * entries, so no decompressor or nested archive is involved. */
export async function readStoredZip(source, { maxBytes, maxFiles }) {
  const r = reader(source);
  if (r.size > maxBytes || r.size < 22) throw Error("ZIP size");
  const end = await r.read(r.size - 22, 22);
  const count = u16(end, 10);
  if (u32(end, 0) !== 0x06054b50 || u16(end, 20) !== 0 ||
      !count || count > maxFiles || u16(end, 8) !== count ||
      u32(end, 12) + u32(end, 16) !== r.size - 22) throw Error("ZIP directory");
  const entries = await zipEntries(r);
  if (entries.length !== count) throw Error("ZIP entries");
  let total = 0;
  const files = new Map();
  for (const entry of entries) {
    total += entry.size;
    if (entry.method !== 0 || entry.size !== entry.packed || total > maxBytes ||
        files.has(entry.name)) throw Error("ZIP entry");
    const bytes = await unpackEntry(r, entry);
    if (!bytes) throw Error("ZIP checksum");
    files.set(entry.name, bytes);
  }
  return files;
}
