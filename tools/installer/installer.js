// FemtoChess's web installer: fills the SD card from sd-pack.json, each file downloaded from its
// own source and checked by SHA-256, written straight to the card (Chrome, Edge: the File System
// Access API) or into a ZIP to unpack onto it (other browsers). The firmware is flashed by ESP
// Web Tools (index.html). The functions below the UI part are plain and tested with Node
// (test.mjs).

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
    throw new Error(`${file.path}: not the expected file (${bytes.length} bytes, SHA-256 ${sum.slice(0, 12)}…)`);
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

// ---- The page ----

function megabytes(bytes) {
  return `${(bytes / 1e6).toFixed(bytes < 1e6 ? 2 : 1)} MB`;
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
  const pack = await (await fetch("sd-pack.json")).json();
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
    rows.set(item.id, { item, box, status });
  }
  const chosen = () => [...rows.values()].filter((r) => r.box.checked);
  const toCard = document.getElementById("to-card");
  const toZip = document.getElementById("to-zip");
  const log = document.getElementById("sd-log");
  const busy = (on) => {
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
      for (const { item, status } of chosen()) {
        for (const file of item.files) {
          status.textContent = "checking the card…";
          if (await alreadyThere(root, file)) continue;
          const bytes = await fetchFile(file, (got, total) => {
            status.textContent = total ? `downloading ${Math.round((100 * got) / total)} %` : "downloading…";
          });
          status.textContent = "writing…";
          await writeFile(root, file.path, bytes);
        }
        status.textContent = "✓ on the card";
        status.className = "status done";
      }
      say("The card is ready. Eject it, then put it in FemtoChess.", "done");
    } catch (error) {
      say(`Stopped: ${error.message}`, "error");
    } finally {
      busy(false);
    }
  });

  toZip.addEventListener("click", async () => {
    busy(true);
    try {
      const entries = [];
      for (const { item, status } of chosen()) {
        for (const file of item.files) {
          const bytes = await fetchFile(file, (got, total) => {
            status.textContent = total ? `downloading ${Math.round((100 * got) / total)} %` : "downloading…";
          });
          entries.push({ path: file.path, bytes });
        }
        status.textContent = "✓ in the ZIP";
        status.className = "status done";
      }
      const url = URL.createObjectURL(new Blob([zip(entries)], { type: "application/zip" }));
      element("a", { href: url, download: "femtochess-sd.zip" }).click();
      setTimeout(() => URL.revokeObjectURL(url), 60_000);
      say("Unpack femtochess-sd.zip at the root of the card (FAT32).", "done");
    } catch (error) {
      say(`Stopped: ${error.message}`, "error");
    } finally {
      busy(false);
    }
  });

  // The firmware: offered once it is built (tools/installer/build-firmware.sh).
  const manifest = await fetch("firmware/manifest.json").catch(() => null);
  if (manifest?.ok) {
    const version = (await manifest.json()).version;
    document.getElementById("firmware-version").textContent = `Version ${version}.`;
    document.getElementById("flash").hidden = false;
  } else {
    document.getElementById("no-firmware").hidden = false;
  }
}
