// The installer's plain functions, with Node: `node --test tools/installer/test.mjs`.
// With network access (`FEMTOCHESS_ONLINE=1`), also downloads the pack's small files and checks
// them against sd-pack.json.

import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { crc32, fetchFile, joinTsv, sha256Hex, zip } from "./installer.js";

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
