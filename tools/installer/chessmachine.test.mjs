import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { diskSize, unpackGroup } from "./chessmachine.js";
import { scanRoms, zip } from "./installer.js";

const group = (size, ...stream) => Uint8Array.of(77, 68, 83, 49, size, 0, 0, ...stream);

test("MDS1 literal, repeated symbol, fill and overlapping copy", () => {
  // The escaped literal 'A' takes nine bits. The next zero bit selects it again.
  assert.deepEqual(unpackGroup(group(2, 5, 1), 2), Uint8Array.of(65, 65));
  assert.deepEqual(unpackGroup(group(4, 64, 0, 0, 65), 4), new Uint8Array(4).fill(65));
  assert.deepEqual(unpackGroup(group(8, 64, 0, 0, 65, 2), 8), new Uint8Array(8).fill(65));
});

test("MDS1 rejects a bad size, missing bytes, invalid distances and extra data", () => {
  assert.throws(() => unpackGroup(group(4, 64, 0, 0, 65), 3));
  for (const stream of [[64], [64, 0, 0], [64, 0, 2], [64, 0, 0, 65, 1], [32, 0, 0, 65]]) {
    assert.throws(() => unpackGroup(group(4, ...stream), 4));
  }
});

const { roms } = JSON.parse(readFileSync(new URL("./roms.json", import.meta.url)));
const known = roms.filter((rom) => rom.set === "chessm31");

test("an unrelated floppy of the same size contributes no ROMs", async () => {
  assert.deepEqual(await scanRoms(new Uint8Array(diskSize), known), []);
});

const source = process.env.FEMTOCHESS_CHESSM31;
test("the ChessMachine disk yields only the two verified ARM images", {
  skip: !source && "needs FEMTOCHESS_CHESSM31 pointing to the disk image or its ZIP",
}, async () => {
  const bytes = new Uint8Array(readFileSync(source));
  const outer = zip([{ path: bytes.length === diskSize ? "disk.img" : "disk.zip", bytes }]);
  assert.equal(known.length, 2);
  for (const input of [bytes, outer]) {
    const found = await scanRoms(input, roms);
    assert.deepEqual(found.map(({ rom }) => rom), known);
  }
});
