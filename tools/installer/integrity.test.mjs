// The page flashes the firmware and writes the card: whatever script it runs gets the serial port
// and the files. These checks hold its scripts to its own site and to the versions of
// vendor/vendor.json, and the published site to the files the pages need. test.mjs runs them.

import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "../..");
const vendor = JSON.parse(readFileSync(join(here, "vendor/vendor.json"), "utf8"));
const pages = ["index.html", "vintage/index.html", "voice/index.html"];
const digest = (algorithm, bytes) => createHash(algorithm).update(bytes).digest("base64");
const read = (path) => readFileSync(join(here, path), "utf8");

function temporary(t) {
  const folder = mkdtempSync(join(tmpdir(), "femtochess-installer-"));
  t.after(() => rmSync(folder, { recursive: true }));
  return folder;
}

/** What a page or a module loads, as written in it. */
function references(path, text) {
  const patterns = path.endsWith(".html")
    ? [/<(?:script|img)\b[^>]*?\ssrc="([^"]+)"/g, /<link\b[^>]*?\shref="([^"]+)"/g, /\bfrom\s*"([^"]+)"/g]
    : [
        /\b(?:import|export)\b[^"'`;()]*?\bfrom\s*["']([^"']+)["']/g,
        /\bimport\s*\(?\s*["']([^"']+)["']/g,
        /\bfetch\(\s*["']([^"']+)["']/g,
        /\bnew URL\(\s*["']([^"']+)["'],\s*import\.meta\.url/g,
        /\.src\s*=\s*["']([^"']+)["']/g,
      ];
  return patterns.flatMap((pattern) => [...text.matchAll(pattern)].map((match) => match[1]));
}

/** Every file that `pages` load from the site in `folder`, and every address elsewhere. */
function loaded(folder, pages) {
  const files = new Set();
  const remote = new Set();
  const queue = [...pages];
  while (queue.length) {
    const path = queue.pop();
    if (files.has(path)) continue;
    files.add(path);
    if (!/\.(html|js)$/.test(path) || !existsSync(join(folder, path))) continue;
    for (const reference of references(path, readFileSync(join(folder, path), "utf8"))) {
      if (/^([a-z]+:|\/\/)/i.test(reference)) remote.add(reference);
      else queue.push(relative(folder, resolve(folder, dirname(path), reference)));
    }
  }
  return { files, remote };
}

/** The page's content security policy: each directive's sources. */
function policy(page) {
  const [, content] = /<meta http-equiv="Content-Security-Policy" content="([^"]+)">/.exec(read(page));
  return new Map(content.split(";").map((directive) => {
    const [name, ...sources] = directive.trim().split(/\s+/);
    return [name, sources];
  }));
}

test("the vendored files are those of the manifest", () => {
  const listed = vendor.libraries.flatMap((library) => library.files);
  const present = readdirSync(join(here, "vendor"), { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(join(here, "vendor"), join(entry.parentPath, entry.name)));
  assert.deepEqual(present.sort(), ["vendor.json", ...listed.map((file) => file.path)].sort());
  for (const { path, size, sha256 } of listed) {
    const bytes = readFileSync(join(here, "vendor", path));
    assert.equal(bytes.length, size, path);
    assert.equal(createHash("sha256").update(bytes).digest("hex"), sha256, path);
  }
  for (const { name, version, source, licence, files } of vendor.libraries) {
    assert.ok(licence, name);
    assert.ok(source.endsWith(`-${version}.tgz`), name);
    assert.ok(files.some((file) => file.path.endsWith("/LICENSE")), name);
  }
});

test("the vendored files are npm's", { skip: !process.env.FEMTOCHESS_ONLINE }, async (t) => {
  for (const { name, source, integrity, files } of vendor.libraries) {
    const folder = temporary(t);
    const archive = Buffer.from(await (await fetch(source)).arrayBuffer());
    assert.equal(`sha512-${digest("sha512", archive)}`, integrity, name);
    writeFileSync(join(folder, "package.tgz"), archive);
    execFileSync("tar", ["xzf", "package.tgz"], { cwd: folder });
    for (const { path, from } of files.filter((file) => file.from)) {
      assert.ok(readFileSync(join(folder, from)).equals(readFileSync(join(here, "vendor", path))), path);
    }
  }
  for (const { name, source, integrity } of vendor.remote) {
    assert.equal(`sha384-${digest("sha384", Buffer.from(await (await fetch(source)).arrayBuffer()))}`, integrity, name);
  }
});

test("the only script from elsewhere is the manifest's, with its hash", () => {
  const { remote } = loaded(here, pages);
  assert.deepEqual([...remote], vendor.remote.map((library) => library.source));
  for (const { source, integrity } of vendor.remote) {
    assert.ok(read("sources.js").includes(`script.src = "${source}";\n    script.integrity = "${integrity}";`), source);
  }
});

test("each page's policy lets it run its own scripts alone", () => {
  for (const page of pages) {
    const directives = policy(page);
    assert.deepEqual(directives.get("default-src"), ["'none'"], page);
    assert.deepEqual(directives.get("base-uri"), ["'none'"], page);
    const inline = [...read(page).matchAll(/<script\b(?![^>]*\ssrc=)[^>]*>(.*?)<\/script>/gs)]
      .map(([, script]) => `'sha256-${digest("sha256", script)}'`);
    const remote = page === "index.html" ? vendor.remote.map((library) => library.source) : [];
    assert.deepEqual(directives.get("script-src"), ["'self'", ...inline, ...remote], page);
    // A policy in a <meta> does not cover what comes before it.
    const html = read(page);
    assert.ok(html.indexOf("Content-Security-Policy") < html.search(/<(script|link|style)\b/), page);
  }
});

test("the published site has every file its pages load", (t) => {
  for (const workflow of ["installer.yml", "installer-page.yml"]) {
    const text = readFileSync(join(root, ".github/workflows", workflow), "utf8");
    const folder = temporary(t);
    symlinkSync(join(root, "tools"), join(folder, "tools"));
    mkdirSync(join(folder, "site"));
    // The workflow's own commands. The firmware comes from the release.
    const commands = text.split("\n").map((line) => line.trim())
      .filter((line) => /^(cp (-R )?tools\/installer\/(?!firmware)|mkdir site\/voice$|python3 tools\/installer\/vintage\/build\.py)/.test(line))
      .map((line) => line.replace(/ --tag "\S+"/, ""));
    execFileSync("bash", ["-euc", commands.join("\n")], { cwd: folder, stdio: "pipe" });
    const { files } = loaded(join(folder, "site"), pages);
    const missing = [...files].filter((file) => !existsSync(join(folder, "site", file)));
    // The page's refresh takes the catalogues from the stable release's tag.
    const released = /for name in ([\w. -]+); do\s+git show /.exec(text)?.[1].split(" ") ?? [];
    assert.deepEqual(missing.sort(), ["firmware/manifest.json", ...released].sort(), workflow);
    for (const file of ["index.html", "installer.js", "vendor/esp-web-tools/esp32p4-o74i42i3.js",
      "vendor/webtorrent/webtorrent.min.js", "voice/worklet.js", "vintage/messages.js"]) {
      assert.ok(files.has(file), `${workflow}: ${file}`);
    }
  }
});
