import assert from "node:assert/strict";
import { test } from "node:test";
import { Chess } from "../../crates/web/assets/chess.js";
import { defaults, Match } from "../../crates/web/assets/duel.js";

const start = { ...defaults, lines: "" };
const names = { microchess: "A", turochamp: "B" };

test("each opening is free and repeated with the colours swapped", () => {
  const match = new Match(defaults);
  assert.equal(match.rounds.length, 6);
  const position = match.current.request();
  assert.equal(position.openingPlies, 5);
  assert.equal(position.machine, "turochamp");
  assert.equal(position.moves, "e2e4 e7e5 g1f3 b8c6 f1c4");
  match.record({ best: null, elapsedMs: 1 });
  assert.deepEqual(match.current.request(), { ...position, machine: "microchess" });
  match.record({ best: null, elapsedMs: 1 });
  assert.notEqual(match.current.request().moves, position.moves);
  assert.deepEqual(
    match.standings().map((s) => s.points),
    [1, 1],
  );
});

test("replay reconstructs both clocks, the opponent to move and the unfinished PGN", () => {
  const match = new Match(start);
  match.record({ best: "f2f3", elapsedMs: 3100 });
  match.record({ best: "e7e5", elapsedMs: 15 });
  const resumed = Match.restore(JSON.parse(JSON.stringify(match.sheet())));
  assert.deepEqual(resumed.current.left, { w: 178900, b: 181985 });
  assert.deepEqual(resumed.current.request(), match.current.request());
  assert.equal(resumed.finished, 0);
  assert.match(resumed.pgn(names, "Test"), /1\. f3 e5 \*/);
  resumed.record({ best: "g2g4", elapsedMs: 2 });
  resumed.record({ best: "d8h4", elapsedMs: 1 });
  assert.equal(resumed.finished, 1);
  assert.deepEqual(resumed.standings()[0], { machine: "turochamp", points: 1 });
  assert.equal(resumed.current.left.w, 180000);
  resumed.record({ best: "e2e4", elapsedMs: 180000 });
  assert.equal(resumed.done, true);
  assert.equal(resumed.current.outcome.reason, "duel-flag");
  assert.equal(resumed.current.left.w, 0);
  assert.deepEqual(
    resumed.standings().map((s) => s.points),
    [1, 1],
  );
  const games = resumed
    .pgn(names, "Test")
    .trim()
    .split(/\n\n(?=\[Event)/);
  assert.equal(games.length, 2);
  for (const [i, pgn] of games.entries()) {
    const game = new Chess();
    game.loadPgn(pgn);
    const headers = game.getHeaders();
    assert.equal(headers.Round, String(i + 1));
    assert.equal(headers.TimeControl, "180+2");
    assert.equal(headers.White, i ? "B" : "A");
    assert.equal(headers.Result, "0-1");
    assert.equal(game.history().length, i ? 0 : 4);
  }
  assert.deepEqual(Match.restore(resumed.sheet()).standings(), resumed.standings());
});

test("a repeated position survives a restart and awards half a point each", () => {
  let match = new Match(start);
  for (let i = 0; i < 2; i++) {
    match = Match.restore(match.sheet());
    for (const best of ["g1f3", "g8f6", "f3g1", "f6g8"]) match.record({ best, elapsedMs: 12 });
  }
  assert.equal(match.finished, 1);
  assert.deepEqual(
    match.standings().map((s) => s.points),
    [0.5, 0.5],
  );
});

test("a diagram with Black to play is preserved in PGN", () => {
  const fen = "7k/8/8/8/8/8/p7/7K b - - 0 42";
  const match = new Match({ ...start, fen });
  assert.equal(match.current.request().machine, "turochamp");
  match.record({ best: "a2a1q", elapsedMs: 123 });
  const game = new Chess();
  game.loadPgn(match.pgn(names, "Test"));
  assert.equal(game.getHeaders().FEN, fen);
  assert.deepEqual(game.history(), ["a1=Q+"]);
});

test("corrupt or oversized sheets and illegal moves cannot manufacture points", () => {
  const bad = { id: "invalid-record" };
  for (const turns of [
    [{ best: "e2e5", elapsedMs: 2 }],
    [{ best: "e2e4q", elapsedMs: 2 }],
    [{ best: null, elapsedMs: -1 }],
    [{ best: null, elapsedMs: Infinity }],
    Array(3).fill({ best: null, elapsedMs: 1 }),
    Array(2000).fill({ best: null, elapsedMs: 1 }),
  ])
    assert.throws(() => Match.restore({ setup: start, turns }), bad);
  assert.throws(() => new Match({ ...start, lines: "e5" }), { id: "invalid-moves" });
  assert.throws(() => new Match({ ...start, lines: "e4\ne4\ne4\ne4" }), { id: "invalid-moves" });
  assert.throws(() => new Match({ ...start, fen: "x" }), { id: "invalid-position" });
  assert.throws(() => new Match({ ...start, lines: "f3 e5 g4 Qh4#" }), { id: "game-over" });
});
