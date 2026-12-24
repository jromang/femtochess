import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { Chess } from "../../crates/web/assets/chess.js";
import { sha256 } from "../../crates/web/assets/hash.min.js";
import {
  dictionary,
  languages,
  translate,
} from "../../crates/web/assets/locale.js";
import { scanFiles, zip, crc32 } from "../installer/roms.js";

test("the browser recognises a nested archive without Web Crypto", async () => {
  const bytes = new TextEncoder().encode("a test chip");
  const rom = {
    crc32: crc32(bytes).toString(16),
    size: bytes.length,
    sha256: createHash("sha256").update(bytes).digest("hex"),
  };
  const inner = zip([{ path: "chip.bin", bytes }]);
  const outer = zip([{ path: "machine.zip", bytes: inner }]);
  const hits = await scanFiles(
    [new Blob([outer])],
    [rom],
    undefined,
    async (data) => Buffer.from(sha256(data)).toString("hex"),
  );
  assert.equal(hits.length, 1);
  assert.deepEqual(hits[0].bytes, bytes);
});

test("replay and tutor comments use the same positions", () => {
  const game = new Chess();
  game.loadPgn(
    '[White "Alice"]\n[Black "Bob"]\n\n1. e4 {Better: d4} (1. d4) e5 *',
  );
  const moves = game.history({ verbose: true });
  assert.equal(game.getComments()[0].fen, moves[0].after);
  assert.equal(new Chess(moves[0].before).move("d4").san, "d4");
  game.removeComments();
  assert.doesNotMatch(game.pgn(), /Better|d4/);
});

test("each web label covers the six languages", () => {
  for (const [key, row] of dictionary) {
    assert.equal(row.length, languages.length, key);
    for (const code of languages) assert.ok(translate(code, key), key);
  }
});
