import { choose, node, wrap } from "../dom.js";
import { t } from "../locale.js";

/** @import { BookOptions } from "../api-types.d.ts" */

/** @type {BookOptions} */
export const defaultPlay = { bookSelection: "weighted", bookMinimum: 0, bookMoves: null };

/** Keep custom settings from an edited card even if the preset list omits them.
 * @param {number[]} presets
 * @param {number | null} value
 * @param {string} unit
 * @returns {[number, string][]}
 */
function options(presets, value, unit) {
  if (value !== null && !presets.includes(value)) presets.push(value);
  return presets.sort((a, b) => a - b).map((n) => [n, String(n) + unit]);
}

/**
 * @param {BookOptions} play
 * @param {(play: BookOptions) => unknown} change
 */
export function bookChoices(play, change) {
  const updated = () =>
    change({
      bookSelection: selection.select.value === "highest" ? "highest" : "weighted",
      bookMinimum: Number(minimum.select.value),
      bookMoves: moves.select.value === "" ? null : Number(moves.select.value),
    });
  const selection = choose(
    t("book-choice"),
    [
      ["weighted", t("book-weighted")],
      ["highest", t("book-highest")],
    ],
    play.bookSelection,
    updated,
  );
  const minimum = choose(
    t("book-minimum"),
    options([0, 5, 10, 15, 20, 25, 30, 40, 50, 60, 75, 100], play.bookMinimum, "%"),
    play.bookMinimum,
    updated,
  );
  const moves = choose(
    t("book-moves"),
    [
      ["", t("book-unlimited")],
      ...options([1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 25, 30, 40], play.bookMoves, ""),
    ],
    play.bookMoves ?? "",
    updated,
  );
  return wrap(
    "div",
    "",
    selection.label,
    minimum.label,
    moves.label,
    node("p", t("book-scope"), "muted"),
  );
}
