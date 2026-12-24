// What is read, in which order, and the files made of it: plain functions, tested with Node.
import { zip } from "../installer.js";

export const LISTS = ["A", "B", "C", "D"];
/** The forum takes 10 MB a file (10,240 KB). */
export const LIMIT = 10_000_000;

/** The lines to read in a language, `list` of the moves: { part, text, kind }. `kind`: "line",
 * "own" (in the reader's words), "talk" or "silence". */
export function script(lines, list) {
  const part = (n, texts, kind = "line") => texts.map((text) => ({ part: n, text, kind }));
  return [
    ...part(0, lines.words),
    ...part(1, lines.commands),
    ...part(1, lines.own, "own"),
    ...part(2, lines.lists[list]),
    ...part(3, lines.femto),
    ...part(4, [lines.talk], "talk"),
    ...part(5, [""], "silence"),
  ];
}

/** How a line with digits is said: "f3" is "f three"; nothing when it is as written. */
export function said(text, digits) {
  const words = text.replace(/([a-h])?([1-8])/g, (_, file, digit) =>
    `${file ? `${file} ` : ""}${digits[digit - 1]}`);
  return words === text ? "" : words;
}

/** A text for a file's name: "dame Charlie 5" is "dame-charlie-5". */
export function slug(text) {
  const plain = text.normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/ß/g, "ss");
  return plain.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 40);
}

/** The files to send, each under the forum's limit: one, or several when the reader took their
 * time. `sounds[i]` is line i's FLAC. */
export function archives({ session, lines, sounds, agreement }, limit = LIMIT) {
  const name = `${session.language}-${slug(session.nickname) || "voice"}-${session.list}`;
  const encode = (text) => new TextEncoder().encode(text);
  const files = sounds.map((bytes, i) => {
    const label = slug(lines[i].text) || lines[i].kind;
    return { path: `${name}/${String(i + 1).padStart(3, "0")}-${label}.flac`, bytes };
  });
  const told = {
    ...session,
    lines: lines.map(({ part, text, kind }, i) => ({
      file: files[i].path.split("/")[1],
      part: part + 1,
      kind,
      text,
    })),
  };
  const about = [
    { path: `${name}/session.json`, bytes: encode(`${JSON.stringify(told, null, 2)}\n`) },
    { path: `${name}/agreement.txt`, bytes: encode(agreement) },
  ];
  const cost = ({ path, bytes }) => bytes.length + 2 * path.length + 80;
  const start = about.reduce((n, file) => n + cost(file), 100);
  const groups = [[]];
  let size = start;
  for (const file of files) {
    if (size + cost(file) > limit && groups.at(-1).length) {
      groups.push([]);
      size = start;
    }
    groups.at(-1).push(file);
    size += cost(file);
  }
  return groups.map((group, i) => ({
    name: groups.length > 1 ? `${name}-${i + 1}.zip` : `${name}.zip`,
    bytes: zip([...about, ...group]),
  }));
}
