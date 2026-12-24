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

import * as archive from "../installer/roms.js";
import {
  createBackup,
  previewBackup,
  mergedData,
  noteId,
} from "../../crates/web/assets/backup.js";

const encode = (text) => new TextEncoder().encode(text);
const pgn = encode(
  '[White "Alice"]\r\n[Black "Bob"]\r\n\r\n1. e4 {Better: d4} (1. d4) e5 *\r\n',
);
const rep = encode('[Event "London"]\n\n1. d4 d5 *\n');
const paths = ["games/Écosse.pgn", "repertoires/Écosse.pgn"];
const gameKey = noteId("games", "Écosse.pgn", 0),
  repKey = noteId("repertoires", "Écosse.pgn", 0);
const personal = {
  profiles: {
    home: {
      engine: "Vintage",
      vintage: "microchess",
      color: "Black",
      level: 1,
      ignored: "private",
    },
  },
  notes: { [gameKey]: "★ rapid", [repKey]: "study", "missing.pgn-0": "absent" },
  headers: { [gameKey]: { Black: "Edited" } },
};
const read = async (folder) => (folder === "games" ? pgn : rep);

test("backup preserves original PGN bytes and keeps the two collections distinct", async () => {
  const data = await createBackup(archive, paths, personal, read);
  const { meta, files } = await previewBackup(
    archive,
    new Blob([data]),
    [],
    read,
  );
  assert.deepEqual(
    files.map((f) => f.state),
    ["new", "new"],
  );
  assert.deepEqual(files[0].data, pgn);
  assert.deepEqual(files[1].data, rep);
  assert.equal(meta.profiles.home.ignored, undefined);
  assert.equal(meta.notes["missing.pgn-0"], undefined);
  assert.equal(meta.notes[gameKey], "★ rapid");
  assert.equal(meta.notes[repKey], "study");
  assert.equal(meta.headers[gameKey].Black, "Edited");
});

test("preview detects changed games, restores missing metadata and preserves newer edits", async () => {
  const data = await createBackup(archive, paths, personal, read);
  const { meta, files } = await previewBackup(
    archive,
    data,
    paths,
    async () => rep,
  );
  assert.deepEqual(
    files.map((f) => f.state),
    ["conflict", "same"],
  );
  const accepted = files.filter((f) => f.state === "same");
  const merged = mergedData(meta, accepted, {
    profiles: { home: { color: "White" } },
    notes: { [repKey]: "mine" },
    headers: {},
  });
  assert.equal(merged.profiles.home.color, "White");
  assert.equal(merged.notes[repKey], "mine");
  assert.equal(merged.notes[gameKey], undefined);
  assert.equal(merged.headers[gameKey], undefined);
  assert.equal(
    mergedData(meta, accepted, { profiles: {}, notes: {}, headers: {} }).notes[
      repKey
    ],
    "study",
  );
});

test("reject truncated, corrupt, duplicate, unsupported and unsafe archives", async () => {
  const data = await createBackup(archive, paths, personal, read);
  const damaged = data.slice();
  damaged[51] ^= 1;
  for (const invalid of [
    data.slice(0, -1),
    damaged,
    zip([
      { path: "x", bytes: rep },
      { path: "x", bytes: pgn },
    ]),
  ]) {
    await assert.rejects(previewBackup(archive, invalid, [], read));
  }
  for (const path of [
    "games/../config/a.pgn",
    "games/..\\a.pgn",
    "games/x.ini",
    "config/secret.pgn",
    "games/COM1.pgn",
    "games/.hidden.pgn",
  ]) {
    await assert.rejects(createBackup(archive, [path], personal, read));
  }
  const entries = await archive.readStoredZip(data, {
    maxBytes: data.length,
    maxFiles: 3,
  });
  const manifest = entries.get("femtochess.json");
  const forged = zip([
    { path: paths[0], bytes: rep },
    { path: paths[1], bytes: rep },
    { path: "femtochess.json", bytes: manifest },
  ]);
  await assert.rejects(previewBackup(archive, forged, [], read));
  await assert.rejects(
    archive.readStoredZip(data, { maxBytes: 100, maxFiles: 3 }),
  );
  await assert.rejects(
    archive.readStoredZip(data, { maxBytes: data.length, maxFiles: 2 }),
  );
});
