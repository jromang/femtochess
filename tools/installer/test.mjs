// The installer's plain functions, with Node: `node --test tools/installer/test.mjs`.
// With network access (`FEMTOCHESS_ONLINE=1`), also downloads the pack's small files and checks
// them against sd-pack.json.

import { EventEmitter } from "node:events";
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import {
  CARD_RECORD,
  cardRecord,
  compareVersions,
  crc32,
  fetchFile,
  fillCard,
  fillPlan,
  joinTsv,
  newestManifest,
  parseCardRecord,
  readCardRecord,
  recordBytes,
  romSets,
  scanFiles,
  scanRoms,
  sha256Hex,
  zip,
} from "./installer.js";
import { downloadSource, sourceKind } from "./sources.js";
import { browserMagnet, downloadMagnet, sharedMagnet } from "./webtorrent.js";
import { deflateRawSync } from "node:zlib";
import "./integrity.test.mjs";
import "./chessmachine.test.mjs";

const bytes = (text) => new TextEncoder().encode(text);

test("checksums", async () => {
  assert.equal(crc32(bytes("123456789")), 0xcbf43926);
  assert.equal(
    await sha256Hex(bytes("abc")),
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
  );
});

test("joins the opening lists under one header", () => {
  const out = new TextDecoder().decode(
    joinTsv(["eco\tname\tpgn\nA00\tAmar\t1. Nh3\n", "eco\tname\tpgn\nB00\tOwen\t1. e4 b6\n"]),
  );
  assert.equal(out, "eco\tname\tpgn\nA00\tAmar\t1. Nh3\nB00\tOwen\t1. e4 b6\n");
});

test("writes a ZIP that unzips", () => {
  const archive = zip([
    { path: "voices/en-m.json", bytes: bytes('{"version":1}') },
    { path: "books/openings.tsv", bytes: bytes("eco\tname\tpgn\n") },
  ]);
  const dir = mkdtempSync(join(tmpdir(), "femtochess-zip-"));
  const file = join(dir, "pack.zip");
  writeFileSync(file, archive);
  const listing = execFileSync("python3", [
    "-I",
    "-c",
    "import sys, zipfile; z = zipfile.ZipFile(sys.argv[1]); assert z.testzip() is None; " +
      "print(*(f'{i.filename}={z.read(i).decode()}' for i in z.infolist()), sep='|')",
    file,
  ]).toString();
  assert.equal(listing.slice(0, -1), 'voices/en-m.json={"version":1}|books/openings.tsv=eco\tname\tpgn\n');
});

test("refuses a file that is not the expected one", async () => {
  const file = { path: "x", url: "u", size: 3, sha256: "0".repeat(64) };
  await assert.rejects(fetchFile(file, () => {}, async () => bytes("abc")), /not the expected file/);
});

test("the pack's small files are as pinned", { skip: !process.env.FEMTOCHESS_ONLINE }, async () => {
  const pack = JSON.parse(readFileSync(new URL("./sd-pack.json", import.meta.url)));
  for (const item of pack.items) {
    for (const file of item.files) {
      if (file.size > 1_000_000) continue;
      await fetchFile(file);
    }
  }
});

/** The pack's item `id`. */
function packItem(id) {
  const pack = JSON.parse(readFileSync(new URL("./sd-pack.json", import.meta.url)));
  return pack.items.find((item) => item.id === id);
}

test("Maia in int8 by default, the board's; in f32 to choose", () => {
  const int8 = packItem("maia3-5m-int8");
  assert.equal(int8.default, true);
  assert.deepEqual(
    int8.files.map((f) => f.path),
    ["engines/maia3/maia3-5m-int8.safetensors"],
  );
  const f32 = packItem("maia3-5m");
  assert.equal(f32.default, false);
  assert.deepEqual(f32.files.map((f) => f.path), ["engines/maia3/maia3-5m.safetensors"]);
});

test("Maia's int8 file is as pinned", { skip: !process.env.FEMTOCHESS_ONLINE }, async () => {
  for (const file of packItem("maia3-5m-int8").files) await fetchFile(file);
});

test("Gaia's network by default, where crates/gaia looks for it", () => {
  const gaia = packItem("gaia");
  assert.equal(gaia.default, true);
  const source = readFileSync(new URL("../../crates/gaia/src/lib.rs", import.meta.url), "utf8");
  const network = /pub const NETWORK: &str = "([^"]+)";/.exec(source)?.[1];
  assert.deepEqual(gaia.files.map((f) => f.path), [network]);
});

test("Gaia's network is as pinned", { skip: !process.env.FEMTOCHESS_ONLINE }, async () => {
  for (const file of packItem("gaia").files) await fetchFile(file);
});

/** A zip whose files are deflated, as most archives are. */
function deflatedZip(files) {
  const encoder = new TextEncoder();
  const parts = [];
  const central = [];
  let offset = 0;
  for (const { path, bytes } of files) {
    const name = encoder.encode(path);
    const packed = deflateRawSync(bytes);
    const header = new DataView(new ArrayBuffer(26));
    header.setUint16(0, 20, true);
    header.setUint16(4, 8, true);
    header.setUint32(10, crc32(bytes), true);
    header.setUint32(14, packed.length, true);
    header.setUint32(18, bytes.length, true);
    header.setUint16(22, name.length, true);
    const local = new Uint8Array(30);
    new DataView(local.buffer).setUint32(0, 0x04034b50, true);
    local.set(new Uint8Array(header.buffer), 4);
    const entry = new Uint8Array(46);
    const view = new DataView(entry.buffer);
    view.setUint32(0, 0x02014b50, true);
    view.setUint16(4, 20, true);
    entry.set(new Uint8Array(header.buffer), 6);
    view.setUint32(42, offset, true);
    parts.push(local, name, packed);
    central.push(entry, name);
    offset += local.length + name.length + packed.length;
  }
  const size = central.reduce((n, p) => n + p.length, 0);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, files.length, true);
  end.setUint16(10, files.length, true);
  end.setUint32(12, size, true);
  end.setUint32(16, offset, true);
  return new Uint8Array(Buffer.concat([...parts, ...central, new Uint8Array(end.buffer)]));
}

test("finds known ROMs in zips within zips, by their SHA-256", async () => {
  const rom = new Uint8Array(32768).map((_, i) => (i * 13) % 251);
  const known = [
    { set: "fake", name: "Fake 1999", file: "fake.bin", size: rom.length,
      crc32: crc32(rom).toString(16).padStart(8, "0"), sha256: await sha256Hex(rom) },
  ];
  const set = deflatedZip([{ path: "renamed.rom", bytes: rom }, { path: "x.bin", bytes: new Uint8Array(32768) }]);
  const collection = zip([{ path: "emu/roms/fake.zip", bytes: set }]);
  const outer = deflatedZip([{ path: "pack/collection.zip", bytes: collection }]);
  const found = await scanRoms(new Blob([outer]), known);
  assert.equal(found.length, 1);
  assert.deepEqual(found[0].bytes, rom);
  const [file] = romSets(found, known);
  assert.equal(file.path, "engines/retro/fake.zip");
  assert.equal((await scanRoms(file.bytes, known)).length, 1, "the card's set holds it");
  // Same size and CRC but another SHA-256 in the table: refused.
  const liar = [{ ...known[0], sha256: "0".repeat(64) }];
  assert.equal((await scanRoms(new Blob([outer]), liar)).length, 0);
});

test("a stored inner archive is checked and scanned in slices on a phone", async () => {
  const rom = bytes("synthetic chip");
  const known = [{ size: rom.length, crc32: crc32(rom).toString(16), sha256: await sha256Hex(rom) }];
  const inner = zip([
    { path: "unrelated.dat", bytes: new Uint8Array(3 * 1024 * 1024) },
    { path: "part.bin", bytes: rom },
  ]);
  const archive = zip([{ path: "machine.zip", bytes: inner }]);
  let largest = 0;
  class PhoneFile extends Blob {
    slice(start, end) {
      const part = super.slice(start, end);
      largest = Math.max(largest, part.size);
      return part;
    }
  }
  const [found] = await scanRoms(new PhoneFile([archive]), known);
  assert.deepEqual(found.bytes, rom);
  assert.ok(largest <= 256 * 1024, `largest read: ${largest}`);
  // Damage a byte outside the chip. Its own hash still matches, the containing ZIP's CRC does not.
  archive[100] ^= 1;
  assert.deepEqual(await scanRoms(new Blob([archive]), known), []);
});

const hash = "ab".repeat(20);
const tracker = encodeURIComponent("wss://tracker.example.org/announce");
const magnet = `magnet:?xt=urn:btih:${hash}&tr=${tracker}`;

test("shared magnets keep only the v1 hash and WebSocket trackers", () => {
  const link = magnet + "&tr=udp://example.org&xs=https://example.org&ws=https://example.org";
  assert.equal(sharedMagnet("#magnet=" + encodeURIComponent(link)), link);
  assert.equal(sharedMagnet("#magnet=https://example.org"), "");
  assert.equal(browserMagnet(link), magnet);
  assert.equal(browserMagnet(magnet.replace(hash, "A".repeat(32))), magnet.replace(hash, "A".repeat(32)));
  assert.throws(() => browserMagnet(magnet.replace(hash, "short")), /v1/);
  assert.throws(() => browserMagnet(magnet.replace(tracker, "udp://tracker.example.org")), /wss/);
});

function mockTorrent(archive, overrides = {}) {
  const state = { selected: false, destroyed: false };
  const file = {
    name: "test.zip",
    select() {
      state.selected = true;
      torrent.emit("download", archive.size);
      torrent.emit("done");
    },
    stream: () => archive.stream(),
  };
  const torrent = Object.assign(new EventEmitter(), {
    files: [file], length: archive.size, downloaded: 0, downloadSpeed: 0, numPeers: 1,
  }, overrides);
  class Client extends EventEmitter {
    static WEBRTC_SUPPORT = true;
    add(link, options) {
      assert.equal(link, magnet);
      assert.ok(options.deselect && options.destroyStoreOnDestroy);
      queueMicrotask(() => torrent.emit("metadata"));
      return torrent;
    }
    destroy() {
      state.destroyed = true;
    }
  }
  return { state, load: async () => Client };
}

const cid = "QmT78zSuBmuS4z925WZfrqQ1qHaJ56DQaTfyMUF7F8ff5o";

test("local ZIP, HTTPS, magnet and Helia imports produce the same verified card set", async () => {
  const rom = bytes("Synthetic vintage program");
  const known = [{ set: "fake", name: "Fake", file: "fake.bin", size: rom.length,
    crc32: crc32(rom).toString(16).padStart(8, "0"), sha256: await sha256Hex(rom) }];
  const archive = new Blob([zip([{ path: "rom.bin", bytes: rom }])]);
  const { state, load } = mockTorrent(archive);
  const remote = await downloadSource(magnet, { load });
  assert.ok(state.selected && state.destroyed);
  const sets = async (blob) => romSets(await scanFiles([blob], known), known);
  const local = await sets(archive);
  assert.equal(local.length, 1);
  assert.deepEqual(await sets(remote), local);
  let progress;
  const http = await downloadSource("https://example.org/test.zip", {
    fetch: async () => new Response(archive),
    onProgress: (got, total) => { progress = [got, total]; },
  });
  assert.deepEqual(progress, [archive.size, 0]);
  assert.deepEqual(await sets(http), local);

  let stopped = false;
  const verified = async (url) => {
    assert.equal(url, "ipfs://" + cid + "/test.zip");
    return new Response(archive, { headers: { "content-length": String(archive.size) } });
  };
  verified.stop = () => { stopped = true; };
  const ipfs = await downloadSource("/ipfs/" + cid + "/test.zip", {
    load: async () => ({
      createVerifiedFetch(config) {
        assert.ok(config.gateways.length > 1 && config.gateways.every(g => g.startsWith("https://")));
        assert.deepEqual(config.routers, []);
        assert.deepEqual(config.libp2pConfig.transports, []);
        return verified;
      },
    }),
    onProgress: (got, total) => { progress = [got, total]; },
  });
  assert.ok(stopped);
  assert.deepEqual(progress, [archive.size, archive.size]);
  assert.deepEqual(await sets(ipfs), local);
});

test("only immutable IPFS references reach Helia and failed downloads close it", async () => {
  assert.equal(sourceKind(cid), "ipfs");
  assert.equal(sourceKind("bafkreihpqkzyapnhdsimbvp22sctr2l7ror7g2v3yz7gn63xcyqtyqhcbe"), "ipfs");
  for (const link of ["ipfs://example.org", "ipfs://" + cid + "?format=raw", "file:///test.zip"]) {
    await assert.rejects(downloadSource(link), /Enter/);
  }
  let stopped = false;
  const verified = async () => { throw new Error("Bad block"); };
  verified.stop = () => { stopped = true; };
  await assert.rejects(downloadSource(cid, {
    load: async () => ({ createVerifiedFetch: () => verified }),
  }), /verify/);
  assert.ok(stopped);
});

test("remote streams reject oversized and cancelled transfers", async () => {
  const url = "https://example.org/test.zip";
  await assert.rejects(downloadSource(url, {
    fetch: async () => new Response("x", { headers: { "content-length": String(2 ** 31 + 1) } }),
  }), /2 GiB/);
  const controller = new AbortController();
  await assert.rejects(downloadSource(url, {
    signal: controller.signal,
    fetch: async () => new Response(new ReadableStream({
      start(stream) { stream.enqueue(bytes("partial")); },
    })),
    onProgress: () => controller.abort(),
  }), { name: "AbortError" });
});

test("unsuitable torrents are rejected before selecting pieces", async () => {
  for (const overrides of [
    { files: [{ name: "a.zip" }, { name: "b.zip" }] },
    { files: [{ name: "a.bin" }] },
    { length: 0 },
    { length: 2 ** 31 + 1 },
  ]) {
    const { state, load } = mockTorrent(new Blob(["zip"]), overrides);
    await assert.rejects(downloadMagnet(magnet, { load }), /ZIP/);
    assert.ok(state.destroyed && !state.selected);
  }
});

test("a stalled or cancelled download closes its client", async () => {
  for (const cancel of [true, false]) {
    const controller = new AbortController();
    const file = { name: "test.zip", select() { if (cancel) controller.abort(); } };
    const { state, load } = mockTorrent(new Blob(["zip"]), { files: [file] });
    await assert.rejects(downloadMagnet(magnet, { load, idleMs: 10, signal: controller.signal }),
      cancel ? { name: "AbortError" } : /No progress/);
    assert.ok(state.destroyed);
  }
});

test("the ROM table lists the machines, each set's files together", () => {
  const table = JSON.parse(readFileSync(new URL("./roms.json", import.meta.url)));
  const sets = table.roms.map((r) => r.set);
  const runs = sets.filter((set, i) => i === 0 || sets[i - 1] !== set);
  assert.equal(new Set(runs).size, runs.length, "a set's files follow one another");
  for (const set of ["rebel5", "supercon", "fexcelp", "amsterd", "arbv2", "gms40", "y532xl",
    "strong", "csss", "hmss", "fscc6", "cac", "compan3", "tmate",
    "boris25", "centurion", "ch3008", "chess", "chess2", "chessac", "cougar",
    "diamond", "diamond2", "egrandmas", "emerclp", "excal", "excaltm", "gk2000",
    "gk2000a", "gk2100", "igor", "ivant", "ivanto", "kblitz", "kblitza",
    "kblitzx", "kblitzxa", "kchal", "kchala", "master", "mm6", "morphy",
    "obsidian", "prisma", "regency", "sandy", "sapphire", "sapphire2", "schachak",
    "cpchess2", "pchess", "electrio", "mk12", "pmicrodx",
    "granada", "sjunior", "sroyal", "supra",
    "risc2500", "risc2500a", "montreux", "tascr30", "tascr30a", "tascr30b", "tascr30g", "mrisc", "mrisca", "mrisc2",
    "osa_maestroa", "osa_maestroa2", "osa_maestrob1", "osa_maestrob2", "osa_maestrob3",
    "osa_maestroc1", "osa_maestroc2", "osa_maestroc3", "osa_maestro", "osa_maestrodp",
    "osa_maestrodpp", "osa_analyst", "osa_analystb", "osa_bforce", "osa_sparc", "osa_sparc512a", "concams8",
    "milano10", "milanoa10", "nshort10", "nshort20", "coronax", "tkingx", "cncchess2x", "cc1x", "berl16_oc", "berl16a_oc",
    "port32_oc", "port32a_oc", "port32b_oc", "lyon32_oc", "van32_oc", "lond32_oc",
    "fcc20", "fcc36", "fcc10", "fcc15",
    "hg170", "hg240", "hg440", "hg550", "l", "l16", "kso", "ksoa", "egr", "egra",
    "egr2", "egr2a", "cb9", "cb16", "cb16a", "dvc", "eoa", "eob", "eoc", "eod", "eoe",
    "pm10", "pm11", "college", "cbo",
    "scpchess", "sdiamond", "ssapphire", "scpchessa", "slegend", "steinitz", "tatrain", "tatraina", "zircon2"]) {
    assert.ok(runs.includes(set), set);
  }
  for (const rom of table.roms) {
    assert.match(rom.sha256, /^[0-9a-f]{64}$/);
    assert.match(rom.crc32, /^[0-9a-f]{8}$/);
  }
});

test("original and modified programs with identical chip names install separately", () => {
  const { roms } = JSON.parse(readFileSync(new URL("./roms.json", import.meta.url)));
  for (const [set, variant] of [
    ["cncchess2", "cncchess2x"], ["cc1", "cc1x"],
    ["alm32", "alm32_oc"], ["alm32", "alm32_oc_alt"], ["alm32_oc", "alm32_oc_alt"],
    ["port32", "port32_oc"], ["port32a", "port32a_oc"], ["port32b", "port32b_oc"],
    ["lyon32", "lyon32_oc"], ["van32", "van32_oc"], ["lond32", "lond32_oc"],
  ]) {
    const known = roms.filter((r) => r.set === set || r.set === variant);
    const original = known.find((r) => r.set === set);
    const modified = known.find((r) => r.set === variant);
    assert.equal(original.file, modified.file);
    assert.notEqual(original.sha256, modified.sha256);
    const complete = (...chips) => romSets(
      chips.map((rom) => ({ rom, bytes: Uint8Array.of(1) })), known,
    ).map((archive) => archive.set);
    assert.deepEqual(complete(original), [set]);
    assert.deepEqual(complete(modified), [variant]);
    assert.deepEqual(complete(original, modified), [set, variant]);
  }
});

test("the Elite V2 and V3 chip pairs install under their 2265 archive names", () => {
  const { roms } = JSON.parse(readFileSync(new URL("./roms.json", import.meta.url)));
  for (const [set, pair] of [
    ["feagv4b", ["70f66709", "bd9258ac"]],
    ["feagv4a", ["f9c7bada", "04f97b22"]],
  ]) {
    const chips = roms.filter((rom) => pair.includes(rom.crc32));
    assert.deepEqual(chips.map((rom) => rom.crc32), pair);
    const found = chips.map((rom) => ({ rom, bytes: Uint8Array.of(1) }));
    assert.deepEqual(romSets(found, roms).map((archive) => archive.set), [set]);
    assert.deepEqual(romSets(found.slice(0, 1), roms), []);
  }
});

test("the Genius programs install once each for both clock speeds", () => {
  const { roms } = JSON.parse(readFileSync(new URL("./roms.json", import.meta.url)));
  const known = roms.filter((rom) => rom.set.startsWith("gen32"));
  const sets = ["gen32", "gen32a", "gen32l"];
  assert.deepEqual(known.map((rom) => rom.set).sort(), sets);
  const installed = romSets(
    known.map((rom) => ({ rom, bytes: Uint8Array.of(1) })), known,
  );
  assert.deepEqual(installed.map((archive) => archive.set).sort(), sets);
});

test("the two 24 MHz Berlin revisions share only the even chip", () => {
  const { roms } = JSON.parse(readFileSync(new URL("./roms.json", import.meta.url)));
  const known = roms.filter((r) => ["berl16", "berl16a", "berl16_oc", "berl16a_oc"].includes(r.set));
  const [even, odd] = known.filter((r) => r.set === "berl16_oc");
  const [otherEven, otherOdd] = known.filter((r) => r.set === "berl16a_oc");
  const complete = (...chips) => romSets(
    chips.map((rom) => ({ rom, bytes: Uint8Array.of(1) })), known,
  ).map((archive) => archive.set);
  assert.equal(even.sha256, otherEven.sha256);
  assert.deepEqual(complete(even, odd), ["berl16_oc"]);
  assert.deepEqual(complete(even, otherOdd), ["berl16a_oc"]);
  assert.deepEqual(complete(even, odd, otherOdd), ["berl16_oc", "berl16a_oc"]);
  for (const original of ["berl16", "berl16a"]) {
    const [oldEven, oldOdd] = known.filter((r) => r.set === original);
    assert.deepEqual(complete(oldEven, odd, otherOdd), []);
    assert.deepEqual(complete(even, oldOdd), []);
  }
});

test("the Saitek D++ variants need their own first chip and share the second", () => {
  const { roms } = JSON.parse(readFileSync(new URL("./roms.json", import.meta.url)));
  for (const original of ["corona", "tking"]) {
    const modified = original + "x";
    const known = roms.filter((r) => r.set === original || r.set === modified);
    const [first, shared] = known.filter((r) => r.set === original);
    const [replacement] = known.filter((r) => r.set === modified);
    const complete = (...chips) => romSets(
      chips.map((rom) => ({ rom, bytes: Uint8Array.of(1) })), known,
    ).map((set) => set.set);
    assert.deepEqual(complete(first, replacement), []);
    assert.deepEqual(complete(first, shared), [original]);
    assert.deepEqual(complete(replacement, shared), [modified]);
    assert.deepEqual(complete(first, replacement, shared), [original, modified]);
  }
});

test("finds known ROMs in a folder's files, skipping the others", async () => {
  const rom = new Uint8Array(32768).map((_, i) => (i * 7) % 253);
  const known = [
    { set: "fake", name: "Fake 1999", file: "fake.bin", size: rom.length,
      crc32: crc32(rom).toString(16).padStart(8, "0"), sha256: await sha256Hex(rom) },
  ];
  const set = deflatedZip([{ path: "fake.bin", bytes: rom }]);
  const steps = [];
  const files = [
    new File(["hello"], "readme.txt"),
    new File([new Uint8Array(1000)], "other.bin"),
    new File([new Uint8Array([1, 2, 3])], "damaged.zip"),
    new File([set], "fake.zip"),
    new File([rom], "renamed.rom"),
  ];
  const found = await scanFiles(files, known, (done, total) => steps.push([done, total]));
  assert.equal(found.length, 1);
  assert.deepEqual(found[0].bytes, rom);
  assert.deepEqual(steps.at(-1), [3, 3], "the zips and the ROM-sized file, not the others");
  // One file chosen: searched whatever its name.
  assert.equal((await scanFiles([new File([set], "download")], known)).length, 1);
});

test("a set of two files goes on the card whole, in the machine's order", async () => {
  const low = new Uint8Array(32768).fill(0x11);
  const high = new Uint8Array(32768).fill(0x22);
  const row = async (file, bytes) => ({
    set: "two", name: "Two 1984", file, size: bytes.length,
    crc32: crc32(bytes).toString(16).padStart(8, "0"), sha256: await sha256Hex(bytes),
  });
  const known = [await row("low", low), await row("high", high)];
  const half = await scanFiles([new File([zip([{ path: "low", bytes: low }])], "half.zip")], known);
  assert.equal(half.length, 1);
  assert.deepEqual(romSets(half, known), [], "half a set");
  const both = await scanFiles([
    new File([zip([{ path: "high", bytes: high }])], "b.zip"),
    new File([zip([{ path: "low", bytes: low }])], "a.zip"),
  ], known);
  const [set] = romSets(both, known);
  assert.equal(set.path, "engines/retro/two.zip");
  const again = await scanRoms(set.bytes, known);
  assert.deepEqual(again.map((f) => f.rom.file), ["low", "high"]);
});


// ---- The card's record ----

test("compares versions as semver.org does", () => {
  const ordered = [
    "0.1.0", "0.2.0-alpha", "0.2.0-alpha.1", "0.2.0-alpha.beta", "0.2.0-beta.2", "0.2.0-beta.11",
    "0.2.0-rc.1", "0.2.0", "0.2.1", "0.10.0", "1.0.0",
  ];
  for (let i = 1; i < ordered.length; i++) {
    assert.ok(compareVersions(ordered[i - 1], ordered[i]) < 0, `${ordered[i - 1]} < ${ordered[i]}`);
    assert.ok(compareVersions(ordered[i], ordered[i - 1]) > 0);
  }
  assert.equal(compareVersions("0.2.0+a", "0.2.0+b"), 0, "build metadata does not count");
  assert.throws(() => compareVersions("0.2", "0.2.0"));
  assert.throws(() => compareVersions("v0.2.0", "0.2.0"));
});

test("keeps the newer manifest: a release's over none", () => {
  const first = { version: 1, items: [] };
  const again = { version: 1, items: [], comment: "again" };
  const older = { schema: 2, release: "0.2.0", items: [] };
  const newer = { schema: 2, release: "0.10.0", items: [] };
  assert.equal(newestManifest(first, again), first, "as new: the first");
  assert.equal(newestManifest(first, older), older);
  assert.equal(newestManifest(older, first), older);
  assert.equal(newestManifest(older, newer), newer);
  assert.equal(newestManifest(newer, older), newer);
});

test("today's pack as the card's record", () => {
  const pack = JSON.parse(readFileSync(new URL("./sd-pack.json", import.meta.url)));
  const defaults = pack.items.filter((item) => item.default).map((item) => item.id);
  const text = new TextDecoder().decode(recordBytes(pack, [...defaults].reverse()));
  const record = JSON.parse(text);
  assert.equal(record.version, 1);
  assert.deepEqual(record.items, pack.items, "the manifest as it is");
  assert.deepEqual(record.installed, defaults, "in the manifest's order");
  assert.ok(text.endsWith("]\n}\n"));
  const read = parseCardRecord(text);
  assert.deepEqual(read.installed, defaults);
  assert.deepEqual(read.manifest, pack, "the manifest without its record's field");
  assert.deepEqual(cardRecord(record, ["books", "nowhere"]).installed, ["books"], "the manifest's ids only");
});

test("a record that is not one counts as none", () => {
  assert.equal(parseCardRecord("{"), null);
  assert.equal(parseCardRecord('{"items": 3}'), null);
  assert.equal(parseCardRecord("[]"), null);
  assert.deepEqual(parseCardRecord('{"version": 1, "items": [], "installed": [1, "a"]}').installed, ["a"]);
});

/** A card in memory, as the File System Access API shows a folder: its files by path, and the
 * paths in the order they were written. */
function memoryCard(files = new Map()) {
  const written = [];
  const folder = (prefix) => ({
    async getDirectoryHandle(name, { create = false } = {}) {
      const path = `${prefix}${name}/`;
      if (!create && ![...files.keys()].some((p) => p.startsWith(path))) {
        throw new DOMException(path, "NotFoundError");
      }
      return folder(path);
    },
    async getFileHandle(name, { create = false } = {}) {
      const path = `${prefix}${name}`;
      if (!create && !files.has(path)) throw new DOMException(path, "NotFoundError");
      return {
        getFile: async () => new Blob([files.get(path) ?? new Uint8Array()]),
        createWritable: async () => ({
          write: async (data) => {
            files.set(path, new Uint8Array(data));
            written.push(path);
          },
          close: async () => {},
        }),
      };
    },
  });
  return { root: folder(""), files, written };
}

/** A manifest of `items` ({ id: { path: content } }): a release's, or schema 1's without one. Each
 * file's URL carries its content, which `get` gives back. */
async function packOf(release, items) {
  const pack = release ? { schema: 2, release, items: [] } : { version: 1, items: [] };
  for (const [id, files] of Object.entries(items)) {
    const list = [];
    for (const [path, content] of Object.entries(files)) {
      list.push({ path, url: `https://example.org/${path}?${content}`, size: bytes(content).length,
        sha256: await sha256Hex(bytes(content)) });
    }
    pack.items.push({ id, title: id, detail: "", default: true, files: list });
  }
  return pack;
}

const get = async (url) => bytes(url.split("?")[1]);
const text = (card, path) => new TextDecoder().decode(card.files.get(path));

test("manuals go on the card without adding site-relative URLs to the device's record", async () => {
  const path = "docs/FemtoChess-fr.pdf";
  const pack = await packOf(null, { book: { "books/test.bin": "line" }, manuals: { [path]: "guide" } });
  const guides = pack.items[1];
  guides.installerOnly = true;
  guides.files[0].url = "manuals/FemtoChess-fr.pdf?guide";
  const card = memoryCard();
  await fillCard(card.root, fillPlan(pack, null, ["book", "manuals"]), { get });
  assert.equal(text(card, path), "guide");
  const record = await readCardRecord(card.root);
  assert.deepEqual(record.installed, ["book"]);
  assert.deepEqual(record.manifest.items, [pack.items[0]]);
  assert.equal(fillPlan(pack, record, []).items.some((item) => item.id === "manuals"), false);
  assert.equal(fillPlan(pack, null, ["manuals"]).items[0], guides);
});

test("fills the card, then writes its record last", async () => {
  // Gaia's network, once it is published, is an item like the others.
  const pack = await packOf(null, {
    maia: { "engines/maia3/maia3-5m-int8.safetensors": "maia" },
    gaia: { "engines/gaia/gaianet-p4b-n800.bin": "n800" },
    "voice-nl": { "voices/nl-henri.opus": "henri" },
  });
  const card = memoryCard();
  assert.equal(await readCardRecord(card.root), null, "an empty card has none");
  await fillCard(card.root, fillPlan(pack, null, ["maia", "gaia"]), {
    extra: [{ path: "engines/retro/rebel5.zip", bytes: bytes("rom") }],
    get,
  });
  assert.equal(text(card, "engines/gaia/gaianet-p4b-n800.bin"), "n800");
  assert.equal(text(card, "engines/retro/rebel5.zip"), "rom");
  assert.ok(!card.files.has("voices/nl-henri.opus"), "not chosen");
  assert.equal(card.written.at(-1), CARD_RECORD);
  const record = await readCardRecord(card.root);
  assert.deepEqual(record.installed, ["maia", "gaia"]);
  assert.deepEqual(record.manifest, pack);
});

test("merges the items the card already holds", async () => {
  const pack = await packOf(null, {
    maia: { "engines/maia3/maia3-5m-int8.safetensors": "maia" },
    "voice-nl": { "voices/nl-henri.opus": "henri" },
  });
  const card = memoryCard();
  await fillCard(card.root, fillPlan(pack, null, ["maia"]), { get });
  card.written.length = 0;
  const plan = fillPlan(pack, await readCardRecord(card.root), ["voice-nl"]);
  assert.deepEqual(plan.installed, ["maia", "voice-nl"]);
  await fillCard(card.root, plan, { get });
  assert.deepEqual(card.written, ["voices/nl-henri.opus", CARD_RECORD], "Maia was already there");
  assert.deepEqual((await readCardRecord(card.root)).installed, ["maia", "voice-nl"]);
});

test("keeps the card's newer manifest, and fills from it", async () => {
  // Updated by FemtoChess to 0.3.0, then given a voice by an older installer page.
  const updated = await packOf("0.3.0", {
    maia: { "engines/maia3/maia3-5m-int8.safetensors": "maia-0.3" },
    "voice-nl": { "voices/nl-henri.opus": "henri-0.3" },
  });
  const card = memoryCard();
  await fillCard(card.root, fillPlan(updated, null, ["maia"]), { get });
  const page = await packOf(null, {
    maia: { "engines/maia3/maia3-5m-int8.safetensors": "maia-0.1" },
    "voice-nl": { "voices/nl-henri.opus": "henri-0.1" },
    old: { "books/old.bin": "old" },
  });
  const plan = fillPlan(page, await readCardRecord(card.root), ["maia", "voice-nl", "old"]);
  assert.equal(plan.manifest.release, "0.3.0");
  await fillCard(card.root, plan, { get });
  assert.equal(text(card, "engines/maia3/maia3-5m-int8.safetensors"), "maia-0.3", "never older");
  assert.equal(text(card, "voices/nl-henri.opus"), "henri-0.3", "from the newer manifest");
  assert.equal(text(card, "books/old.bin"), "old", "what only the page has is written…");
  const record = await readCardRecord(card.root);
  assert.equal(record.manifest.release, "0.3.0");
  assert.deepEqual(record.installed, ["maia", "voice-nl"], "…but not recorded");
});

test("brings the card's items up to date from a newer pack", async () => {
  const first = await packOf(null, { maia: { "engines/maia3/maia3-5m-int8.safetensors": "maia-0.1" } });
  const card = memoryCard();
  await fillCard(card.root, fillPlan(first, null, ["maia"]), { get });
  const release = await packOf("0.2.0", { maia: { "engines/maia3/maia3-5m-int8.safetensors": "maia-0.2" } });
  await fillCard(card.root, fillPlan(release, await readCardRecord(card.root), []), { get });
  assert.equal(text(card, "engines/maia3/maia3-5m-int8.safetensors"), "maia-0.2");
  const record = await readCardRecord(card.root);
  assert.equal(record.manifest.release, "0.2.0");
  assert.deepEqual(record.installed, ["maia"]);
});

test("a fill that stops leaves the card's record as it was", async () => {
  const pack = await packOf(null, {
    maia: { "engines/maia3/maia3-5m-int8.safetensors": "maia" },
    "voice-nl": { "voices/nl-henri.opus": "henri" },
  });
  const card = memoryCard();
  await fillCard(card.root, fillPlan(pack, null, ["maia"]), { get });
  const before = text(card, CARD_RECORD);
  const failing = async (url) => {
    if (url.includes("henri")) throw new Error("offline");
    return get(url);
  };
  const plan = fillPlan(pack, await readCardRecord(card.root), ["voice-nl"]);
  await assert.rejects(fillCard(card.root, plan, { get: failing }), /offline/);
  assert.equal(text(card, CARD_RECORD), before);
});

test("a stalled IPFS download times out and releases the client", async () => {
  let stopped = false;
  const verified = async () => new Response(new ReadableStream());
  verified.stop = () => { stopped = true; };
  await assert.rejects(downloadSource(cid, {
    load: async () => ({ createVerifiedFetch: () => verified }), idleMs: 20,
  }), /No download progress/);
  assert.ok(stopped);
});

import { languageFor, messages } from "./i18n.js";

test("the installer covers every board locale and every page label", () => {
  const board = readFileSync(new URL("../../crates/i18n/src/lib.rs", import.meta.url), "utf8");
  const languages = [...board.matchAll(/code: "([a-z]+)",/g)].map((m) => m[1]);
  assert.deepEqual(Object.keys(messages), languages);
  const html = readFileSync(new URL("./index.html", import.meta.url), "utf8");
  const script = readFileSync(new URL("./installer.js", import.meta.url), "utf8");
  const keys = [...html.matchAll(/data-(?:label|text)="(.*?)"/g), ...script.matchAll(/\bt\("([^"]+)"\)/g)];
  for (const [code, copy] of Object.entries(messages)) {
    assert.ok(html.includes(`<option value="${code}"`));
    assert.deepEqual(Object.keys(copy), Object.keys(messages.en));
    for (const [, key] of keys) assert.ok(copy[key], `${code} lacks ${key}`);
  }
});

test("saved language takes precedence over regional browser preferences", () => {
  assert.equal(languageFor("nl", ["fr-CA"]), "nl");
  assert.equal(languageFor("", ["pt-BR", "de-CH"]), "de");
  assert.equal(languageFor("missing", ["IT-it"]), "it");
  assert.equal(languageFor(null, ["zh"]), "en");
  assert.equal(languageFor("constructor", []), "en");
});
