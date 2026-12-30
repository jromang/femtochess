import assert from "node:assert/strict";
import { test } from "node:test";
import { watching } from "./device.mjs";
import { Page } from "./page.mjs";

test("the scoresheet follows a reply from announcement to confirmation and back to replay", async (t) => {
  const page = await Page.open();
  t.after(() => page.close());
  assert.ok(page.$("#scoresheet").hidden);
  await page.click("{scoresheet}");
  page.says(".score-history", "{white}", "{black}", "{no-moves}");
  const first = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR";
  const second = "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR";
  page.device.pgn = '[White "A"]\n\n1. e4 *';
  page.device.push({
    ply: 1,
    fen: `${first} b KQkq - 0 1`,
    last: "e4",
    phase: "move",
    pending: "e5",
    actual: first,
    expected: second,
  });
  await page.settle();
  page.says(".latest", "1…", "e5", "{phase-move}");
  assert.equal(page.text(".score-history .active"), "e4");
  assert.equal(page.$$(".score-history .moves button").length, 1);
  assert.match(page.text(".corrections"), /e5/);
  page.device.drop();
  page.device.pgn = '[White "A"]\n\n1. e4 e5 *';
  page.device.push({
    ply: 2,
    fen: `${second} w KQkq - 0 2`,
    last: "e5",
    phase: "turn",
    pending: null,
    actual: second,
    running: 0,
    clock: [61000, 5000],
  });
  await page.advance(3600);
  page.says(".latest", "1…", "e5", "{phase-turn}");
  assert.equal(page.text(".score-history .active"), "e5");
  assert.equal(page.text(".side.running b"), "0:59");
  assert.equal(page.text(".side:not(.running) b"), "0:05");
  await page.click("{chessboard}");
  assert.equal(page.text("#panel .moves .active"), "e5");
  assert.equal(page.text(".side.running b"), "0:59");
  assert.equal(page.text(".side:not(.running) b"), "0:05");
  assert.deepEqual(page.device.actions, []);
  await page.click("{scoresheet}");
  await page.click("e4", ".score-history");
  assert.ok(page.$("#scoresheet").hidden);
  assert.ok(page.$('#board [data-square="e4"][data-piece="P"]'));
  await page.click("{play}");
  page.says(".latest", "e5");
  assert.deepEqual(page.warnings, []);
});

test("the scoresheet keeps the move number of a game starting with Black", async (t) => {
  const page = await Page.open({ storage: { playView: "scoresheet" } });
  t.after(() => page.close());
  const start = "4k3/8/8/8/8/8/8/R3K3 b - - 0 42";
  page.device.pgn = `[SetUp "1"]\n[FEN "${start}"]\n\n42... Kd7 43. Ra7+ *`;
  page.device.push({
    fen: "8/R2k4/8/8/8/8/8/4K3 b - - 2 43",
    ply: 2,
    last: "Ra7+",
    phase: "thinking",
  });
  await page.settle();
  page.says(".latest", "43.", "Ra7+", "{phase-thinking}");
  page.says(".score-history", "42.", "Kd7", "43.", "Ra7+");
  assert.equal(page.text(".score-history .active"), "Ra7+");
  page.device.push({ online: true });
  await page.settle();
  assert.ok(page.$("#scoresheet").hidden);
  assert.equal(page.button("{scoresheet}"), undefined);
  assert.deepEqual(page.warnings, []);
});

test("a saved scoresheet cannot expose the game record to a spectator", async (t) => {
  const page = await Page.open({ hash: watching, storage: { playView: "scoresheet" } });
  t.after(() => page.close());
  assert.ok(page.$("#scoresheet").hidden);
  assert.equal(page.button("{scoresheet}"), undefined);
  assert.deepEqual(page.device.log, []);
  assert.deepEqual(page.warnings, []);
});
