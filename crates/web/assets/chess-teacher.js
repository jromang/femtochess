import { maxPlies, puzzle } from "./puzzles.js";

// The Novag has a table of exercises instead of an engine. Keep it out of the
// opponent catalogue and only decode a verified copy in the player's browser.
export const teacherRom = {
  set: "chesstea",
  name: "Novag Chess Teacher",
  size: 32768,
  crc32: "3ff73fd6",
  sha256: "8150b7834c9023fd157f460109fb28e661eb92a269af0ff3fa9eb52b729dd9f8",
};

/** @param {number} code */
function square(code) {
  if (code & 0x88) throw Error("Invalid square");
  return "abcdefgh"[code >> 4] + (1 + (code & 7));
}

/** @param {Uint8Array} pieces */
function placement(pieces) {
  const cells = Array(64).fill("1");
  for (const [i, code] of pieces.entries()) {
    if (code === 255) continue;
    if (code & 0x88) throw Error("Invalid piece location");
    const index = (7 - (code & 7)) * 8 + (code >> 4);
    if (cells[index] !== "1") throw Error("Two pieces on one square");
    cells[index] = "KQRRBBNNPPPPPPPPkqrrbbnnpppppppp"[i];
  }
  const ranks = [];
  for (let i = 0; i < 64; i += 8)
    ranks.push(
      cells
        .slice(i, i + 8)
        .join("")
        .replace(/1+/g, (run) => String(run.length)),
    );
  return ranks.join("/");
}

/**
 * The table in version 1.18 has two lists of 16 pieces and a variable-length
 * solution per diagram. A null first move gives Black the first decision.
 * @param {Uint8Array} table
 */
export function teacherProblems(table) {
  const problems = [];
  let number = 0;
  for (let at = 0; at < table.length; ) {
    number++;
    const start = at + 32;
    const end = table.indexOf(255, start);
    if (end < start || (end - start) % 2 || end - start > (maxPlies + 1) * 2)
      throw Error("Invalid record");
    const black = end > start && table[start] === 0 && table[start + 1] === 0;
    const line = [];
    for (let i = start + (black ? 2 : 0); i < end; i += 2) {
      const from = table[i];
      line.push(square(from & 127) + square(table[i + 1]) + (from & 128 ? "q" : ""));
    }
    // The session finishes at the last decision. Some examples include
    // a final automatic reply. Seven diagrams have no decision at all.
    if (line.length % 2 === 0) line.pop();
    if (line.length) {
      const fen = `${placement(table.subarray(at, start))} ${black ? "b" : "w"} - - 0 1`;
      problems.push({ ...puzzle(fen, line.join(" ")), number });
    }
    at = end + 1;
  }
  return problems;
}

/** @param {Uint8Array} bytes */
export function teacherCollection(bytes) {
  if (bytes.length !== teacherRom.size) throw Error("Invalid image size");
  return teacherProblems(bytes.subarray(0x5f30));
}
