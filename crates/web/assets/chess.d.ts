// crates/web/assets/chess.js, as tools/web/vendor.mjs makes it.
export { Chess, Move, type Square } from "chess.js";

/** A move of a game's text, its notes, and what follows: the next move, then its alternatives. */
export interface PgnNode {
  move: string;
  suffix?: string[];
  nag?: string[];
  comment?: string;
  variations: PgnNode[];
}

export function parsePgn(text: string): {
  headers: Record<string, string>;
  root: Omit<PgnNode, "move">;
  result?: string;
};
