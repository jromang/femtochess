import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";

import { createBackup, previewBackup, records } from "../../crates/web/assets/backup.js";
import * as archive from "../installer/roms.js";

const local = { profiles: {}, notes: {}, headers: {} };

test("a full ROM catalogue fits beside a full game library in a personal backup", async () => {
  // Use catalogue names and lengths with synthetic chips. No programme data is needed.
  const source = JSON.parse(readFileSync(new URL("../installer/roms.json", import.meta.url)));
  const sizes = new Map();
  const catalogue = source.roms.map(({ set, size }) => {
    sizes.set(set, (sizes.get(set) ?? 0) + size);
    const sha256 = createHash("sha256").update(new Uint8Array(size)).digest("hex");
    return { set, size, sha256 };
  });
  const paths = [
    ...Array.from(sizes.keys(), (set) => `roms/${set}.rom`),
    ...Array.from({ length: 2048 }, (_, i) => `games/${i}.pgn`),
    ...records.map((name) => `config/${name}`),
  ];
  const read = async (folder, name) =>
    folder === "roms" ? new Uint8Array(sizes.get(name.slice(0, -4))) : Uint8Array.of(42);
  const data = await createBackup(archive, paths, local, read);
  const { files } = await previewBackup(archive, data, [], read, catalogue);
  assert.deepEqual(
    files.map(({ folder, name }) => `${folder}/${name}`),
    paths,
  );
  assert.ok(files.every(({ state }) => state === "new"));
});

test("oversized inventories are refused before reading from the card", async () => {
  for (const paths of [
    Array.from({ length: 1025 }, (_, i) => `roms/set${i}.rom`),
    [...Array.from({ length: 2048 }, (_, i) => `games/${i}.pgn`), "repertoires/book.pgn"],
  ]) {
    await assert.rejects(createBackup(archive, paths, local, assert.fail), {
      id: "file-too-large",
    });
  }
});
