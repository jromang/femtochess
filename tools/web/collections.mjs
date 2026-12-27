import { Device } from "./device.mjs";

export const GAMES =
  '[White "Alice"]\n[Black "Bob"]\n[Result "1-0"]\n[ECO "C20"]\n\n1. e4 {Better: d4} (1. d4) e5 2. Nf3 1-0\n\n' +
  '[White "Leo"]\n[Black "Alice"]\n[Result "0-1"]\n\n1. d4 d5 0-1';

export const STUDY =
  '[Event "Italian"]\n[Orientation "white"]\n\n1. e4 e5 (1... c5 {Sicilian}) 2. Nf3 *\n\n' +
  '[Event "French"]\n\n1. e4 e6 2. d4 *';

export function withGames(...texts) {
  const device = new Device();
  for (const [i, text] of texts.entries()) device.games.set(`game${i}.pgn`, Buffer.from(text));
  return device;
}

export function withStudy(text = STUDY) {
  const device = new Device();
  device.repertoires.set("study.pgn", Buffer.from(text));
  return device;
}
