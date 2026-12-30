import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import "./chess-teacher.test.mjs";
import "./duel.test.mjs";
import { Chess } from "../../crates/web/assets/chess.js";
import { sha256 } from "../../crates/web/assets/hash.min.js";
import {
  castlingOptions,
  corrections,
  enPassantOptions,
  fullFen,
  paint,
  squares,
} from "../../crates/web/assets/position.js";
import { analyseGame, plyAt, turningPoints } from "../../crates/web/assets/review.js";
import {
  boardMoves,
  exercise,
  mergeReviews,
  practiceOrder,
  record,
  reviewExercises,
  tutorExercises,
} from "../../crates/web/assets/training.js";
import {
  branch,
  center,
  comparisonRows,
  notation,
  root,
} from "../../crates/web/assets/variations.js";
import { crc32, scanFiles, zip } from "../installer/roms.js";

test("the six tutor labels point to the position before the error", () => {
  for (const name of ["Better", "Mieux ", "Besser", "Beter", "Mejor", "Meglio"]) {
    const game = new Chess();
    game.loadPgn(
      '[White "Alice"]\n[Black "Bob"]\n\n1. e4 e5 $4 { −1.2. ' +
        name +
        ": c5 (+0.3). } (1... c5) 2. Nf3 *",
    );
    const [item] = [...tutorExercises(game, game.getHeaders())];
    const moves = game.history({ verbose: true });
    assert.equal(item.fen, moves[1].before);
    assert.equal(item.player, "Bob");
    assert.equal(item.answer, "c7c5");
    assert.equal(item.san, "c5");
  }
});

test("training rejects illegal and unchanged moves and accepts SAN punctuation, castling and underpromotion", () => {
  const game = new Chess();
  game.loadPgn("1. e4 {Better: e4.} e5 {Better: Ba5.} 2. Nf3 {Better: Bc4.} *");
  const items = [...tutorExercises(game, {})];
  assert.deepEqual(
    items.map((i) => i.answer),
    ["f1c4"],
  );
  assert.equal(exercise("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1", "0-0.", "Al").answer, "e1g1");
  assert.equal(exercise("7k/P7/8/8/8/8/8/K7 w - - 0 40", "a8=N", "Al").answer, "a7a8n");
});

test("review exercises and tutor notes share position identities, including legal rights", () => {
  const game = new Chess();
  game.loadPgn("1. f3 {Better: d4.} e5 *");
  const moves = game.history({ verbose: true });
  const [item] = reviewExercises(
    moves,
    [{ share: 0.5, best: "d2d4" }, { share: 0.25 }, { share: 0.23 }],
    { White: "Alice" },
  );
  assert.equal(item.fen, moves[0].before);
  assert.equal(item.player, "Alice");
  const [tutor] = [...tutorExercises(game, { White: "Alice" })];
  const later = exercise(item.fen.replace("0 1", "9 40"), "d4", "Alice");
  assert.equal(tutor.key, item.key);
  assert.equal(later.key, item.key);
  assert.equal(mergeReviews([item, null, { fen: "bad", answer: "e4" }], [tutor, later]).length, 1);
  assert.notEqual(exercise(item.fen.replace("KQkq", "-"), "d4", "Alice").key, item.key);
  const ep = "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2";
  assert.notEqual(
    exercise(ep, "e6", "Alice").key,
    exercise(ep.replace("d6", "-"), "e6", "Alice").key,
  );
});

test("missed exercises precede new positions, then solved ones, with bounded progress", () => {
  const items = [{ key: "a" }, { key: "b" }, { key: "c" }];
  let scores = record({}, "a", true);
  scores = record(scores, "c", false);
  assert.deepEqual(
    practiceOrder(items, scores).map((i) => i.key),
    ["c", "b", "a"],
  );
  assert.deepEqual(practiceOrder(items, scores, true), [items[2]]);
  scores = record(scores, "c", true);
  assert.deepEqual(scores.c, { tries: 2, correct: 1, missed: false });
  assert.deepEqual(practiceOrder(items, scores, true), []);
  for (let i = 0; i < 515; i++) scores = record(scores, `pos${i}`, true);
  assert.equal(Object.keys(scores).length, 512);
});

test("piece sensors identify a capture, occupancy alone can be ambiguous", () => {
  const fen = "4k3/8/8/2p1p3/3P4/8/8/4K3 w - - 0 1";
  const game = new Chess(fen);
  game.move("dxc5");
  assert.deepEqual(boardMoves(fen, { actual: game.fen().split(" ")[0] }), ["d4c5"]);
  const occupied = [...squares(game.fen())].map((p) => (p === " " ? "0" : "1")).join("");
  assert.deepEqual(boardMoves(fen, { occupied }).sort(), ["d4c5", "d4e5"]);
  assert.deepEqual(boardMoves(fen, {}), []);
  assert.deepEqual(boardMoves(fen, { actual: fen }), []);
});

test("the evaluation graph spans every ply and counts losses for the mover", () => {
  assert.equal(plyAt(-1, 15), 0);
  assert.equal(plyAt(0.5, 15), 8);
  assert.equal(plyAt(1.2, 15), 15);
  const moves = [..."bwbw"].map((color) => ({ color }));
  const points = [0.5, 0.9, 0.7, 0.5, 0.49].map((share) => ({ share }));
  assert.deepEqual(
    turningPoints(moves, points).map((t) => t.ply),
    [1, 2],
  );
  assert.deepEqual(
    turningPoints(moves, points.slice(0, 2)).map((t) => t.ply),
    [1],
  );
  assert.equal(
    turningPoints(
      Array(8).fill({ color: "w" }),
      Array.from({ length: 9 }, (_, i) => ({ share: 1 - i / 8 })),
    ).length,
    5,
  );
});

test("cancel while awaiting a trial's number, release that exact job and resume from the last sample", async () => {
  const controller = new AbortController();
  const calls = [],
    points = [];
  let trials = 0;
  const analyst = {
    async review(fen, trial) {
      calls.push(["review", fen, trial]);
      if (fen === "b") controller.abort();
      return ++trials;
    },
    async verdict(trial) {
      calls.push(["verdict", trial]);
      return { share: 0.6, score: "+1", best: null };
    },
    async end(trial) {
      calls.push(["end", trial]);
    },
  };
  assert.equal(
    await analyseGame(["a", "b"], points, analyst, controller.signal, () => {}),
    "analysis-stopped",
  );
  assert.deepEqual(calls, [
    ["review", "a", null],
    ["verdict", 1],
    ["review", "b", 1],
    ["end", 2],
  ]);
  assert.equal(points.length, 1);
  calls.length = 0;
  assert.equal(
    await analyseGame(["a", "b"], points, analyst, new AbortController().signal, () => {}),
    "analysis-complete",
  );
  assert.equal(points.length, 2);
  assert.deepEqual(calls[0], ["review", "b", null]);
});

test("an absent score is never graphed as a draw", async () => {
  const points = [],
    ended = [];
  const analyst = {
    review: async () => 12,
    verdict: async () => ({ share: null, score: "", best: null }),
    end: async (trial) => ended.push(trial),
  };
  assert.equal(
    await analyseGame(["a"], points, analyst, new AbortController().signal, () => {}),
    "no-analysis-available",
  );
  assert.deepEqual(points, []);
  assert.deepEqual(ended, [12]);
});

test("variation siblings, transcribed lines and special moves", () => {
  const tree = root(new Chess().fen());
  const e4 = branch(tree, tree, "e2e4");
  assert.match(e4.fen, / b KQkq e3 0 1$/);
  const e5 = branch(tree, e4, "e7e5");
  const c5 = branch(tree, e4, "c7c5");
  assert.equal(c5.label, "1… c5");
  assert.deepEqual(e4.children, [e5, c5]);
  assert.equal(branch(tree, e4, "e7e5"), e5);
  assert.equal(tree.count, 4);
  assert.equal(notation(tree.fen, ["e2e4", "c7c5", "g1f3", "g1f3"]), "e4 c5 Nf3");
  assert.throws(() => branch(tree, e4, "e2e4"));
  const promote = root("7k/P7/8/8/8/8/8/K7 w - - 0 40");
  assert.equal(branch(promote, promote, "a7a8n").label, "40. a8=N");
  assert.equal(notation("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1", ["e1g1"]), "O-O");
  tree.count = 128;
  assert.equal(branch(tree, e4, "d7d5"), null);
  assert.equal(branch(tree, e4, "e7e5"), e5);
});
test("arrow endpoints follow board rotation", () => {
  assert.deepEqual(center("e2e4", false), [4.5, 6.5]);
  assert.deepEqual(center("e2e4", true), [3.5, 1.5]);
  assert.deepEqual(center("a8", true), center("h1", false));
});

test("incomplete diagrams, king relocation and castling rights", () => {
  const start = new Chess().fen();
  assert.deepEqual(castlingOptions(start), [..."KQkq"]);
  const removed = paint(start, "a1", " ");
  assert.equal(removed.split(" ")[2], "Kkq");
  const restored = paint(removed, "a1", "R");
  assert.equal(restored.split(" ")[2], "Kkq");
  assert.deepEqual(castlingOptions(restored), [..."KQkq"]);
  assert.equal(paint(start, "e1", " ").split(" ")[2], "kq");
  let draft = "8/8/8/8/8/8/8/8 w - - 0 1";
  for (const [sq, piece] of [
    ["a1", "K"],
    ["e1", "K"],
    ["e8", "k"],
    ["e2", "P"],
  ])
    draft = paint(draft, sq, piece);
  assert.equal(draft, "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1");
  assert.equal(new Chess(draft).fen(), draft);
});

test("en passant targets follow the last double step and side to move", () => {
  const white = "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2";
  assert.deepEqual(enPassantOptions(white, "w"), ["d6"]);
  assert.deepEqual(enPassantOptions(white, "b"), []);
  assert.deepEqual(enPassantOptions(paint(white, "d7", "r"), "w"), []);
  assert.deepEqual(enPassantOptions(paint(white, "d6", "r"), "w"), []);
  const game = new Chess();
  const fen = fullFen(game, game.move("e4"));
  assert.equal(fen.split(" ")[3], "e3");
  assert.deepEqual(enPassantOptions(fen, "b"), ["e3"]);
  assert.equal(fullFen(new Chess(fen)), fen);
  assert.equal(fullFen(game, game.move("d5")).split(" ")[3], "d6");
  assert.equal(fullFen(game, game.move("exd5")).split(" ")[3], "-");
  assert.equal(paint(white, "e5", " ").split(" ")[3], "-");
});

test("placement compares pieces or occupancy in fixed FEN order", () => {
  const target = "r7/8/8/8/4P3/8/8/7K";
  const actual = "R7/8/8/8/8/8/4P3/7K";
  const occupied = [...squares(actual)].map((p) => (p === " " ? "0" : "1")).join("");
  assert.equal(occupied.length, 64);
  const move = [
    { square: "e4", piece: "P" },
    { square: "e2", piece: " " },
  ];
  assert.deepEqual(corrections(target, { actual }), [{ square: "a8", piece: "r" }, ...move]);
  assert.deepEqual(corrections(target, { occupied }), move);
  assert.deepEqual(corrections(actual, { occupied }), []);
  assert.deepEqual(corrections(target, {}), []);
});

test("the browser recognises a nested archive without Web Crypto", async () => {
  const bytes = new TextEncoder().encode("a test chip");
  const rom = {
    crc32: crc32(bytes).toString(16),
    size: bytes.length,
    sha256: createHash("sha256").update(bytes).digest("hex"),
  };
  const inner = zip([{ path: "chip.bin", bytes }]);
  const outer = zip([{ path: "machine.zip", bytes: inner }]);
  const hits = await scanFiles([new Blob([outer])], [rom], undefined, async (data) =>
    Buffer.from(sha256(data)).toString("hex"),
  );
  assert.equal(hits.length, 1);
  assert.deepEqual(hits[0].bytes, bytes);
});

test("replay and tutor comments use the same positions", () => {
  const game = new Chess();
  game.loadPgn('[White "Alice"]\n[Black "Bob"]\n\n1. e4 {Better: d4} (1. d4) e5 *');
  const moves = game.history({ verbose: true });
  assert.equal(game.getComments()[0].fen, moves[0].after);
  assert.equal(new Chess(moves[0].before).move("d4").san, "d4");
  game.removeComments();
  assert.doesNotMatch(game.pgn(), /Better|d4/);
});

import { createBackup, mergedData, previewBackup } from "../../crates/web/assets/backup.js";
import * as archive from "../installer/roms.js";

const encode = (text) => new TextEncoder().encode(text);
const pgn = encode('[White "Alice"]\r\n[Black "Bob"]\r\n\r\n1. e4 {Better: d4} (1. d4) e5 *\r\n');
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
  const { meta, files } = await previewBackup(archive, new Blob([data]), [], read);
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
  const { meta, files } = await previewBackup(archive, data, paths, async () => rep);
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
    mergedData(meta, accepted, { profiles: {}, notes: {}, headers: {} }).notes[repKey],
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
  await assert.rejects(archive.readStoredZip(data, { maxBytes: 100, maxFiles: 3 }));
  await assert.rejects(archive.readStoredZip(data, { maxBytes: data.length, maxFiles: 2 }));
});

test("personal backups check the chip catalogue, version and record names", async () => {
  const chips = ["test program", "test module"].map(encode);
  const catalogue = chips.map((bytes) => ({
    set: "testset",
    size: bytes.length,
    sha256: createHash("sha256").update(bytes).digest("hex"),
  }));
  const files = {
    "roms/testset.rom": new Uint8Array([...chips[0], ...chips[1]]),
    "config/settings.toml": encode("settings"),
    "config/puzzles.toml": encode("puzzles"),
    "config/rating.toml": encode("rating"),
    "config/repertoires.toml": encode("openings"),
  };
  const lookup = async (folder, name) => files[`${folder}/${name}`];
  const data = await createBackup(archive, Object.keys(files), personal, lookup);
  const preview = await previewBackup(
    archive,
    data,
    async (config, roms) => {
      assert.ok(config && roms);
      return ["config/puzzles.toml", "config/settings.toml"];
    },
    async (folder, name) => (name === "settings.toml" ? encode("private") : lookup(folder, name)),
    async () => catalogue,
  );
  assert.equal(preview.meta.version, 2);
  assert.deepEqual(
    preview.files.map((f) => f.state),
    ["new", "conflict", "same", "new", "new"],
  );
  for (const bad of [[], catalogue.slice(0, 1), [...catalogue].reverse()]) {
    await assert.rejects(previewBackup(archive, data, [], lookup, bad));
  }
  for (const path of [
    "roms/../x.rom",
    "roms/testset.zip",
    "config/secret.toml",
    "config/../rating.toml",
    "config/settings.toml/x",
  ]) {
    await assert.rejects(createBackup(archive, [path], personal, async () => pgn));
  }
  await assert.rejects(
    createBackup(archive, ["config/rating.toml"], personal, async () => new Uint8Array(65537)),
  );
  const old = await createBackup(archive, paths, personal, read);
  const prior = await previewBackup(
    archive,
    old,
    async (config, roms) => {
      assert.ok(!config && !roms);
      return [];
    },
    read,
    async () => assert.fail("no ROM catalogue needed"),
  );
  assert.equal(prior.meta.version, 1);
});

test("named profiles retain clock, tutor and stable book and voice identifiers", async () => {
  const profile = {
    engine: "HumanLike",
    elo: 1400,
    color: "Random",
    clock: "5+3",
    voicePack: "fr-al",
    bookFile: "classic.bin",
    bookSelection: "highest",
    bookMinimum: 20,
    bookMoves: 6,
    tutor: "players",
  };
  const local = { ...personal, profiles: { Rapide: profile } };
  const data = await createBackup(archive, [], local, read);
  const { meta } = await previewBackup(archive, data, [], read);
  assert.deepEqual(meta.profiles.Rapide, profile);
  await assert.rejects(
    createBackup(archive, [], { ...personal, profiles: { Bad: { ...profile, clock: [] } } }, read),
  );
});

import { addRecord, mainLine, summarize, totals } from "../../crates/web/assets/stats.js";

test("player statistics keep guests, unmarked games, unfinished results and missing dates distinct", () => {
  const players = new Map();
  function add(raw, headers) {
    const game = new Chess();
    game.loadPgn(raw);
    addRecord(players, { h: { ...game.getHeaders(), ...headers }, raw });
  }
  add("1. e4? $2 {Better: d4.} (1. d4??) e5! 1-0", {
    White: "Player",
    Black: "Maia",
    BlackType: "program",
    FemtoAids: "none",
    WhiteElo: "1510",
    Date: "2024.02.29",
    Opening: "Open Game",
    ECO: "C20",
  });
  add("1. d4 d5?? 1/2-1/2", {
    Black: "Player",
    White: "Maia",
    WhiteType: "program",
    FemtoAids: "hint undo",
    Date: "2025.02.29",
    BlackElo: "1511",
  });
  add("1. d4 d5 *", { White: "Player", Black: "Bob" });
  add("1. c4 {Mieux : e4.} e5 0-1", {
    White: "Player",
    Black: "Bob",
    WhiteElo: "1490",
    UTCDate: "2023.12.31",
  });
  add("1. e4 *", { White: "Guest", Black: "Maia" });
  add("1. e4 *", { White: "?", Black: "?" });
  addRecord(players, { unknown: true, raw: "unreadable" });
  assert.deepEqual([...players.keys()], ["Player", "Maia", "Bob", "Guest"]);
  const rows = players.get("Player");
  const all = summarize(rows, "All");
  assert.deepEqual(
    all.history.map((r) => r.rating),
    [1490, 1510],
  );
  assert.equal(all.undated, 2);
  assert.equal(all.errors, 3);
  assert.equal(all.annotated, 3);
  assert.equal(rows[2].errors, null);
  assert.deepEqual(totals(rows, (r) => r.side).get("White"), [1, 0, 1, 1]);
  assert.deepEqual(totals(rows, (r) => r.engine).get(true), [1, 1, 0, 0]);
  assert.deepEqual(totals(rows, (r) => r.opening).get("C20 · Open Game"), [1, 0, 0, 0]);
  assert.deepEqual(totals(rows, (r) => r.opening).get("?"), [0, 1, 1, 1]);
  assert.deepEqual(summarize(rows, "Assisted").games, [rows[1]]);
  assert.deepEqual(summarize(rows, "Unassisted").games, [rows[0]]);
  assert.equal(summarize(rows, "Unknown").games.length, 2);
  assert.equal(players.get("Guest").length, 1);
});

test("move annotations follow the main line by ply including black starts, repeated positions and clocks", () => {
  const line = [
    ...mainLine(
      '[SetUp "1"]\n[FEN "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b KQkq - 0 1"]\n\n1... Nf6?! {[%emt 0:00:02.5] [%clk 0:05:01] Note} (1... a5??) 2. Nf3!? Ng8 3. Ng1 Nf6 {[%clk 00:04:59]} *',
    ),
  ];
  assert.equal(line.length, 5);
  assert.equal(line[0].side, "Black");
  assert.equal(line[0].comment, "Note");
  assert.equal(line[0].mistake, true);
  assert.equal(line[1].mistake, false);
  assert.equal(line[0].emt, "0:00:02.5");
  assert.equal(line[0].clk, "0:05:01");
  assert.equal(line[4].clk, "00:04:59");
  assert.equal(line[4].emt, undefined);
  assert.equal(line[2].clk, undefined);
});

test("sort ratings using UTC times and ignore missing ratings without losing results", () => {
  const players = new Map();
  for (const [UTCTime, WhiteElo] of [
    ["14:00:00", "1555"],
    ["13:00:00", "?"],
    ["11:00:00", "1500"],
  ]) {
    addRecord(players, {
      raw: "1. e4 *",
      h: { White: "Alice", UTCDate: "2026.01.01", UTCTime, WhiteElo },
    });
  }
  const stats = summarize(players.get("Alice"), "All");
  assert.equal(stats.games.length, 3);
  assert.deepEqual(
    stats.history.map((r) => r.rating),
    [1500, 1555],
  );
});

import {
  addMove,
  chapter,
  coverage,
  readStudy,
  writeStudy,
} from "../../crates/web/assets/repertoire.js";

test("repertoire editor round-trips study chapters, annotated alternatives and legal continuations", () => {
  const text =
    '[Event "Study: Italian"]\n[Orientation "black"]\n[Site "https://lichess.org/study/example"]\n\n{intro} 1.e4 {A} (1.d4 d5 (1...e6 2.c4) 2.c4) (1.Nf3 d5) 1...e5! (1...c5 $1 {wow}) 2.Nf3 *\n\n[Event "Study: French"]\n\n1.e4 e6 2.d4 *';
  const study = readStudy(text);
  assert.equal(study.length, 2);
  assert.equal(study[0].headers.Orientation, "black");
  const [e4, d4] = study[0].root.children;
  assert.equal(d4.children[1].children[0].san, "c4");
  assert.equal(e4.children[1].comment, "wow");
  assert.equal(addMove(e4, "c5"), e4.children[1]);
  assert.throws(() => addMove(e4, "e1e3"));
  addMove(e4.children[1], "Nf3").comment = "Active";
  e4.children.reverse();
  const saved = writeStudy(study, "white");
  const round = readStudy(saved);
  assert.equal(writeStudy(round, "white"), saved);
  assert.equal(round[0].root.comment, "intro");
  assert.equal(round[0].headers.Site, study[0].headers.Site);
  assert.equal(round[1].headers.Event, "Study: French");
  assert.equal(round[1].headers.Orientation, "white");
  const replies = round[0].root.children[0].children;
  assert.deepEqual(
    replies.map((n) => n.san),
    ["c5", "e5"],
  );
  assert.equal(replies[0].marks, " $1");
  assert.equal(replies[1].marks, "!");
  assert.equal(replies[0].children[0].comment, "Active");
});
test("gaps follow the selected colour, including transpositions between chapters and mate", () => {
  const study = readStudy(
    '[Event "A"]\n\n1.Nf3 d5 2.d4 Nf6 *\n\n[Event "B"]\n\n1.d4 Nf6 2.Nf3 d5 3.c4 *',
  );
  assert.equal(coverage(study, "white").gaps.length, 0);
  assert.deepEqual(
    coverage(study, "black").gaps.map((g) => g.at.lan),
    ["c2c4"],
  );
  assert.equal(coverage(readStudy("1.f3 e5 2.g4 Qh4# 0-1"), "white").gaps.length, 0);
  const a = chapter("New");
  assert.equal(coverage([a], "white").ready, false);
  addMove(a.root, "d4");
  assert.equal(coverage([a], "white").ready, true);
  assert.equal(coverage([a], "black").ready, false);
});
test("unsupported positions, illegal variations and truncation cannot silently lose lines", () => {
  assert.throws(() => readStudy('[FEN "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1"]\n\n1.e4 *'), {
    id: "unsupported-start",
  });
  assert.throws(() => readStudy("1. e4 (1.Ke3) e5 *"));
  assert.throws(() => readStudy("1. e4 (1.e4 c5) e5 *"), { id: "duplicate-variation" });
  assert.throws(() => readStudy(`1. e4 {${"x".repeat(262144)}} *`), {
    id: "repertoire-too-long",
  });
  const a = chapter("New");
  assert.throws(() => writeStudy([a], "black"), { id: "play-a-move-first" });
  const child = addMove(a.root, "d4");
  child.comment = "x".repeat(241);
  assert.throws(() => writeStudy([a], "white"), { id: "repertoire-too-long" });
  child.comment = "} (1... d5)";
  assert.throws(() => writeStudy([a], "white"), /comment/);
});

test("a variation introduction survives export and promotion, including quotes in study titles", () => {
  const text = '[Event "Jane \\"queen\\""]\n\n{intro} 1.e4 ({alternative} 1.d4 {central}) *';
  const study = readStudy(text);
  const reopened = readStudy(writeStudy(study, "black"));
  assert.equal(reopened[0].headers.Event, 'Jane "queen"');
  assert.equal(reopened[0].root.children[1].before, "alternative");
  reopened[0].root.children.reverse();
  const promoted = readStudy(writeStudy(reopened, "white"));
  assert.equal(promoted[0].root.children[0].comment, "alternative central");
});

test("comparison aligns sources by move and keeps the full game denominator", () => {
  const sources = {
    lines: [
      { moves: ["e2e4", "c7c5"], score: "+0.2" },
      { moves: [], score: "?" },
    ],
    maia: [
      { uci: "d2d4", probability: 0.4 },
      { uci: "e2e4", probability: 0 },
    ],
    moves: [
      { uci: "g1f3", wins: 1, draws: 2, losses: 1 },
      { uci: "d2d4", wins: 1, draws: 1, losses: 0 },
    ],
    sample: { games: 10 },
  };
  assert.deepEqual(comparisonRows(sources), [
    { uci: "e2e4", score: "+0.2", probability: 0 },
    { uci: "d2d4", probability: 0.4, count: 2, frequency: 0.2 },
    { uci: "g1f3", count: 4, frequency: 0.4 },
  ]);
  assert.deepEqual(comparisonRows({ ...sources, sample: null, lines: [], maia: [] }), []);
});

import {
  atPosition,
  firstDeparture,
  repertoireReplies,
  savedGame,
} from "../../crates/web/assets/personal.js";

test("personal openings count each game once across transpositions and include final positions", () => {
  const games = [
    savedGame("1. Nf3 d5 2. d4 Nf6 3. c4 1-0"),
    savedGame("1. d4 Nf6 2. Nf3 d5 3. c4 *"),
    savedGame("1. d4 d5 2. Nf3 Nf6 1/2-1/2"),
  ];
  const fen = games[0].line[4].fen;
  const { moves, matches } = atPosition(games, fen);
  assert.deepEqual(
    matches.map((m) => m.ply),
    [4, 4, 4],
  );
  assert.deepEqual(moves, [{ uci: "c2c4", games: 2, wins: 1, draws: 0, losses: 0, unknown: 1 }]);
  const repeated = savedGame("1. Nf3 Nf6 2. Ng1 Ng8 3. e4 *");
  const early = atPosition([repeated], repeated.line[4].fen);
  assert.equal(early.matches.length, 1);
  assert.equal(early.matches[0].ply, 0);
  assert.deepEqual(
    early.moves.map((m) => m.uci),
    ["g1f3"],
  );
});

test("personal position identity preserves side, castling and legal en passant", () => {
  const game = savedGame("1. e4 a6 2. e5 d5 3. exd6 *");
  const found = (fen) => atPosition([game], fen).matches.length;
  const ep = game.line[4].fen;
  assert.equal(found(ep), 1);
  assert.equal(found(ep.replace(" d6 ", " - ")), 0);
  assert.equal(found(ep.replace(" KQkq ", " Kkq ")), 0);
  assert.equal(found(game.line[0].fen.replace(" w ", " b ")), 0);
  const after = game.line[1].fen;
  assert.equal(found(after.replace(" - ", " e3 ")), 1);
});

test("personal results use the mover's side, honor player edits and separate draws from missing results", () => {
  const games = ["0-1", "1-0", "1/2-1/2", "*", ""].map((score, i) =>
    savedGame(`1. e4 e5 ${score}`, {
      White: i === 0 ? "Ada" : "Bob",
      Black: i === 1 ? "Ada" : "Leo",
    }),
  );
  const fen = games[0].line[1].fen;
  assert.deepEqual(atPosition(games, fen).moves, [
    { uci: "e7e5", games: 5, wins: 1, draws: 1, losses: 1, unknown: 2 },
  ]);
  assert.equal(atPosition(games, fen, "ADA").matches.length, 2);
  assert.equal(atPosition(games, fen, "ada", "black").moves[0].losses, 1);
  assert.equal(atPosition(games, fen, "ada", "white").moves[0].wins, 1);
});

test("first departure follows the selected colour, accepts alternatives across chapters and ignores gaps", () => {
  const book = readStudy(
    '[Event "A"]\n\n1. Nf3 d5 2. d4 Nf6 3. c4 (3. g3) *\n\n[Event "B"]\n\n1. d4 Nf6 2. Nf3 d5 3. Bf4 *',
  );
  const white = repertoireReplies(book, "white");
  const black = repertoireReplies(book, "black");
  for (const reply of ["Bf4", "g3", "c4"]) {
    assert.equal(
      firstDeparture(savedGame(`1. d4 Nf6 2. Nf3 d5 3. ${reply} e6 4. e3 *`), white),
      undefined,
    );
  }
  const game = savedGame("1. d4 Nf6 2. Nf3 d5 3. e4 c5 4. e5 *");
  const miss = firstDeparture(game, white);
  assert.equal(miss.ply, 4);
  assert.deepEqual([...miss.choices.keys()].sort(), ["c1f4", "c2c4", "g2g3"]);
  assert.equal(firstDeparture(game, black), undefined);
  const other = savedGame("1. d4 d5 2. Nf3 Nf6 3. e4 *");
  assert.equal(firstDeparture(other, black).ply, 1);
  assert.equal(firstDeparture(other, white).ply, 4);
  assert.equal(firstDeparture(savedGame("1. e4 e5 *"), white).ply, 0);
  assert.equal(firstDeparture(savedGame("1. d4 d5 *"), white), undefined);
});

import {
  attempt,
  currentPuzzle,
  endgames,
  newSession,
  puzzle,
  restoreSession,
} from "../../crates/web/assets/puzzles.js";

test("custom lines are legal, explicit about promotions and end with the trainee", () => {
  const fen = new Chess().fen();
  const item = puzzle(fen, "1. e4 e5 2. Nf3");
  assert.deepEqual(item.line, ["e2e4", "e7e5", "g1f3"]);
  assert.deepEqual(puzzle(fen, "e2e4 e7e5 g1f3"), item);
  assert.notEqual(puzzle(fen, "e4").key, item.key);
  for (const solution of ["", "e4 e5", "e4 e7e4 Nf3", "--", `${"Nf3 Nf6 Ng1 Ng8 ".repeat(4)}e4`])
    assert.throws(() => puzzle(fen, solution));
  const promotion = endgames[2];
  assert.throws(() => puzzle(promotion.fen, "c7c8"));
  assert.throws(() => puzzle(promotion.fen, "c8=Q", "Win"));
  assert.deepEqual(promotion.line, ["c7c8r", "a7a6", "c8a8"]);
  for (const example of endgames) {
    const game = new Chess(example.fen);
    for (const move of example.line) game.move(move);
    assert.ok(example.goal === "Win" ? game.isCheckmate() : game.isDraw());
  }
});

test("scheduled sessions restore the current ply and preserve one grade through a mistake and retry", () => {
  const promo = endgames[2];
  const initial = newSession([promo, endgames[0]], {}, 2, false, 12345);
  const copy = (s) => restoreSession(JSON.parse(JSON.stringify(s)));
  const session = copy(initial);
  assert.equal(session.due, 12345);
  assert.equal(attempt(session, "c7c8r").grade, undefined);
  assert.equal(session.ply, 2);
  const next = copy(session);
  assert.equal(currentPuzzle(next).fen(), "2R5/8/k1K5/8/8/8/8/8 w - - 1 2");
  assert.equal(attempt(next, "c8b8").grade, false);
  const resumed = copy(next);
  assert.equal(attempt(resumed, "c8a8").grade, undefined);
  assert.deepEqual(resumed.queue, [endgames[0], promo]);
  assert.equal(attempt(resumed, "a1a8").grade, true);
  assert.deepEqual(resumed.queue, [promo]);
  assert.equal(resumed.ply, 0);
  assert.equal(attempt(resumed, null).grade, false);
  assert.equal(resumed.queue.length, 1);
  attempt(resumed, "c7c8r");
  assert.equal(attempt(resumed, "c8a8").grade, true);
  assert.equal(copy(resumed), null);
  assert.equal(initial.ply, 0);
});

test("sessions limit work, prioritize misses and reject broken checkpoints", () => {
  const session = newSession(endgames, { [endgames[1].key]: { missed: true } }, 1, true);
  assert.deepEqual(session.queue, [endgames[1]]);
  assert.equal(newSession(endgames, {}, 5, true), null);
  assert.throws(() => newSession(endgames, {}, 21));
  for (const change of [
    { ply: 1 },
    { ply: 2 },
    { ply: -2 },
    { total: 21 },
    { missed: 1 },
    { queue: [{ ...endgames[0], line: ["a1a7", "h8h9", "a7a8"] }] },
  ])
    assert.equal(restoreSession({ ...session, ...change }), null);
});

test("piece boards distinguish underpromotion while occupancy boards request a choice", () => {
  const item = endgames[2];
  const game = new Chess(item.fen);
  game.move("c8=R");
  const actual = game.fen().split(" ")[0];
  assert.deepEqual(boardMoves(item.fen, { actual }), ["c7c8r"]);
  const occupied = [...squares(actual)].map((p) => (p === " " ? "0" : "1")).join("");
  assert.deepEqual(boardMoves(item.fen, { occupied }).sort(), ["c7c8b", "c7c8n", "c7c8q", "c7c8r"]);
});

import {
  fetchLichess,
  lichessSource,
  noteId,
  parserText,
  previewChapter,
} from "../../crates/web/assets/pgn.js";

test("Lichess share links become fixed public export URLs without private suffixes", () => {
  const game = {
    name: "lichess-abCD1234",
    url: "https://lichess.org/game/export/abCD1234?opening=true",
  };
  for (const path of [
    "abCD1234",
    "abCD1234/white#12",
    "game/abCD1234/black/",
    "abCD1234zz99?secret=ignored",
    "game/export/abCD1234",
  ])
    assert.deepEqual(lichessSource(`https://lichess.org/${path}`), game);
  assert.deepEqual(lichessSource(" lichess.org/study/Study123/Chptr456#7 "), {
    name: "lichess-Study123-Chptr456",
    url: "https://lichess.org/api/study/Study123/Chptr456.pgn?orientation=true",
  });
  assert.equal(
    lichessSource("lichess.org/study/Study123").url,
    "https://lichess.org/api/study/Study123.pgn?orientation=true",
  );
  for (const link of [
    "http://lichess.org/abCD1234",
    "https://lichess.org.example/abCD1234",
    "https://lichess.org@localhost/abCD1234",
    "https://example.net/study/Study123",
    "https://lichess.org/study/Study123/invalid",
    "https://lichess.org/study/Study123/../abcd1234",
    "lichess.org/abcdefg%2F",
    "lichess.org/study/abCD1234/delete",
  ])
    assert.throws(() => lichessSource(link), { id: "lichess-link-invalid" });
});

const lichessStudy =
  '[Event "Book"]\n[ChapterName "Début"]\n\n1. e4 {Plan} { [%cal Ge2e4] } e5 (1... c5 $1 {Sicilian}) 2. Nf3 *';

test("Lichess preview keeps the raw PGN and the editor sees adjacent notes and branches", () => {
  const item = previewChapter(lichessStudy);
  assert.equal(item.raw, lichessStudy);
  assert.equal(item.title, "Début");
  assert.equal(item.moves, "e4 e5 Nf3");
  assert.equal(item.problem, null);
  const e4 = readStudy(item.raw)[0].root.children[0];
  assert.match(e4.comment, /Plan.*\[%cal Ge2e4\]/);
  assert.equal(e4.children[1].comment, "Sicilian");
  assert.equal(e4.children[1].marks.trim(), "$1");
  assert.equal([...mainLine(item.raw)].length, 3);
  assert.equal(parserText('[Event "} {"]\n\n1. e4 {A} {B} *'), '[Event "} {"]\n\n1. e4 {A B} *');
  assert.equal(previewChapter('[Event "Intro"]\n\n{About} *').problem, "no-moves");
  assert.equal(
    previewChapter('[Event "A"]\n[SetUp "1"]\n[FEN "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1"]\n\n1. e4 *')
      .custom,
    true,
  );
  assert.ok(previewChapter('[Variant "Crazyhouse"]\n\n1. e4 *').problem);
  assert.ok(previewChapter('[Event "Illegal"]\n\n1. e5 *').problem);
  assert.ok(previewChapter("a".repeat(256 * 1024)).problem);
});

const publicStudy = lichessSource("lichess.org/study/Study123");
const pgnHeaders = { "Content-Type": "application/x-chess-pgn; charset=utf-8" };
test("study PGN streams decode split UTF-8 without sending board credentials", async (t) => {
  const data = new TextEncoder().encode(`${lichessStudy}\r\n\r\n${lichessStudy}`);
  const cut = data.indexOf(195) + 1;
  const { signal } = new AbortController();
  t.mock.method(globalThis, "fetch", async (url, options) => {
    assert.equal(url, publicStudy.url);
    assert.deepEqual(options.headers, { Accept: "application/x-chess-pgn" });
    assert.equal(options.credentials, "omit");
    assert.equal(options.referrerPolicy, "no-referrer");
    assert.equal(options.redirect, "error");
    assert.equal(options.signal, signal);
    return new Response(
      new ReadableStream({
        start(c) {
          c.enqueue(data.slice(0, cut));
          c.enqueue(data.slice(cut));
          c.close();
        },
      }),
      { headers: pgnHeaders },
    );
  });
  const result = await fetchLichess(publicStudy, signal);
  assert.deepEqual(
    result.map((e) => e.raw),
    [lichessStudy, lichessStudy],
  );
});

test("Lichess rejects private, missing, oversized or non-PGN replies before saving", async (t) => {
  const { signal } = new AbortController();
  let reply;
  t.mock.method(globalThis, "fetch", () => reply);
  for (const status of [401, 403, 404, 503, 200]) {
    reply = new Response("<html>login</html>", { status });
    await assert.rejects(fetchLichess(publicStudy, signal), { id: "lichess-private" });
  }
  for (const body of ["x".repeat(2 * 1024 * 1024 + 1), `${lichessStudy}\n\n`.repeat(129)]) {
    reply = new Response(body, { headers: pgnHeaders });
    await assert.rejects(fetchLichess(publicStudy, signal), { id: "lichess-too-long" });
  }
  const controller = new AbortController();
  controller.abort();
  await assert.rejects(fetchLichess(publicStudy, controller.signal), {
    name: "AbortError",
  });
});

test("Lichess rate limits block retries, including other links, until Retry-After", async (t) => {
  let now = Date.now();
  t.mock.method(Date, "now", () => now);
  const mock = t.mock.method(
    globalThis,
    "fetch",
    async () => new Response("", { status: 429, headers: { "Retry-After": "120" } }),
  );
  const { signal } = new AbortController();
  await assert.rejects(fetchLichess(publicStudy, signal), { id: "lichess-busy" });
  now += 61000;
  await assert.rejects(fetchLichess(lichessSource("lichess.org/ABCD1234"), signal), {
    id: "lichess-busy",
  });
  assert.equal(mock.mock.callCount(), 1);
  now += 60000;
  mock.mock.mockImplementation(async () => new Response(lichessStudy, { headers: pgnHeaders }));
  assert.equal((await fetchLichess(publicStudy, signal)).length, 1);
});

test("the page asks at once for every module it needs", async () => {
  const assets = new URL("../../crates/web/assets/", import.meta.url);
  const needed = new Set(["/app.js"]);
  for (const path of needed) {
    const script = await readFile(new URL(`.${path}`, assets), "utf8");
    for (const [, name] of script.matchAll(/^(?:import|export)\b[^;]*?\bfrom "(\.[^"]+)";/gm))
      needed.add(new URL(name, `http://page${path}`).pathname);
  }
  needed.delete("/app.js");
  const page = await readFile(new URL("index.html", assets), "utf8");
  const asked = Array.from(
    page.matchAll(/<link rel="modulepreload" href="([^"]+)" \/>/g),
    ([, path]) => path,
  );
  assert.deepEqual(asked, [...new Set(asked)]);
  assert.deepEqual(asked.toSorted(), [...needed].sort());
});
