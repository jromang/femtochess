// What the player does on each page, over a simulated board: page.mjs opens the scripts, device.mjs
// answers them. Run `npm ci --prefix tools/web` once, for happy-dom.
import assert from "node:assert/strict";
import { test } from "node:test";
import { Device, START, watching } from "./device.mjs";
import { Page } from "./page.mjs";

const GAMES =
  '[White "Alice"]\n[Black "Bob"]\n[Result "1-0"]\n[ECO "C20"]\n\n1. e4 {Better: d4} (1. d4) e5 2. Nf3 1-0\n\n' +
  '[White "Leo"]\n[Black "Alice"]\n[Result "0-1"]\n\n1. d4 d5 0-1';

const STUDY =
  '[Event "Italian"]\n[Orientation "white"]\n\n1. e4 e5 (1... c5 {Sicilian}) 2. Nf3 *\n\n' +
  '[Event "French"]\n\n1. e4 e6 2. d4 *';

/** A page, closed with the test. */
async function open(t, options) {
  const page = await Page.open(options);
  t.after(() => page.close());
  return page;
}

function withGames(...texts) {
  const device = new Device();
  for (const [i, text] of texts.entries()) device.games.set(`game${i}.pgn`, Buffer.from(text));
  return device;
}

function withStudy(text = STUDY) {
  const device = new Device();
  device.repertoires.set("study.pgn", Buffer.from(text));
  return device;
}

const occupied = (placement) =>
  placement
    .replaceAll("/", "")
    .replace(/\d/g, (n) => "0".repeat(+n))
    .replace(/[a-z]/gi, "1");

// ---- Pairing and the live game ----

test("pairing opens the game, and only once with a wrong code", async (t) => {
  const page = await open(t, { hash: "" });
  assert.ok(page.shown(page.$("#pair")));
  assert.equal(page.$("#nav").hidden, true);
  await page.fill(page.$("#code"), "9999999999");
  page.$("#pair").onsubmit(new page.window.Event("submit"));
  await page.settle();
  assert.ok(page.shown(page.$("#pair")));
  assert.ok(page.shown(page.$("#notice")));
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
  assert.equal(page.button("New game"), undefined);
  assert.ok(page.button("Flip"));
  assert.deepEqual(page.device.log, []);
});

test("a move on the board is shown once, with its correction", async (t) => {
  const page = await open(t);
  const placement = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR";
  page.device.pgn = '[White "Player"]\n\n1. e4 *';
  page.device.push({
    ply: 1,
    fen: placement + " b KQkq - 0 1",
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
  await page.click("Clock");
  assert.ok(page.document.body.classList.contains("clock"));
  page.$("#table").click();
  assert.ok(!page.document.body.classList.contains("clock"));
});

test("the game's commands carry the position they are meant for", async (t) => {
  const page = await open(t);
  for (const [changes, name, op] of [
    [{}, "Pause", "pause"],
    [{ paused: true }, "Resume", "resume"],
    [{ paused: false, ply: 2 }, "Take back", "undo"],
    [{ moveNow: true, phase: "thinking" }, "Move now", "now"],
    [{ switchSides: true, moveNow: false, phase: "turn" }, "Switch sides", "switch"],
  ]) {
    page.device.push(changes);
    await page.settle();
    await page.click(name);
    const { id, ply, position, ...rest } = page.device.actions.at(-1);
    assert.equal(rest.op, op);
    assert.deepEqual([id, ply, position], [7, page.device.state.ply, START]);
  }
});

test("a game under way on Lichess leaves the live page alone", async (t) => {
  const page = await open(t);
  await page.click("Settings");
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
  await page.click("Spectator link");
  assert.equal(page.$("#sheet input").value, "http://127.0.0.1:8647/#watch=" + "b".repeat(32));
  await page.click("PGN", "#panel");
  assert.equal(page.downloads[0].name, "FemtoChess.pgn");
  assert.equal(await page.downloads[0].blob.text(), page.device.pgn);
});

test("the interface speaks the browser's language, else English", async (t) => {
  const french = await open(t, { language: "fr-FR" });
  assert.equal(french.document.documentElement.lang, "fr");
  assert.ok(french.button("Nouvelle partie"));
  const other = await open(t, { language: "pt-BR" });
  assert.equal(other.document.documentElement.lang, "en");
  assert.ok(other.button("New game"));
});

// ---- A new game ----

test("a new game starts with what the dialog shows", async (t) => {
  const page = await open(t);
  await page.click("New game");
  assert.equal(page.field("Opponent").value, "HumanLike");
  assert.equal(page.field("Time control").value, "5+3");
  await page.fill("Side", "Black");
  await page.fill("Elo", "1700");
  await page.click("Start");
  const { op, engine, color, elo, clock, level, module } = page.device.actions.at(-1);
  assert.deepEqual(
    { op, engine, color, elo, clock, level, module },
    {
      op: "start",
      engine: "HumanLike",
      color: "Black",
      elo: 1700,
      clock: "5+3",
      level: 1,
      module: "auto",
    },
  );
  assert.equal(page.$("#modal").open, false);
});

test("a vintage opponent shows its levels and modules in place of the clock", async (t) => {
  const page = await open(t);
  await page.click("New game");
  await page.fill("Opponent", "Vintage");
  assert.equal(page.shown(page.$("#sheet input[type=number]")), false);
  const machines = page.$$("#sheet select").find((s) => /microchess/.test(s.innerHTML));
  assert.deepEqual(
    [...machines.options].map((o) => o.value),
    ["microchess", "mm4"],
  );
  await page.fill(machines, "mm4");
  assert.equal(
    page.$$("#sheet label").filter((l) => /^Time control/.test(l.textContent))[0].hidden,
    true,
  );
  await page.fill("Level", "3");
  await page.fill("Module", "hg440");
  await page.click("Start");
  const { vintage, level, module } = page.device.actions.at(-1);
  assert.deepEqual({ vintage, level, module }, { vintage: "mm4", level: 3, module: "hg440" });
});

test("profiles are kept in the browser or on the device, under a name", async (t) => {
  const page = await open(t);
  await page.click("New game");
  await page.fill("Side", "Black");
  page.answers.prompt = "Rapid";
  await page.click("Save on device");
  assert.deepEqual(
    page.device.settings.profiles.items.map((p) => [p.name, p.color]),
    [["Rapid", "Black"]],
  );
  await page.fill("Side", "White");
  page.answers.prompt = "Blitz";
  await page.click("Save");
  assert.equal(JSON.parse(page.window.localStorage.getItem("femto.profiles")).Blitz.color, "White");
  page.answers.prompt = "prototype";
  await page.click("Save");
  assert.match(page.text("#sheet"), /Invalid profile name/);
  await page.click("Rapid");
  assert.equal(page.field("Side").value, "Black");
  page.answers.prompt = "Rapid";
  await page.click("Duplicate");
  assert.match(page.text("#sheet"), /Name already used/);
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
  await page.click("New game");
  await page.click("Lost");
  assert.equal(page.button("Start").disabled, true);
  assert.match(page.text("#sheet"), /Unavailable · lost/);
});

// ---- The library ----

test("games are listed, searched, tagged, corrected and exported", async (t) => {
  const page = await open(t, { device: withGames(GAMES) });
  await page.click("Games");
  assert.equal(page.$$("article").length, 2);
  await page.click("★");
  await page.fill("Search", "★");
  assert.equal(page.$$("article").length, 1);
  await page.click("Edit");
  await page.fill("White", "Alicia", "#sheet");
  await page.click("Save");
  await page.fill("Search", "alicia");
  assert.match(page.text("article h3"), /Alicia – Bob/);
  await page.fill(page.$("article input[type=checkbox]"), true);
  await page.click("Download");
  await page.fill("Main line", true);
  await page.click("Download");
  const [whole, plain] = await Promise.all(page.downloads.map((d) => d.blob.text()));
  assert.match(whole, /\[White "Alicia"\].*Better: d4/s);
  assert.match(plain, /Alicia/);
  assert.doesNotMatch(plain, /Better|d4/);
  assert.equal(page.device.games.get("game0.pgn").toString(), GAMES);
});

test("a file that is not a game can still be downloaded", async (t) => {
  const page = await open(t, { device: withGames("1. e4 e9 what") });
  await page.click("Games");
  await page.click("game0.pgn");
  assert.equal(await page.downloads[0].blob.text(), "1. e4 e9 what");
});

test("a file and pasted text are imported into the chosen collection", async (t) => {
  const page = await open(t);
  await page.click("Games");
  await page.click("Import");
  await page.attach(page.$("#sheet input[type=file]"), new File([GAMES], "Été 2026.pgn"));
  await page.fill(page.$("#sheet textarea"), "1. c4 *");
  await page.fill(page.$("#sheet select"), "repertoires");
  await page.click("Import", "#sheet");
  assert.deepEqual([...page.device.repertoires.keys()], ["_t__2026-0.pgn", "game-1.pgn"]);
  assert.equal(page.$("#modal").open, false);
  assert.equal(page.$("#page select").value, "repertoires");
});

test("a game is replayed with its notes, and played again from a position", async (t) => {
  const page = await open(t, { device: withGames(GAMES) });
  await page.click("Games");
  await page.click("Replay");
  assert.match(page.text("#panel"), /0 \/ 3/);
  await page.click("▶");
  assert.match(page.text("#panel"), /1 \/ 3.*Better: d4/);
  assert.ok(page.$('#board [aria-label="e4 P"]'));
  await page.click("End");
  assert.match(page.text("#panel"), /3 \/ 3/);
  await page.click("Play from here");
  const { op, value, moves, confirmed } = page.device.actions.findLast((a) => a.op === "position");
  assert.deepEqual(
    { op, value, moves, confirmed },
    { op: "position", value: START, moves: "e2e4 e7e5 g1f3", confirmed: true },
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
  await page.click("Games");
  await page.click("Replay");
  await page.click("Analyse game");
  assert.match(page.text("#panel"), /5 \/ 5/);
  assert.equal(page.$$(".turns button").length, 1);
  page.$(".turns button").click();
  assert.equal(page.$("canvas").getAttribute("aria-valuenow"), "3");
  page.$("canvas").onkeydown(new page.window.KeyboardEvent("keydown", { key: "Home" }));
  assert.equal(page.$("canvas").getAttribute("aria-valuenow"), "0");
  await page.click("Add to training");
  await page.click("Train", "#panel");
  assert.equal(page.$$("article").length, 1);
  assert.equal(device.log.filter((op) => op === "endExplore").length, 1);
});

test("results count wins from the player's side", async (t) => {
  const page = await open(t, { device: withGames(GAMES) });
  await page.click("Games");
  await page.click("Results");
  const player = page.field("Player");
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
  const study = STUDY + '\n\n[Event "Intro"]\n\n{Introduction} *';
  const local = globalThis.fetch;
  let status = 200;
  globalThis.fetch = async (url, options) =>
    String(url).startsWith("https://lichess.org/")
      ? new Response(study, {
          status,
          headers: { "Content-Type": "application/x-chess-pgn" },
        })
      : local(url, options);
  await page.click("Games");
  await page.click("Lichess");
  await page.fill(page.$("#sheet input[type=url]"), "https://example.net/x");
  await page.click("Preview");
  assert.match(page.text("#sheet"), /Invalid Lichess link/);
  await page.fill(page.$("#sheet input[type=url]"), "https://lichess.org/study/abcdefgh");
  await page.click("Preview");
  assert.match(page.text("#sheet"), /2 \/ 3.*No moves/);
  await page.fill("Destination", "repertoires");
  await page.fill(page.$(".update-list input"), false);
  await page.click("Import", "#sheet");
  const [[name, text]] = page.device.repertoires;
  assert.equal(name, "lichess-abcdefgh-0.pgn");
  assert.match(text.toString(), /French/);
  assert.doesNotMatch(text.toString(), /Italian/);
  status = 404;
  await page.click("Lichess");
  await page.fill(page.$("#sheet input[type=url]"), "https://lichess.org/study/abcdefgh");
  await page.click("Preview");
  assert.match(page.text("#sheet"), /Private or unavailable/);
});

// ---- Repertoires ----

test("a repertoire is completed, saved and trained on the board", async (t) => {
  const page = await open(t, { device: withStudy() });
  await page.click("Games");
  await page.fill("Collection", "repertoires");
  await page.click("Edit repertoire");
  await page.until(() => page.$(".study-editor"), "the editor should open");
  await page.click("Missing replies · 1");
  assert.equal(page.$("#panel textarea").value, "Sicilian");
  await page.square("g1", "f3");
  await page.fill(page.$("#panel textarea"), "Develop");
  await page.click("◀");
  await page.click("Make main line");
  assert.equal(page.button("Missing replies · 0").disabled, true);
  assert.equal(page.button("Physical board").disabled, true);
  await page.click("Save");
  assert.match(
    page.device.repertoires.get("study.pgn").toString(),
    /1\. e4 1\.\.\. c5 \{Sicilian\}/,
  );
  await page.click("Physical board");
  const { op, value, side, confirmed } = page.device.actions.at(-1);
  assert.deepEqual(
    { op, value, side, confirmed },
    { op: "trainOpening", value: "study.pgn", side: "white", confirmed: true },
  );
  await page.click("Back");
  assert.equal(page.$$("article").length, 2);
});

test("unsaved changes to a repertoire are not lost without a question", async (t) => {
  const page = await open(t, { device: withStudy() });
  await page.click("Games");
  await page.fill("Collection", "repertoires");
  await page.click("Edit repertoire");
  await page.until(() => page.$(".study-editor"), "the editor should open");
  await page.fill(page.$("#panel textarea"), "Plan");
  page.answers.confirm = false;
  await page.click("Settings");
  assert.ok(page.$(".study-editor"));
  page.answers.confirm = true;
  page.device.repertoires.set("study.pgn", Buffer.from("changed elsewhere"));
  await page.click("Save");
  assert.match(page.text("#notice"), /Could not update/);
  await page.click("Settings");
  assert.equal(page.$(".study-editor"), null);
});

test("a new repertoire starts from its name", async (t) => {
  const page = await open(t);
  await page.click("Games");
  await page.fill("Collection", "repertoires");
  page.answers.prompt = "Mine";
  await page.click("New repertoire");
  await page.until(() => page.$(".study-editor"), "the editor should open");
  await page.square("d2", "d4");
  await page.click("Save");
  const [[name, text]] = page.device.repertoires;
  assert.equal(name, "Mine-0.pgn");
  assert.match(text.toString(), /\[Event "Mine"\].*1\. d4/s);
});

// ---- Analysis and variations ----

test("a diagram is edited, checked by the board and played", async (t) => {
  const page = await open(t);
  await page.click("Analyse");
  assert.equal(page.field("FEN").value, START);
  await page.click("Clear board");
  await page.square("e1");
  await page.click("Black k");
  await page.square("e8");
  await page.click("White P");
  await page.square("e2");
  assert.equal(page.field("FEN").value, "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1");
  await page.click("Take back");
  assert.equal(page.field("FEN").value, "4k3/8/8/8/8/8/8/4K3 w - - 0 1");
  await page.fill("FEN", "4k3/8/8/8/8/8/4R3/4K3 w - - 0 1");
  await page.click("Import");
  assert.ok(page.shown(page.$("#panel [role=alert]")));
  await page.fill("FEN", "4k3/8/8/3pP3/8/8/8/4K3 w - - 0 2");
  await page.click("Import");
  await page.fill("En passant", "d6");
  assert.match(page.field("FEN").value, / w - d6 0 2$/);
  await page.click("Copy FEN");
  assert.equal(page.copied, page.field("FEN").value);
  await page.click("PNG");
  assert.equal(page.downloads[0].name, "FemtoChess.png");
  await page.click("Play from here");
  assert.equal(page.device.actions.at(-1).op, "position");
});

for (const sensor of ["pieces", "occupancy"])
  test(`the board is set up under guidance, with ${sensor}`, async (t) => {
    const page = await open(t);
    if (sensor === "occupancy")
      page.device.push({ actual: null, occupied: occupied(START.split(" ")[0]) });
    await page.click("Analyse");
    await page.square("e2", "e4");
    assert.match(page.field("FEN").value, / b KQkq e3 0 1$/);
    await page.click("Guide placement");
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
    assert.match(page.text(".placement"), /Board matches/);
  });

test("variations are explored beside the game, and the game resumes", async (t) => {
  const device = new Device();
  device.explored = (fen, { elo }) => ({
    lines: [{ moves: fen === START ? ["e2e4", "e7e5"] : ["g8f6"], score: "+0.3", dtz: null }],
    moves: [{ uci: "e2e4", wins: 1, draws: 0, losses: 0, rating: 1650 }].slice(
      fen === START ? 0 : 1,
    ),
    depth: 12,
    opening: "A00 · Start",
    ...(elo ? { maia: [{ uci: "d2d4", probability: 0.625 }] } : {}),
    sample: { source: "fixture", range: [1600, 1799], games: 2 },
  });
  const page = await open(t, { device });
  await page.click("Explore variations");
  await page.advance(200);
  assert.match(page.text(".report"), /A00 · Start.*Gaia.*12/);
  await page.click("Compare moves");
  await page.advance(200);
  assert.match(page.text(".report .comparison"), /62\.5%/);
  assert.match(page.text(".report .comparison"), /50%/);
  assert.equal(page.device.actions.findLast((a) => a.op === "explore").elo, 1600);
  await page.square("e2", "e4");
  await page.square("c7", "c5");
  assert.ok(page.button("1… c5"));
  await page.click("Back");
  assert.ok(page.button("↳ 1… c5"));
  await page.click("Arrows");
  await page.square("d7", "d5");
  assert.equal(page.$$("#board canvas").length, 1);
  await page.click("Return to game");
  assert.equal(
    page.device.actions.findLast((a) => a.op === "endExplore").revision,
    device.revision,
  );
  assert.ok(page.button("New game"));
});

test("an exploration the board refuses goes back to the game", async (t) => {
  const page = await open(t);
  page.device.refused.add("explore");
  await page.click("Explore variations");
  await page.advance(200);
  assert.ok(page.button("New game"));
  assert.ok(page.shown(page.$("#notice")));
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
  await page.click("Games");
  await page.click("Personal opening explorer");
  await page.until(() => page.$(".personal .match"), "the games should be read");
  assert.match(page.text(".personal"), /Position · 2 \/ 2/);
  assert.match(page.text(".personal .comparison"), /1 \/ 0 \/ 0.*\+ 1 \?/);
  await page.fill("Repertoire", "king.pgn", ".personal");
  assert.match(page.text(".personal"), /First departure · 2\. d4 → Nf3, Bc4/);
  await page.fill("Search by player", "ada");
  assert.match(page.text(".personal"), /Position · 1 \/ 2/);
  await page.fill(page.$(".personal .match select"), "f1c4");
  await page.click("Add to training", ".personal");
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
  await page.click("Train");
  assert.equal(page.$$("article").length, 1);
  await page.click("Start");
  await page.square("e2", "e4");
  assert.match(page.text("#panel"), /Try again/);
  await page.click("Show solution");
  assert.match(page.text("#panel"), /d4.*0 \/ 1/);
  await page.click("Next");
  await page.square("d2", "d4");
  assert.match(page.text("#panel"), /1 \/ 2/);
  await page.click("Back");
  assert.match(page.text("#page"), /Solved 1 \/ 1/);
  page.answers.prompt = "Léo";
  await page.click("New player");
  assert.match(page.text("#page"), /Solved 0 \/ 1/);
  assert.deepEqual(JSON.parse(page.window.localStorage.getItem("femto.trainees")), {
    names: ["Player", "Guest", "Léo"],
    current: "Léo",
  });
});

test("an exercise is solved on the board, with pieces it recognises or not", async (t) => {
  const page = await open(t, {
    device: withGames('[White "Alice"]\n[Black "Bob"]\n\n1. e4 {Better: d4.} *'),
  });
  await page.click("Train");
  await page.click("Start");
  await page.click("Physical board");
  page.device.push();
  await page.settle();
  assert.equal(page.button("Check move").disabled, true);
  const after = "rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR";
  page.device.push({ actual: after });
  await page.settle();
  await page.click("Check move");
  assert.match(page.text("#panel"), /Correct.*1 \/ 1/);
});

test("a promotion that the sensors cannot tell is asked for", async (t) => {
  const start = "8/k1P5/2K5/8/8/8/8/8";
  const page = await open(t, {
    storage: {
      puzzles: [
        {
          name: "Promotions",
          fen: start + " w - - 0 1",
          line: ["c7c8r", "a7a6", "c8a8"],
          goal: "Win",
        },
      ],
    },
  });
  page.device.push({ actual: null, occupied: occupied(start) });
  await page.click("Train");
  await page.click("Puzzle collections");
  await page.fill("Collection", "Promotions");
  await page.click("Start session");
  await page.click("Physical board");
  page.device.push();
  await page.settle();
  page.device.push({ occupied: occupied("2R5/k7/2K5/8/8/8/8/8") });
  await page.settle();
  await page.click("Check move");
  assert.equal(page.$$("#sheet .row button").length, 4);
  await page.click("c8=R");
  assert.match(page.text("#panel"), /Reply · Ka6/);
});

test("a puzzle is written, scheduled, resumed and deleted", async (t) => {
  const page = await open(t);
  await page.click("Train");
  await page.click("Puzzle collections");
  assert.equal(page.$$("article").length, 3);
  assert.equal(page.$$(".mini-board .piece").length, 9);
  await page.click("New puzzle");
  await page.fill("Collection", "Promotions", "#sheet");
  await page.fill("FEN", "8/k1P5/2K5/8/8/8/8/8 w - - 0 1", "#sheet");
  await page.fill("Goal", "Win", "#sheet");
  await page.fill("Solution", "c8=Q", "#sheet");
  await page.click("Save");
  assert.match(page.text("#sheet"), /Invalid solution/);
  await page.fill("Solution", "c8=R Ka6 Ra8#", "#sheet");
  await page.click("Save");
  assert.equal(page.$$("article").length, 1);
  await page.click("Schedule");
  assert.match(page.text("#notice"), /Choose a future time/);
  await page.fill("Scheduled start", "2099-12-01T10:30");
  await page.click("Schedule");
  assert.match(page.text("#page"), /2099/);
  await page.click("Start session");
  page.answers.prompt = "R";
  await page.square("c7", "c8");
  assert.match(page.text("#panel"), /Reply · Ka6/);
  await page.click("Back");
  await page.click("Resume session");
  await page.square("c8", "a8");
  assert.match(page.text("#panel"), /Correct.*1 \/ 1/);
  await page.click("Back");
  await page.click("Delete");
  assert.equal(page.$$("article").length, 3);
});

// ---- The vintage collection ----

test("the vintage collection is filtered, and a favourite kept", async (t) => {
  const page = await open(t);
  await page.click("Vintage");
  assert.equal(page.$$("article").length, 2);
  await page.fill("Vintage", "favorites");
  assert.match(page.text("article"), /Mark V/);
  await page.click("★");
  assert.equal(page.$$("article").length, 0);
  await page.fill("Vintage", "all");
  await page.fill("Search", "schröder");
  assert.equal(page.$$("article").length, 1);
  assert.match(page.$("article a").href, /lang=en#mm4$/);
  await page.click("Play", "article");
  assert.equal(page.field("Opponent").value, "Vintage");
});

test("ROMs found nowhere are said, and nothing is sent", async (t) => {
  const page = await open(t);
  await page.click("Vintage");
  await page.click("Import");
  const [file, folder] = await page.until(() => {
    const files = page.$$("#sheet input[type=file]");
    return files.length === 2 && files;
  }, "the dialog should open");
  await page.attach(file, new File(["not a ROM"], "a.bin"));
  await page.attach(folder);
  await page.click("Search");
  await page.until(() => /0 ROMs/.test(page.text("#sheet")), "the file should be read");
  assert.ok(!page.device.log.includes("POST rom"));
});

// ---- The device ----

test("a setting goes to the board as it is chosen", async (t) => {
  const page = await open(t);
  await page.click("Settings");
  await page.fill("Tutor", "1");
  assert.deepEqual(["tutor", 1], [page.device.actions.at(-1).op, page.device.actions.at(-1).value]);
  await page.fill("Language", "fr");
  assert.equal(page.device.actions.at(-1).value, "fr");
  await page.fill("Book", "1");
  assert.equal(page.device.actions.at(-1).op, "book");
  await page.click("▶");
  assert.equal(page.device.actions.at(-1).op, "sample");
  await page.click("Download");
  assert.equal(JSON.parse(await page.downloads[0].blob.text()).version, "0.1.0");
});

test("updates are chosen, downloaded and handed to the device", async (t) => {
  const page = await open(t);
  Object.assign(page.device.updates, {
    headline: "Version 0.2.0",
    pages: 2,
    rows: [
      { label: "Firmware", value: "3 MB", offer: null, selected: null },
      { label: "Notes", value: "1 MB", offer: 1, selected: false },
    ],
    download: "Download 3 MB",
  });
  await page.click("Settings");
  page.device.offline = true;
  await page.click("Updates");
  assert.match(page.text("#sheet"), /Offline/);
  page.device.offline = false;
  await page.advance(2500);
  assert.match(page.text("#sheet"), /Version 0\.2\.0/);
  await page.fill(page.$("#sheet input[type=checkbox]"), true);
  const choice = page.device.actions.findLast((a) => a.op === "updateChoice");
  assert.deepEqual([choice.value, choice.selected, choice.revision], [1, true, 4]);
  await page.click("Next", "#sheet");
  assert.equal(page.device.actions.at(-1).value, 1);
  await page.click("Download 3 MB");
  assert.ok(page.device.log.includes("downloadUpdate"));
  Object.assign(page.device.updates, { ready: true, download: null, revision: 5 });
  await page.advance(2500);
  await page.click("Open on device");
  assert.ok(page.device.log.includes("updates"));
  await page.click("Close");
  const requests = page.device.actions.length;
  await page.advance(10000);
  assert.equal(page.device.actions.length, requests);
});

test("a backup moves games, tags and settings to another card", async (t) => {
  const source = withGames(GAMES);
  const page = await open(t, { device: source });
  await page.click("Games");
  await page.click("★");
  await page.click("Backup");
  await page.fill("Device settings and progress", true);
  await page.click("Download ZIP");
  await page.until(() => page.downloads.length, "the ZIP should be offered");
  const zip = new File([page.downloads[0].blob], "backup.zip");
  page.close();

  const target = new Device();
  target.config.clear();
  const other = await open(t, { device: target });
  await other.click("Games");
  await other.click("Backup");
  const file = other.$("#sheet input[type=file]");
  await other.attach(file, zip);
  await other.click("Preview");
  await other.until(() => other.button("Restore"), "the ZIP should be read");
  assert.match(other.text("#sheet"), /New files 2/);
  await other.fill("Device settings and progress", true, "#sheet div");
  await other.click("Restore");
  await other.until(() => /Restored 2 \/ 2/.test(other.text("#sheet")), "the files should be sent");
  assert.equal(target.games.get("game0.pgn").toString(), GAMES);
  assert.equal(target.config.get("rating.toml").toString(), "games = 3\n");
  assert.match(other.$("article input[placeholder=Tags]").value, /★/);
});
