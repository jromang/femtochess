import assert from "node:assert/strict";
import { test } from "node:test";

export const bookDefaults = { bookSelection: "weighted", bookMinimum: 0, bookMoves: null };

export function checkBooks(open) {
  test("the new game keeps each opening book's own selection", async (t) => {
    const page = await open(t);
    await page.click("{new-game}");
    await page.fill("{opponent}", "Strong");
    await page.fill("{book-choice}", "highest");
    await page.fill("{book-minimum}", "20");
    await page.fill("{book-moves}", "6");
    await page.fill("{book}", "b.bin");
    assert.equal(page.field("{book-choice}").value, "weighted");
    assert.equal(page.field("{book-minimum}").value, "0");
    assert.equal(page.field("{book-moves}").value, "");
    await page.fill("{book}", "a.bin");
    await page.click("{start}");
    const { profile } = page.device.actions.at(-1);
    assert.equal(profile.bookSelection, "highest");
    assert.equal(profile.bookMinimum, 20);
    assert.equal(profile.bookMoves, 6);
  });
}
