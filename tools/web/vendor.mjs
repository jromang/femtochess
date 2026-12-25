// Builds the third-party files of crates/web/assets from their packages, whose versions and hashes
// package-lock.json pins. `--check` compares instead of writing.
import { readFile, writeFile } from "node:fs/promises";
import { build } from "esbuild";

const folder = import.meta.dirname;
const packages = `${folder}/node_modules`;
const assets = new URL("../../crates/web/assets/", import.meta.url);

/** One minified module with what `source` exports. */
async function bundle(name, licence, source) {
  const { version } = JSON.parse(await readFile(`${packages}/${name}/package.json`, "utf8"));
  const { outputFiles } = await build({
    stdin: { contents: source, resolveDir: folder },
    banner: { js: `/*! ${name} ${version}, ${licence} */` },
    bundle: true,
    format: "esm",
    legalComments: "none",
    minify: true,
    target: "es2022",
    write: false,
  });
  return Buffer.from(outputFiles[0].contents);
}
const copy = (path) => readFile(`${packages}/${path}`);

const files = {
  // The package keeps its PGN parser to itself: ours comes from the same sources.
  "chess.js": bundle(
    "chess.js",
    "© 2025 Jeff Hlywa, BSD-2-Clause (chess.LICENSE)",
    `export { Chess } from "${packages}/chess.js/src/chess.ts";
     export { parse as parsePgn } from "${packages}/chess.js/src/pgn.js";`,
  ),
  "chess.LICENSE": copy("chess.js/LICENSE"),
  "hash.min.js": bundle(
    "@noble/hashes",
    "© 2022 Paul Miller, MIT (hash.LICENSE)",
    'export { sha256 } from "@noble/hashes/sha2.js";',
  ),
  "hash.LICENSE": copy("@noble/hashes/LICENSE"),
  "simple.min.css": copy("simpledotcss/simple.min.css"),
  "simple.LICENSE": copy("simpledotcss/LICENSE"),
};

let stale = 0;
for (const [name, content] of Object.entries(files)) {
  const [wanted, path] = [await content, new URL(name, assets)];
  if (!process.argv.includes("--check")) await writeFile(path, wanted);
  else if (!wanted.equals(await readFile(path))) {
    console.error(`${name} is not what its package gives: run tools/web/vendor.mjs`);
    stale++;
  }
}
process.exitCode = stale ? 1 : 0;
