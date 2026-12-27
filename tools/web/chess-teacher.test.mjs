import assert from "node:assert/strict";
import { test } from "node:test";
import { teacherCollection, teacherProblems } from "../../crates/web/assets/chess-teacher.js";
import { attempt, newSession, restoreSession } from "../../crates/web/assets/puzzles.js";

// Synthetic records with both kings and one pawn.
function diagram() {
  const pieces = new Uint8Array(32).fill(255);
  pieces[0] = 0x40;
  pieces[16] = 0x47;
  return pieces;
}

test("the teacher keeps diagram numbers and hands a black promotion to training", () => {
  const pieces = diagram();
  pieces[24] = 0x11;
  const table = Uint8Array.of(...diagram(), 255, ...pieces, 0, 0, 0x91, 0x10, 255);
  const [item] = teacherProblems(table);
  assert.equal(item.number, 2);
  const session = restoreSession(newSession([item], {}, 1));
  assert.equal(attempt(session, "b2b1r").right, false);
  assert.equal(attempt(session, "b2b1q").done, true);
  assert.equal(attempt(session, "b2b1q").grade, true);
});

test("a demonstration reply is not another question", () => {
  const pieces = diagram();
  pieces[8] = 0x11;
  const [item] = teacherProblems(Uint8Array.of(...pieces, 0x11, 0x13, 0x47, 0x46, 255));
  assert.deepEqual(item.line, ["b2b4"]);
});

test("truncated images, missing terminators and off-board moves are rejected", () => {
  assert.throws(() => teacherCollection(new Uint8Array(1)));
  assert.throws(() => teacherProblems(Uint8Array.of(...diagram(), 0x40)));
  assert.throws(() => teacherProblems(Uint8Array.of(...diagram(), 0x40, 0x48, 255)));
});
