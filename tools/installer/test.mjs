// The installer's plain functions, with Node: `node --test tools/installer/test.mjs`.
// With network access (`FEMTOCHESS_ONLINE=1`), also downloads the pack's small files and checks
// them against sd-pack.json.

import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { crc32, fetchFile, joinTsv, romSets, scanFiles, scanRoms, sha256Hex, zip } from "./installer.js";
import { deflateRawSync } from "node:zlib";

const bytes = (text) => new TextEncoder().encode(text);

test("checksums", async () => {
  assert.equal(crc32(bytes("123456789")), 0xcbf43926);
  assert.equal(
    await sha256Hex(bytes("abc")),
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
  );
});

test("joins the opening lists as fetch.sh does", () => {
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

test("the ROM table lists the machines, each set's files together", () => {
  const table = JSON.parse(readFileSync(new URL("./roms.json", import.meta.url)));
  const sets = table.roms.map((r) => r.set);
  const runs = sets.filter((set, i) => i === 0 || sets[i - 1] !== set);
  assert.equal(new Set(runs).size, runs.length, "a set's files follow one another");
  for (const set of ["rebel5", "supercon", "fexcelp", "amsterd", "arbv2", "gms40", "y532xl"]) {
    assert.ok(runs.includes(set), set);
  }
  for (const rom of table.roms) {
    assert.match(rom.sha256, /^[0-9a-f]{64}$/);
    assert.match(rom.crc32, /^[0-9a-f]{8}$/);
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

