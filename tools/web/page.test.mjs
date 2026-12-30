// page.mjs opens the scripts over the board in device.mjs. Run `npm ci --prefix tools/web` first.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { test } from "node:test";
import { refusals } from "../../crates/web/assets/errors.js";
import { crc32, zip } from "../installer/roms.js";
import { GAMES, STUDY, withGames, withStudy } from "./collections.mjs";
import { checkConnections } from "./connections.mjs";
import { Device, START, watching } from "./device.mjs";
import { checkDiagnostics } from "./diagnostics.mjs";
import { Page } from "./page.mjs";
import "./pairing.test.mjs";
import "./vintage.test.mjs";
import { bookDefaults, checkBooks } from "./books.mjs";

/** A page, closed with the test, which fails for any error but those of `page.expected`. */
async function open(t, options) {
  const page = await Page.open(options);
  t.after(() => {
    page.close();
    assert.deepEqual(
      page.warnings.map((words) => words.at(-1)?.id ?? words),
      page.expected,
    );
  });
  return page;
}

const occupied = (placement) =>
  placement
    .replaceAll("/", "")
    .replace(/\d/g, (n) => "0".repeat(+n))
    .replace(/[a-z]/gi, "1");

// ---- Pairing and the live game ----
test("only the last of several views asked for at once is drawn", async (t) => {
  const page = await open(t, { device: withGames(GAMES) });
  for (const view of ["{games}", "{vintage}", "{games}"]) page.button(view).click();
  await page.settle();
  assert.equal(page.$$("#page > h2").length, 1);
  assert.equal(page.$$("#page > .row").length, 1);
  assert.equal(page.$$("article").length, 2);
  page.button("{settings}").click();
  page.button("{play}").click();
  await page.settle();
  assert.ok(page.button("{new-game}"));
  assert.equal(page.$$("article").length, 0);
});

test("pairing opens the game, and only once with a wrong code", async (t) => {
  const page = await open(t, { hash: "" });
  page.expected = ["wrong-pin"];
  assert.ok(page.shown(page.$("#pair")));
  assert.equal(page.$("#nav").hidden, true);
  await page.fill(page.$("#code"), "9999999999");
  page.$("#pair").onsubmit(new page.window.Event("submit"));
  await page.settle();
  assert.ok(page.shown(page.$("#pair")));
  page.says("#notice", "{wrong-pin}");
  await page.fill(page.$("#code"), "0123456789");
  page.$("#pair").onsubmit(new page.window.Event("submit"));
  await page.settle();
  assert.equal(page.$("#pair").hidden, true);
  assert.equal(page.$$("#board .piece").length, 32);
  assert.equal(page.$$("#nav button").length, 6);
  assert.equal(page.window.sessionStorage.getItem("access"), "a".repeat(32));
});

test("a spectator sees the game and no command", async (t) => {
  const page = await open(t, { hash: watching });
  assert.equal(page.$$("#board .square").length, 64);
  assert.equal(page.$$("#nav button").length, 1);
  assert.equal(page.button("{new-game}"), undefined);
  assert.ok(page.button("{flip}"));
  assert.deepEqual(page.device.log, []);
});

test("a move on the board is shown once, with its correction", async (t) => {
  const page = await open(t);
  const placement = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR";
  page.device.pgn = '[White "Player"]\n\n1. e4 *';
  page.device.push({
    ply: 1,
    fen: `${placement} b KQkq - 0 1`,
    expected: placement,
    last: "e4",
    phase: "turn",
    running: 1,
    highlight: ["e2", "e4"],
    lines: ["+0.3 e5"],
  });
  await page.settle();
  assert.equal(page.$$("#board .changed").length, 2);
  assert.equal(page.$$("#board .selected").length, 2);
  assert.match(page.text("#panel .corrections"), /P e4 · × e2/);
  assert.equal(page.$$("#panel .moves button").length, 1);
  assert.match(page.text("#panel"), /\+0\.3 e5/);
  const drawn = page.$("#board").firstChild;
  page.device.push();
  await page.settle();
  assert.equal(page.$("#board").firstChild, drawn);
});

test("the clocks run between two updates", async (t) => {
  const page = await open(t);
  page.device.push({ running: 0, clock: [61000, 5000] });
  await page.advance(2000);
  assert.equal(page.text("#bottomSide b"), "0:59");
  assert.equal(page.text("#topSide b"), "0:05");
  assert.match(page.text("#topSide"), /Maia/);
  assert.ok(page.$("#bottomSide").classList.contains("running"));
  assert.ok(!page.$("#topSide").classList.contains("urgent"));
  page.device.push({ running: 1, theme: "slate" });
  await page.advance(200);
  assert.ok(page.$("#topSide").classList.contains("urgent"));
  assert.equal(page.document.documentElement.dataset.theme, "slate");
  await page.click("{clock}");
  assert.ok(page.document.body.classList.contains("clock"));
  page.$("#table").click();
  assert.ok(!page.document.body.classList.contains("clock"));
});

test("the game's commands carry the position they are meant for", async (t) => {
  const page = await open(t);
  for (const [changes, name, op] of [
    [{}, "{pause}", "pause"],
    [{ paused: true }, "{resume}", "resume"],
    [{ paused: false, ply: 2 }, "{take-back}", "undo"],
    [{ moveNow: true, phase: "thinking" }, "{move-now}", "moveNow"],
    [{ switchSides: true, moveNow: false, phase: "turn" }, "{switch-sides}", "switchSides"],
  ]) {
    page.device.push(changes);
    await page.settle();
    await page.click(name);
    const game = { id: 7, ply: page.device.state.ply, fen: START };
    assert.deepEqual(page.device.actions.at(-1), { op, game });
  }
});

test("connection changes ask the device", async (t) => checkConnections(await open(t)));
test("private diagnostics", async (t) => checkDiagnostics(await open(t)));

test("a game under way on Lichess leaves the live page alone", async (t) => {
  const page = await open(t);
  await page.click("{settings}");
  page.device.push({ online: true });
  await page.settle();
  assert.equal(page.$$("#nav button").length, 1);
  assert.ok(page.shown(page.$("#workspace")));
  page.device.push({ online: false });
  await page.settle();
  assert.equal(page.$$("#nav button").length, 6);
});

test("a lost connection comes back, or asks for a code after four tries", async (t) => {
  const page = await open(t);
  page.device.drop();
  assert.equal(page.$("#status").className, "");
  await page.advance(1500);
  assert.equal(page.$("#status").className, "live");
  page.device.offline = true;
  page.device.drop();
  await page.advance(8000);
  assert.ok(page.shown(page.$("#pair")));
  assert.equal(page.$("#nav").hidden, true);
});

test("the spectators' link and the game's PGN are offered", async (t) => {
  const page = await open(t);
  await page.click("{spectator-link}");
  assert.equal(page.$("#sheet input").value, `http://127.0.0.1:8647/#watch=${"b".repeat(32)}`);
  await page.click("PGN", "#panel");
  assert.equal(page.downloads[0].name, "FemtoChess.pgn");
  assert.equal(await page.downloads[0].blob.text(), page.device.pgn);
});

test("the interface speaks the browser's language, else English", async (t) => {
  const french = await open(t, { language: "fr-FR" });
  assert.equal(french.document.documentElement.lang, "fr");
  assert.ok(french.button("{new-game}"));
  const other = await open(t, { language: "pt-BR" });
  assert.equal(other.document.documentElement.lang, "en");
  assert.ok(other.button("{new-game}"));
});

test("each failure has its own message", async (t) => {
  const page = await open(t);
  page.expected = ["request-refused", "board-unreachable", "choose-a-file", "invalid-backup"];
  page.device.refused.set("undo", "notNow");
  page.device.push({ ply: 2, phase: "turn" });
  await page.settle();
  await page.click("{take-back}");
  page.says("#notice", "{request-refused}");
  page.device.offline = true;
  await page.click("{take-back}");
  page.says("#notice", "{board-unreachable}");
  page.device.offline = false;
  await page.click("{games}");
  await page.click("{import}");
  await page.click("{import}", "#sheet");
  page.says("#notice", "{choose-a-file}");
  await page.click("{backup}");
  const other = zip([{ path: "a.txt", bytes: new Uint8Array(4) }]);
  await page.attach(page.$("#sheet input[type=file]"), new File([other], "other.zip"));
  await page.click("{preview}");
  const { "invalid-backup": wanted } = page.words;
  await page.until(() => page.text("#sheet").includes(wanted), "the ZIP should be refused");
});

test("no two refusals of the board read alike, in any language", async () => {
  const ids = Object.values(refusals);
  for (const language of ["en", "fr", "de", "nl", "es", "it"]) {
    const texts = (await import(`../../crates/web/assets/locale/${language}.js`)).default;
    assert.equal(new Set(ids.map((id) => texts[id])).size, ids.length, language);
  }
});

test("the player reads why the board refuses, whatever the reason", async (t) => {
  const page = await open(t);
  page.device.push({ ply: 2, phase: "turn" });
  await page.settle();
  for (const [code, id] of Object.entries(refusals)) {
    page.expected.push(id);
    page.device.refused.set("undo", code);
    await page.click("{take-back}");
    assert.equal(page.text("#notice"), page.words[id]);
  }
  // Not one of the API's: another version's, or not a refusal at all.
  page.expected.push("page-outdated");
  page.device.refused.set("undo", "novelty");
  await page.click("{take-back}");
  page.says("#notice", "{page-outdated}");
});

test("a profile that the device refuses says why, and stays open", async (t) => {
  const page = await open(t);
  page.expected = ["profiles-changed"];
  await page.click("{new-game}");
  page.answers.prompt = "Rapid";
  page.device.refused.set("saveProfile", "staleProfiles");
  await page.click("{save-on-device}");
  page.says("#sheet", "{profiles-changed}");
});

checkBooks(open);
test("a new game starts with what the dialog shows", async (t) => {
  const page = await open(t);
  await page.click("{new-game}");
  assert.equal(page.field("{opponent}").value, "HumanLike");
  assert.equal(page.field("{time-control}").value, "5+3");
  await page.fill("{side}", "Black");
  await page.fill("Elo", "1700");
  await page.click("{start}");
  const { op, profile } = page.device.actions.at(-1);
  assert.equal(op, "start");
  assert.deepEqual(profile, {
    engine: "HumanLike",
    color: "Black",
    elo: 1700,
    vintage: "microchess",
    level: 1,
    module: "auto",
    clock: "5+3",
    voicePack: "alan",
    bookFile: "a.bin",
    ...bookDefaults,
    tutor: "off",
  });
  assert.equal(page.$("#modal").open, false);
});
test("a vintage opponent shows its levels and modules in place of the clock", async (t) => {
  const page = await open(t);
  await page.click("{new-game}");
  await page.fill("{opponent}", "Vintage");
  assert.equal(page.shown(page.$("#sheet input[type=number]")), false);
  const machines = page.$$("#sheet select").find((s) => /microchess/.test(s.innerHTML));
  assert.deepEqual(
    [...machines.options].map((o) => o.value),
    ["microchess", "mm4"],
  );
  await page.fill(machines, "mm4");
  assert.equal(page.field("{level}").value, "2");
  assert.equal(
    page.$$("#sheet label").filter((l) => l.textContent.startsWith(page.said("{time-control}")))[0]
      .hidden,
    true,
  );
  await page.fill("{level}", "3");
  await page.fill("{module}", "hg440");
  await page.click("{start}");
  const { vintage, level, module } = page.device.actions.at(-1).profile;
  assert.deepEqual({ vintage, level, module }, { vintage: "mm4", level: 3, module: "hg440" });
});

test("profiles are kept in the browser or on the device, under a name", async (t) => {
  const page = await open(t);
  await page.click("{new-game}");
  await page.fill("{side}", "Black");
  page.answers.prompt = "Rapid";
  await page.click("{save-on-device}");
  assert.deepEqual(
    page.device.settings.profiles.items.map((p) => [p.name, p.color]),
    [["Rapid", "Black"]],
  );
  await page.fill("{side}", "White");
  page.answers.prompt = "Blitz";
  await page.click("{save}");
  assert.equal(JSON.parse(page.window.localStorage.getItem("femto.profiles")).Blitz.color, "White");
  page.answers.prompt = "prototype";
  await page.click("{save}");
  page.says("#sheet", "{invalid-profile-name}");
  await page.click("Rapid");
  assert.equal(page.field("{side}").value, "Black");
  page.answers.prompt = "Rapid";
  await page.click("{duplicate}");
  page.says("#sheet", "{name-already-used}");
  const row = page.button("Rapid").parentElement;
  [...row.querySelectorAll("button")].at(-1).click();
  await page.settle();
  assert.equal(page.device.settings.profiles.items.length, 0);
});

test("a profile whose machine is missing cannot start", async (t) => {
  const page = await open(t, {
    storage: {
      profiles: {
        Lost: { engine: "Vintage", vintage: "lost", level: 1, color: "White", elo: 1500 },
      },
    },
  });
  await page.click("{new-game}");
  await page.click("Lost");
  assert.equal(page.button("{start}").disabled, true);
  page.says("#sheet", "{unavailable} · lost");
});

// ---- The library ----

test("games are listed, searched, tagged, corrected and exported", async (t) => {
  const page = await open(t, { device: withGames(GAMES) });
  await page.click("{games}");
  assert.equal(page.$$("article").length, 2);
  await page.click("★");
  await page.fill("{search}", "★");
  assert.equal(page.$$("article").length, 1);
  await page.click("{edit}");
  await page.fill("{white}", "Alicia", "#sheet");
  await page.click("{save}");
  await page.fill("{search}", "alicia");
  assert.match(page.text("article h3"), /Alicia – Bob/);
  await page.fill(page.$("article input[type=checkbox]"), true);
  await page.click("{download}");
  await page.fill("{main-line}", true);
  await page.click("{download}");
  const [whole, plain] = await Promise.all(page.downloads.map((d) => d.blob.text()));
  assert.match(whole, /\[White "Alicia"\].*Better: d4/s);
  assert.match(plain, /Alicia/);
  assert.doesNotMatch(plain, /Better|d4/);
  assert.equal(page.device.games.get("game0.pgn").toString(), GAMES);
});

test("colour filters combine across pages, edited headers and downloads", async (t) => {
  const page = await open(t, { device: withGames(...Array(26).fill(GAMES)) });
  await page.click("{games}");
  await page.fill("{black}", "ALIce");
  await page.until(() => page.$$("article").length === 24, "load more matching games");
  await page.click("{next}");
  await page.until(() => page.$$("article").length === 26, "last page");
  await page.fill(page.$("article input[type=checkbox]"), true);
  await page.fill("{black}", "");
  await page.fill("{white}", "alice");
  await page.fill("{black}", "bo");
  await page.click("{edit}");
  await page.fill("{white}", "Camille", "#sheet");
  await page.click("{save}");
  await page.fill("{white}", "cam");
  assert.equal(page.$$("article").length, 1);
  await page.click("{download}");
  const pgn = await page.downloads[0].blob.text();
  assert.match(pgn, /White "Camille"/);
  assert.doesNotMatch(pgn, /White "Leo"/);
});

test("a file that is not a game can still be downloaded", async (t) => {
  const page = await open(t, { device: withGames("1. e4 e9 what") });
  await page.click("{games}");
  await page.click("game0.pgn");
  assert.equal(await page.downloads[0].blob.text(), "1. e4 e9 what");
});

test("a file and pasted text are imported into the chosen collection", async (t) => {
  const page = await open(t);
  await page.click("{games}");
  await page.click("{import}");
  await page.attach(page.$("#sheet input[type=file]"), new File([GAMES], "Été 2026.pgn"));
  await page.fill(page.$("#sheet textarea"), "1. c4 *");
  await page.fill(page.$("#sheet select"), "repertoires");
  await page.click("{import}", "#sheet");
  assert.deepEqual([...page.device.repertoires.keys()], ["_t__2026-0.pgn", "game-1.pgn"]);
  assert.equal(page.$("#modal").open, false);
  assert.equal(page.$("#page select").value, "repertoires");
});

test("a game is replayed with its notes, and played again from a position", async (t) => {
  const page = await open(t, { device: withGames(GAMES) });
  await page.click("{games}");
  await page.click("{replay}");
  assert.match(page.text("#panel"), /0 \/ 3/);
  await page.click("▶");
  page.says("#panel", "1 / 3", "Better: d4");
  assert.ok(page.$('#board [data-square="e4"][data-piece="P"]'));
  await page.click("{end}");
  assert.match(page.text("#panel"), /3 \/ 3/);
  await page.click("{play-from-here}");
  const { fen, moves, confirmed } = page.device.actions.findLast((a) => a.op === "play");
  assert.deepEqual(
    { fen, moves, confirmed },
    { fen: START, moves: "e2e4 e7e5 g1f3", confirmed: { paused: false } },
  );
  assert.equal(page.asked.length, 1);
});

test("a finished game is analysed, and its turning point trained", async (t) => {
  const device = withGames(
    '[White "Alice"]\n[Black "Bob"]\n[Result "0-1"]\n\n1. f3 e5 2. g4 Qh4# 0-1',
  );
  const shares = [0.5, 0.48, 0.47, 0.02, 0];
  let asked = 0;
  device.reviewed = () => {
    const share = shares[asked++];
    return { score: String(share), share, best: "d2d4" };
  };
  const page = await open(t, { device });
  await page.click("{games}");
  await page.click("{replay}");
  await page.click("{analyse-game}");
  assert.match(page.text("#panel"), /5 \/ 5/);
  assert.equal(page.$$(".turns button").length, 1);
  page.$(".turns button").click();
  assert.equal(page.$("canvas").getAttribute("aria-valuenow"), "3");
  page.$("canvas").onkeydown(new page.window.KeyboardEvent("keydown", { key: "Home" }));
  assert.equal(page.$("canvas").getAttribute("aria-valuenow"), "0");
  await page.click("{add-to-training}");
  await page.click("{train}", "#panel");
  assert.equal(page.$$("article").length, 1);
  assert.equal(device.log.filter((op) => op === "endTrial").length, 1);
});

test("results count wins from the player's side", async (t) => {
  const page = await open(t, { device: withGames(GAMES) });
  await page.click("{games}");
  await page.click("{results}");
  const player = page.field("{player}");
  await page.fill(player, "Alice");
  const cells = () =>
    [...page.$("#sheet .stats > div:not(.row) table").querySelectorAll("tr:last-child td")]
      .slice(1)
      .map((cell) => cell.textContent)
      .join("");
  assert.equal(cells(), "2000");
  await page.fill(player, "Bob");
  assert.equal(cells(), "0010");
  assert.match(page.text("#sheet"), /1470 \(\+20\)/);
  await page.fill(player, "Alice");
  page.$("#sheet .game-log button").click();
  assert.match(page.text("#panel"), /1 \/ 3/);
});

test("a study on Lichess is previewed, and its chosen chapters imported", async (t) => {
  const page = await open(t);
  page.expected = ["lichess-link-invalid", "lichess-private"];
  const study = `${STUDY}\n\n[Event "Intro"]\n\n{Introduction} *`;
  const local = globalThis.fetch;
  let status = 200;
  globalThis.fetch = async (url, options) =>
    String(url).startsWith("https://lichess.org/")
      ? new Response(study, {
          status,
          headers: { "Content-Type": "application/x-chess-pgn" },
        })
      : local(url, options);
  await page.click("{games}");
  await page.click("Lichess");
  await page.fill(page.$("#sheet input[type=url]"), "https://example.net/x");
  await page.click("{preview}");
  page.says("#sheet", "{lichess-link-invalid}");
  await page.fill(page.$("#sheet input[type=url]"), "https://lichess.org/study/abcdefgh");
  await page.click("{preview}");
  page.says("#sheet", "2 / 3", "{no-moves}");
  await page.fill("{destination}", "repertoires");
  await page.fill(page.$(".update-list input"), false);
  await page.click("{import}", "#sheet");
  const [[name, text]] = page.device.repertoires;
  assert.equal(name, "lichess-abcdefgh-0.pgn");
  assert.match(text.toString(), /French/);
  assert.doesNotMatch(text.toString(), /Italian/);
  status = 404;
  await page.click("Lichess");
  await page.fill(page.$("#sheet input[type=url]"), "https://lichess.org/study/abcdefgh");
  await page.click("{preview}");
  page.says("#sheet", "{lichess-private}");
});

// ---- Repertoires ----

test("a repertoire is completed, saved and trained on the board", async (t) => {
  const page = await open(t, { device: withStudy() });
  await page.click("{games}");
  await page.fill("{collection}", "repertoires");
  await page.click("{edit-repertoire}");
  await page.until(() => page.$(".study-editor"), "the editor should open");
  await page.click("{missing-replies} · 1");
  assert.equal(page.$("#panel textarea").value, "Sicilian");
  await page.square("g1", "f3");
  await page.fill(page.$("#panel textarea"), "Develop");
  await page.click("◀");
  await page.click("{make-main-line}");
  assert.equal(page.button("{missing-replies} · 0").disabled, true);
  assert.equal(page.button("{physical-board}").disabled, true);
  await page.click("{save}");
  assert.match(
    page.device.repertoires.get("study.pgn").toString(),
    /1\. e4 1\.\.\. c5 \{Sicilian\}/,
  );
  await page.click("{physical-board}");
  const { op, name, side, confirmed } = page.device.actions.at(-1);
  assert.deepEqual(
    { op, name, side, confirmed },
    { op: "train", name: "study.pgn", side: "white", confirmed: { paused: false } },
  );
  await page.click("{back}");
  assert.equal(page.$$("article").length, 2);
});

test("unsaved changes to a repertoire are not lost without a question", async (t) => {
  const page = await open(t, { device: withStudy() });
  page.expected = ["repertoire-changed"];
  await page.click("{games}");
  await page.fill("{collection}", "repertoires");
  await page.click("{edit-repertoire}");
  await page.until(() => page.$(".study-editor"), "the editor should open");
  await page.fill(page.$("#panel textarea"), "Plan");
  page.answers.confirm = false;
  await page.click("{settings}");
  assert.ok(page.$(".study-editor"));
  page.answers.confirm = true;
  page.device.repertoires.set("study.pgn", Buffer.from("changed elsewhere"));
  await page.click("{save}");
  page.says("#notice", "{repertoire-changed}");
  await page.click("{settings}");
  assert.equal(page.$(".study-editor"), null);
});

test("a new repertoire starts from its name", async (t) => {
  const page = await open(t);
  await page.click("{games}");
  await page.fill("{collection}", "repertoires");
  page.answers.prompt = "Mine";
  await page.click("{new-repertoire}");
  await page.until(() => page.$(".study-editor"), "the editor should open");
  await page.square("d2", "d4");
  await page.click("{save}");
  const [[name, text]] = page.device.repertoires;
  assert.equal(name, "Mine-0.pgn");
  assert.match(text.toString(), /\[Event "Mine"\].*1\. d4/s);
});

// ---- Analysis and variations ----

test("a diagram is edited, checked by the board and played", async (t) => {
  const page = await open(t);
  await page.click("{analyse}");
  assert.equal(page.field("FEN").value, START);
  await page.click("{clear-board}");
  await page.square("e1");
  await page.click("{black}, {piece-king}");
  await page.square("e8");
  await page.click("{white}, {piece-pawn}");
  await page.square("e2");
  assert.equal(page.field("FEN").value, "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1");
  await page.click("{take-back}");
  assert.equal(page.field("FEN").value, "4k3/8/8/8/8/8/8/4K3 w - - 0 1");
  await page.fill("FEN", "4k3/8/8/8/8/8/4R3/4K3 w - - 0 1");
  await page.click("{import}");
  assert.ok(page.shown(page.$("#panel [role=alert]")));
  await page.fill("FEN", "4k3/8/8/3pP3/8/8/8/4K3 w - - 0 2");
  await page.click("{import}");
  await page.fill("{en-passant}", "d6");
  assert.match(page.field("FEN").value, / w - d6 0 2$/);
  await page.click("{copy-fen}");
  assert.equal(page.copied, page.field("FEN").value);
  await page.click("PNG");
  assert.equal(page.downloads[0].name, "FemtoChess.png");
  await page.click("{play-from-here}");
  assert.equal(page.device.actions.at(-1).op, "play");
});

for (const sensor of ["pieces", "occupancy"])
  test(`the board is set up under guidance, with ${sensor}`, async (t) => {
    const page = await open(t);
    if (sensor === "occupancy")
      page.device.push({ actual: undefined, occupied: occupied(START.split(" ")[0]) });
    await page.click("{analyse}");
    await page.square("e2", "e4");
    assert.match(page.field("FEN").value, / b KQkq e3 0 1$/);
    await page.click("{guide-placement}");
    assert.equal(page.device.state.paused, true);
    page.device.push();
    await page.settle();
    assert.match(page.text(".placement"), /P e4 · × e2/);
    assert.equal(page.$$("#board .changed").length, 2);
    const placement = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR";
    page.device.push(
      sensor === "pieces" ? { actual: placement } : { occupied: occupied(placement) },
    );
    await page.settle();
    assert.equal(page.$$("#board .changed").length, 0);
    page.says(".placement", "{board-matches}");
  });

test("variations are explored beside the game, and the game resumes", async (t) => {
  const device = new Device();
  device.explored = (fen, compare) => ({
    lines: [{ moves: fen === START ? ["e2e4", "e7e5"] : ["g8f6"], score: "+0.3", dtz: null }],
    moves: [{ uci: "e2e4", wins: 1, draws: 0, losses: 0, rating: 1650 }].slice(
      fen === START ? 0 : 1,
    ),
    depth: 12,
    opening: "A00 · Start",
    ...(compare ? { maia: [{ uci: "d2d4", probability: 0.625 }] } : {}),
    sample: { source: "fixture", range: { from: 1600, to: 1799 }, games: 2 },
  });
  const page = await open(t, { device });
  await page.click("{explore-variations}");
  await page.advance(200);
  page.says(".report", "A00 · Start", "Gaia · {depth} 12");
  await page.click("{compare-moves}");
  await page.advance(200);
  assert.match(page.text(".report .comparison"), /62[.,]5\s?%/);
  assert.match(page.text(".report .comparison"), /50\s?%/);
  const { compare } = page.device.actions.findLast((a) => a.op === "explore");
  assert.deepEqual(compare, { elo: 1600, band: false });
  await page.square("e2", "e4");
  await page.square("c7", "c5");
  assert.ok(page.button("1… c5"));
  await page.click("{back}");
  assert.ok(page.button("↳ 1… c5"));
  await page.click("{arrows}");
  await page.square("d7", "d5");
  assert.equal(page.$$("#board canvas").length, 1);
  await page.click("{return-to-game}");
  assert.equal(page.device.actions.findLast((a) => a.op === "endTrial").trial, device.revision);
  assert.ok(page.button("{new-game}"));
});

test("an exploration the board refuses goes back to the game", async (t) => {
  const page = await open(t);
  page.expected = ["game-changed", "game-changed"];
  page.device.refused.set("explore", "staleGame");
  await page.click("{explore-variations}");
  await page.advance(200);
  assert.ok(page.button("{new-game}"));
  page.says("#notice", "{game-changed}");
});

test("the player's own games answer in the explorer", async (t) => {
  const device = withGames(
    '[White "Ada"]\n[Black "Bob"]\n[Result "1-0"]\n\n1. e4 e5 2. d4 exd4 1-0\n\n[White "Leo"]\n[Black "Ada"]\n\n1. e4 e5 2. Nf3 *',
  );
  device.repertoires.set(
    "king.pgn",
    Buffer.from('[Event "King pawn"]\n[Orientation "white"]\n\n1. e4 e5 2. Nf3 (2. Bc4) *'),
  );
  const page = await open(t, { device });
  await page.click("{games}");
  await page.click("{personal-opening-explorer}");
  await page.until(() => page.$(".personal .match"), "the games should be read");
  page.says(".personal", "{position} · 2 / 2");
  page.says(".personal .comparison", "1 / 0 / 0", "+ 1 ?");
  await page.fill("{repertoire}", "king.pgn", ".personal");
  page.says(".personal", "{first-departure} · 2. d4 → Nf3, Bc4");
  await page.fill("{search-by-player}", "ada");
  page.says(".personal", "{position} · 1 / 2");
  await page.fill(page.$(".personal .match select"), "f1c4");
  await page.click("{add-to-training}", ".personal");
  assert.equal(
    JSON.parse(page.window.localStorage.getItem("femto.practiceReviews"))[0].answer,
    "f1c4",
  );
  await page.click("2. d4", ".personal");
  assert.match(page.text("#panel"), /2 \/ 4/);
});

// ---- Training ----

test("a missed exercise comes back, and each player has their own progress", async (t) => {
  const page = await open(t, {
    device: withGames('[White "Alice"]\n[Black "Bob"]\n\n1. e4 {Better: d4.} *'),
  });
  await page.click("{train}");
  assert.equal(page.$$("article").length, 1);
  await page.click("{start}");
  await page.square("e2", "e4");
  page.says("#panel", "{try-again}");
  await page.click("{show-solution}");
  page.says("#panel", "d4", "0 / 1");
  await page.click("{next}");
  await page.square("d2", "d4");
  assert.match(page.text("#panel"), /1 \/ 2/);
  await page.click("{back}");
  page.says("#page", "{solved} 1 / 1");
  page.answers.prompt = "Léo";
  await page.click("{new-player}");
  page.says("#page", "{solved} 0 / 1");
  assert.deepEqual(JSON.parse(page.window.localStorage.getItem("femto.trainees")), {
    names: ["Player", "Guest", "Léo"],
    current: "Léo",
  });
});

test("an exercise is solved on the board, with pieces it recognises or not", async (t) => {
  const page = await open(t, {
    device: withGames('[White "Alice"]\n[Black "Bob"]\n\n1. e4 {Better: d4.} *'),
  });
  await page.click("{train}");
  await page.click("{start}");
  await page.click("{physical-board}");
  page.device.push();
  await page.settle();
  assert.equal(page.button("{check-move}").disabled, true);
  const after = "rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR";
  page.device.push({ actual: after });
  await page.settle();
  await page.click("{check-move}");
  page.says("#panel", "{correct}", "1 / 1");
});

test("a promotion that the sensors cannot tell is asked for", async (t) => {
  const start = "8/k1P5/2K5/8/8/8/8/8";
  const page = await open(t, {
    storage: {
      puzzles: [
        {
          name: "Promotions",
          fen: `${start} w - - 0 1`,
          line: ["c7c8r", "a7a6", "c8a8"],
          goal: "Win",
        },
      ],
    },
  });
  page.device.push({ actual: undefined, occupied: occupied(start) });
  await page.click("{train}");
  await page.click("{puzzle-collections}");
  await page.selectLabel("{collection}", "Promotions");
  await page.click("{start-session}");
  await page.click("{physical-board}");
  page.device.push();
  await page.settle();
  page.device.push({ occupied: occupied("2R5/k7/2K5/8/8/8/8/8") });
  await page.settle();
  await page.click("{check-move}");
  assert.equal(page.$$("#sheet .row button").length, 4);
  await page.click("c8=R");
  page.says("#panel", "{reply} · Ka6");
});

test("a puzzle is written, scheduled, resumed and deleted", async (t) => {
  const page = await open(t);
  await page.click("{train}");
  await page.click("{puzzle-collections}");
  assert.equal(page.$$("article").length, 3);
  assert.equal(page.$$(".mini-board .piece").length, 9);
  await page.click("{new-puzzle}");
  await page.fill("{collection}", "Promotions", "#sheet");
  await page.fill("FEN", "8/k1P5/2K5/8/8/8/8/8 w - - 0 1", "#sheet");
  await page.fill("{goal}", "Win", "#sheet");
  await page.fill("{solution}", "c8=Q", "#sheet");
  await page.click("{save}");
  page.says("#sheet", "{invalid-solution}");
  await page.fill("{solution}", "c8=R Ka6 Ra8#", "#sheet");
  await page.click("{save}");
  assert.equal(page.$$("article").length, 1);
  await page.click("{schedule}");
  page.says("#notice", "{choose-future-time}");
  await page.fill("{scheduled-start}", "2099-12-01T10:30");
  await page.click("{schedule}");
  assert.match(page.text("#page"), /2099/);
  await page.click("{start-session}");
  page.answers.prompt = "R";
  await page.square("c7", "c8");
  page.says("#panel", "{reply} · Ka6");
  await page.click("{back}");
  await page.click("{resume-session}");
  await page.square("c8", "a8");
  page.says("#panel", "{correct}", "1 / 1");
  await page.click("{back}");
  await page.click("{delete}");
  assert.equal(page.$$("article").length, 3);
});

test("the player's own words are never translated", async (t) => {
  const page = await open(t, {
    language: "fr-FR",
    device: withStudy(),
    storage: {
      puzzles: [{ name: "Games", fen: START, line: ["e2e4"], goal: "Win" }],
      trainees: { names: ["Black"], current: "Black" },
    },
  });
  page.device.settings.books = [{ id: "a.bin", name: "Games" }];
  page.device.repertoires.set("White", Buffer.from("not a game e9"));
  await page.click("{train}");
  assert.equal(page.field("{player}").selectedOptions[0].textContent, "Black");
  await page.click("{puzzle-collections}");
  await page.selectLabel("{collection}", "Games");
  assert.equal(page.field("{collection}").selectedOptions[0].textContent, "Games");
  await page.click("{settings}");
  assert.equal(page.field("{book}").selectedOptions[0].textContent, "Games");
  await page.click("{games}");
  await page.fill("{collection}", "repertoires");
  assert.ok(page.button("White"));
});

// ---- The vintage collection ----

test("the vintage page explains the wait for the catalogue", async (t) => {
  const device = new Device();
  const fetch = device.fetch;
  const { promise, resolve } = Promise.withResolvers();
  device.fetch = async (url, options) => {
    if (options?.body?.includes?.('"programs"')) await promise;
    return fetch(url, options);
  };
  const page = await open(t, { device });
  await page.click("{vintage}");
  assert.equal(page.$('#page [role="status"]')?.textContent, page.words["loading-programs"]);
  resolve();
  await page.settle();
  assert.equal(page.$('#page [role="status"]'), null);
  assert.equal(page.$$("article").length, 2);
});

test("the vintage collection is filtered, and a favourite kept", async (t) => {
  const page = await open(t);
  await page.click("{vintage}");
  assert.equal(page.$$("article").length, 2);
  await page.fill("{vintage}", "favourites");
  assert.match(page.text("article"), /Mark V/);
  await page.click("★");
  assert.equal(page.$$("article").length, 0);
  await page.fill("{vintage}", "all");
  await page.fill("{processor}", "6502");
  assert.equal(page.$$("article").length, 2);
  await page.fill("{vintage}", "missing");
  assert.equal(page.$$("article").length, 1);
  assert.ok(page.button("{random}").disabled);
  await page.fill("{vintage}", "builtIn");
  assert.match(page.$("article a").href, /#microchess$/);
  await page.fill("{processor}", "65C02");
  assert.equal(page.$$("article").length, 0);
  await page.fill("{vintage}", "complete");
  await page.fill("{search}", "schröder");
  assert.equal(page.$$("article").length, 1);
  assert.match(page.$("article a").href, /#mm4$/);
  await page.click("{play}", "article");
  assert.equal(page.field("{opponent}").value, "Vintage");
});

test("a complete set of ROMs is found in a file, and installed once", async (t) => {
  const page = await open(t);
  page.expected = ["rom-link-invalid"];
  const chip = Buffer.from("a chip");
  const digest = createHash("sha256").update(chip).digest("hex");
  const rom = { set: "mk5", name: "Mark V", size: chip.length, sha256: digest };
  page.device.known = [{ ...rom, file: "mk5.bin", crc32: crc32(chip).toString(16) }];
  await page.click("{vintage}");
  await page.click("{import}");
  await page.until(() => page.button("{search}"), "the dialog should open");
  await page.fill(page.$$("#sheet input").at(-1), "http://example.net/a.zip");
  await page.click("{search}");
  page.says("#notice", "{rom-link-invalid}");
  await page.click("{import}");
  await page.attach(page.$("#sheet input[type=file]"), new File([chip], "found.bin"));
  await page.click("{search}");
  await page.until(() => page.button("{import}", "#sheet"), "the set should be found");
  page.says("#sheet", "1 ROMs", "Mark V · 1/1");
  await page.click("{import}", "#sheet");
  assert.deepEqual([...page.device.roms], [["mk5.rom", chip]]);
  assert.equal(page.button("✓").disabled, true);
});

test("ROMs found nowhere are said, and nothing is sent", async (t) => {
  const page = await open(t);
  await page.click("{vintage}");
  await page.click("{import}");
  const [file, folder] = await page.until(() => {
    const files = page.$$("#sheet input[type=file]");
    return files.length === 2 && files;
  }, "the dialog should open");
  await page.attach(file, new File(["not a ROM"], "a.bin"));
  await page.attach(folder);
  await page.click("{search}");
  await page.until(() => /0 ROMs/.test(page.text("#sheet")), "the file should be read");
  assert.ok(!page.device.log.includes("POST rom"));
});

// ---- The device ----

test("a setting goes to the board as it is chosen", async (t) => {
  const page = await open(t);
  await page.click("{settings}");
  const last = () => {
    const { game, ...command } = page.device.actions.at(-1);
    return command;
  };
  await page.fill("{tutor}", "mistakes");
  assert.deepEqual(last(), { op: "setTutor", tutor: "mistakes" });
  await page.fill("{language}", "fr");
  assert.deepEqual(last(), { op: "setLanguage", language: "fr" });
  await page.fill("{book}", "b.bin");
  assert.deepEqual(last(), { op: "setBook", book: "b.bin" });
  await page.fill("{sound}", "all");
  assert.deepEqual(last(), { op: "setSound", sound: "all" });
  await page.fill("{voice}", "");
  assert.deepEqual(last(), { op: "setVoice", voice: null });
  await page.click("▶");
  assert.deepEqual(last(), { op: "tryVoice" });
  await page.click("{download}");
  assert.equal(JSON.parse(await page.downloads[0].blob.text()).version, "0.1.0");
});

test("updates are chosen, downloaded and handed to the device", async (t) => {
  const page = await open(t);
  page.expected = ["board-unreachable"];
  Object.assign(page.device.updates, {
    headline: "Version 0.2.0",
    pages: 2,
    rows: [
      { label: "Firmware", value: "3 MB", offer: null, selected: null },
      { label: "Notes", value: "1 MB", offer: 1, selected: false },
    ],
    download: "Download 3 MB",
  });
  await page.click("{settings}");
  page.device.offline = true;
  await page.click("{updates}");
  page.says("#sheet", "{board-unreachable}");
  page.device.offline = false;
  await page.advance(2500);
  assert.match(page.text("#sheet"), /Version 0\.2\.0/);
  await page.fill(page.$("#sheet input[type=checkbox]"), true);
  const choice = page.device.actions.findLast((a) => a.op === "chooseOffer");
  assert.deepEqual([choice.offer, choice.selected, choice.revision], [1, true, 4]);
  await page.click("{next}", "#sheet");
  assert.equal(page.device.actions.at(-1).page, 1);
  await page.click("Download 3 MB");
  assert.ok(page.device.log.includes("downloadUpdate"));
  Object.assign(page.device.updates, { ready: true, download: null, revision: 5 });
  await page.advance(2500);
  await page.click("{open-on-device}");
  assert.ok(page.device.log.includes("openUpdates"));
  await page.click("{close}");
  const requests = page.device.actions.length;
  await page.advance(10000);
  assert.equal(page.device.actions.length, requests);
});

test("a backup moves games, tags and settings to another card", async (t) => {
  const source = withGames(GAMES);
  const page = await open(t, { device: source });
  await page.click("{games}");
  await page.click("★");
  await page.click("{backup}");
  await page.fill("{device-settings-and-progress}", true);
  await page.click("{download-zip}");
  await page.until(() => page.downloads.length, "the ZIP should be offered");
  const zip = new File([page.downloads[0].blob], "backup.zip");
  page.close();

  const target = new Device();
  target.config.clear();
  const other = await open(t, { device: target });
  await other.click("{games}");
  await other.click("{backup}");
  const file = other.$("#sheet input[type=file]");
  await other.attach(file, zip);
  await other.click("{preview}");
  await other.until(() => other.button("{restore}"), "the ZIP should be read");
  other.says("#sheet", "{new-files} 2");
  await other.fill("{device-settings-and-progress}", true, "#sheet div");
  await other.click("{restore}");
  await other.until(
    () => other.text("#sheet").includes(other.said("{restored} 2 / 2")),
    "the files should be sent",
  );
  assert.equal(target.games.get("game0.pgn").toString(), GAMES);
  assert.equal(target.config.get("rating.toml").toString(), "games = 3\n");
  assert.match(other.$("article input:not([type=checkbox])").value, /★/);
});
