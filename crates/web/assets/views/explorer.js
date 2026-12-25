import { listFiles, openFile, sizeOf } from "../api.js";
import { maxFile, noteId } from "../backup.js";
import {
  button,
  choose,
  comparisonTable,
  input,
  joined,
  node,
  notice,
  paged,
  report,
  row,
  wrap,
} from "../dom.js";
import { Denied, Refusal } from "../errors.js";
import { t } from "../locale.js";
import { atPosition, firstDeparture, repertoireReplies, savedGame } from "../personal.js";
import { gamesOf, gameText } from "../pgn.js";
import { numbered, sideToMove } from "../position.js";
import { maxStudy, readStudy, sideOf } from "../repertoire.js";
import { isOwner, save, stored } from "../store.js";
import { exercise, mergeReviews } from "../training.js";
import { notation } from "../variations.js";

/** @import { Exploration } from "../api-types.d.ts" */
/** @import { Replies, SavedGame, Step, Tally } from "../personal.js" */
/** @import { Chapter, Side } from "../repertoire.js" */
/** @typedef {{ game: SavedGame, ply: number }} Match */

/** What the index may hold: a phone has little memory. */
const LIMIT = { files: 2048, games: 2048, plies: 100000, bytes: 8 * 1024 * 1024, game: 65536 };

/**
 * An Elo range of the opening tree's games.
 * @param {[number, number | null] | null | undefined} range
 */
export const eloRange = (range) => range && `Elo ${range[0]}${range[1] ? `–${range[1]}` : "+"}`;

/**
 * Reads the card's games, one file at a time: the board serves no more.
 * @param {() => boolean} active Whether they are still wanted.
 * @param {(text: string) => void} progress
 */
async function indexGames(active, progress) {
  const headers = stored("headers");
  const utf8 = new TextEncoder(),
    decoder = new TextDecoder();
  /** @type {SavedGame[]} */
  const games = [];
  let skipped = 0,
    plies = 0,
    bytes = 0;
  const full = () => ({ games, skipped, limited: true });
  const names = await listFiles("games", active, LIMIT.files + 1);
  for (const [index, name] of names.entries()) {
    if (!active()) return;
    if (index >= LIMIT.files || games.length >= LIMIT.games) return full();
    progress(`${index} / ${names.length}`);
    const text = await readGame(name, active);
    if (!active()) return;
    if (text === null) skipped++;
    for (const [part, raw] of gamesOf(text ?? "").entries()) {
      if (!active()) return;
      if (!raw) continue;
      const data = utf8.encode(raw);
      if (data.length > LIMIT.game) {
        skipped++;
        continue;
      }
      if (games.length >= LIMIT.games || bytes + data.length > LIMIT.bytes) return full();
      try {
        // Detach this PGN from the source string, which can include large skipped games.
        const game = savedGame(decoder.decode(data), headers[noteId("games", name, part)]);
        plies += game.line.length - 1;
        if (plies > LIMIT.plies) return full();
        bytes += data.length;
        games.push(game);
      } catch {
        // Not a game that chess.js reads: the player is told how many were left out.
        skipped++;
      }
      if (part % 8 === 7) await new Promise((resolve) => setTimeout(resolve, 0));
    }
  }
  return { games, skipped, limited: false };
}

/**
 * A file of games, unless it has gone or is too large.
 * @param {string} name
 * @param {() => boolean} active
 */
async function readGame(name, active) {
  let response;
  try {
    response = await openFile("games", name);
  } catch (error) {
    if (error instanceof Denied && [403, 404].includes(error.status)) return null;
    throw error;
  }
  if (active() && sizeOf(response) <= maxFile) return response.text();
  await response.body?.cancel();
  return null;
}

/**
 * The player's own games in the position explored. The index lives only as long as the
 * exploration, so that following a move never reads the card again.
 */
export class PersonalExplorer {
  /** Of the scans: an older one ends by itself. */
  generation = 0;
  /** @type {SavedGame[] | null} The games, once read. */
  games = null;
  /** @type {Chapter[] | null} The repertoire they are compared with. */
  book = null;
  /** Of the repertoires read, as `generation`. */
  choice = 0;
  /** @type {Side} */
  side = "white";
  /** @type {Replies | null} */
  replies = null;
  fen = "";
  /** @type {Exploration | undefined} What the opening tree says. */
  data;
  /** @type {Tally[]} */
  moves = [];

  /**
   * @param {(uci: string) => unknown} move
   * @param {(pgn: string, ply: number) => unknown} replay
   */
  constructor(move, replay) {
    this.move = move;
    this.replay = replay;
    this.status = node("small");
    this.controls = row();
    this.results = node("div");
    this.comparison = node("div");
    this.player = input(t("search-by-player"));
    this.player.oninput = () => this.render();
    this.box = node("section", "", "personal");
    this.box.hidden = true;
    this.box.append(node("strong", t("my-games")), this.status, this.controls, this.results);
    this.toggle = button(t("my-games"), () => this.open(!!this.box.hidden));
    this.toggle.setAttribute("aria-pressed", "false");
  }

  /** @param {boolean} on */
  async open(on) {
    this.box.hidden = !on;
    this.toggle.setAttribute("aria-pressed", String(on));
    this.toggle.classList.toggle("active", on);
    this.games = this.book = this.replies = null;
    this.side = "white";
    this.controls.replaceChildren();
    this.results.replaceChildren();
    this.status.textContent = "…";
    const generation = ++this.generation;
    const active = () => generation === this.generation && this.box.isConnected && isOwner();
    if (!on) return;
    try {
      await this.read(active);
    } catch (error) {
      if (!active()) return;
      this.status.textContent = t("unavailable");
      throw error;
    }
  }

  /** @param {() => boolean} active */
  async read(active) {
    const index = await indexGames(active, (text) => {
      this.status.textContent = text;
    });
    if (!index || !active()) return;
    const { games, skipped, limited } = index;
    this.status.textContent = joined(
      `${t("games")} ${games.length}`,
      skipped > 0 && `${t("skipped")} ${skipped}`,
      limited && t("index-limit-reached"),
    );
    const files = await listFiles("repertoires", active);
    if (!active()) return;
    this.player.value = "";
    this.controls.append(this.player);
    if (files.length) this.controls.append(...this.repertoires(files, active));
    this.games = games;
    this.render();
  }

  /**
   * The repertoire to compare the games with, and its side.
   * @param {string[]} files
   * @param {() => boolean} active
   */
  repertoires(files, active) {
    const side = choose(
      t("side"),
      [
        ["white", t("white")],
        ["black", t("black")],
      ],
      this.side,
      (value) => this.compareWith(this.book, value === "black" ? "black" : "white"),
    );
    side.label.hidden = true;
    const file = choose(
      t("repertoire"),
      [["", t("off")], ...files.map((name) => /** @type {const} */ ([name, name]))],
      "",
      async (name) => {
        const choice = ++this.choice;
        side.label.hidden = true;
        this.compareWith(null, this.side);
        if (!name) return;
        const wanted = () => active() && choice === this.choice;
        try {
          const book = await openStudy(name);
          if (!wanted()) return;
          this.compareWith(book, sideOf(book[0]));
          side.select.value = this.side;
          side.label.hidden = false;
        } catch (error) {
          if (!wanted()) return;
          file.select.value = "";
          report(error);
        }
      },
    );
    return [file.label, side.label];
  }

  /**
   * @param {Chapter[] | null} book
   * @param {Side} side
   */
  compareWith(book, side) {
    this.book = book;
    this.side = side;
    this.replies = book && repertoireReplies(book, side);
    this.render();
  }

  /**
   * Follows the exploration to a position, then to what the board says of it.
   * @param {string} fen
   * @param {Exploration} [data]
   */
  update(fen, data) {
    if (data && this.fen === fen && this.data && !this.data.sampleBusy) return;
    this.fen = fen;
    this.data = data;
    if (data) this.compare();
    else this.render();
  }

  render() {
    if (!this.games) return;
    const side = this.book ? this.side : undefined;
    const { matches, moves } = atPosition(this.games, this.fen, this.player.value, side);
    this.moves = moves;
    this.results.replaceChildren(
      node("strong", joined(t("position"), `${matches.length} / ${this.games.length}`)),
    );
    if (matches.length < 5)
      this.results.append(node("small", t(matches.length ? "small-sample" : "no-games")));
    this.compare();
    this.results.append(
      this.comparison,
      paged(matches, (items) => wrap("div", "", ...items.map((match) => this.card(match)))),
    );
  }

  /**
   * Sets the player's moves beside the tree's. The board's answer comes late, and must not reset
   * the list of games or the chosen training answer.
   */
  compare() {
    if (!this.games) return;
    const { fen, data, comparison } = this;
    const tree = new Map(data?.moves.map((m) => [m.uci, m]));
    const local = new Map(this.moves.map((m) => [m.uci, m]));
    const candidates = new Set([...local.keys(), ...tree.keys()]);
    comparison.replaceChildren();
    if (candidates.size) {
      const { table, body } = comparisonTable([t("move"), t("my-games"), t("opening-tree")]);
      for (const uci of candidates) {
        const line = body.insertRow();
        line.insertCell().append(button(notation(fen, [uci]), () => this.move(uci)));
        const mine = local.get(uci);
        const cell = line.insertCell();
        cell.textContent = counts(mine);
        if (mine?.unknown) cell.append(node("small", `+ ${mine.unknown} ?`));
        line.insertCell().textContent = counts(tree.get(uci));
      }
      const legend = joined(t("wins-draws-losses"), t(sideToMove(fen)), `? ${t("unknown")}`);
      comparison.append(node("small", legend), table);
    }
    if (!data || data.sampleBusy) return;
    const { sample } = data;
    const known = !sample ? "unavailable" : sample.games ? "top-eight-moves" : "no-games";
    comparison.append(
      node("small", joined(t("opening-tree"), sample?.source, eloRange(sample?.range), t(known))),
    );
  }

  /** @param {Match} match */
  card({ game, ply }) {
    const { White, Black, Result, Date: date } = game.h;
    const item = node("div", "", "match");
    item.append(
      node("strong", `${White || "?"} – ${Black || "?"}`),
      node("small", joined(!date?.includes("?") && date, Result, game.line[ply].san)),
    );
    const actions = row(button(t("replay"), () => this.replay(gameText(game), ply)));
    const miss = this.replies && firstDeparture(game, this.replies);
    if (miss) {
      const label = numbered(miss.move.fen, miss.move.san);
      const expected = [...miss.choices.values()].join(", ");
      item.append(node("small", `${t("first-departure")} · ${label} → ${expected}`));
      actions.append(
        button(label, () => this.replay(gameText(game), miss.ply)),
        ...this.lesson(miss.move, miss.choices, this.side === "white" ? White : Black),
      );
    }
    item.append(actions);
    return item;
  }

  /**
   * Makes an exercise of a departure from the repertoire.
   * @param {Step} move
   * @param {Map<string, string>} choices
   * @param {string | undefined} player
   */
  lesson(move, choices, player) {
    const replies = [...choices];
    let [[answer]] = replies;
    const add = button(t("add-to-training"), () => {
      const task = exercise(move.fen, answer, player, move.uci);
      if (!task) return notice(t("no-exercises"));
      save("practiceReviews", mergeReviews(stored("practiceReviews"), [task]));
      notice(t("changes-saved"));
    });
    if (replies.length === 1) return [add];
    const list = choose(t("repertoire"), replies, answer, (value) => {
      answer = value;
    });
    return [list.label, add];
  }
}

/** @param {string} name */
async function openStudy(name) {
  const response = await openFile("repertoires", name);
  if (sizeOf(response) >= maxStudy) {
    await response.body?.cancel();
    throw new Refusal("repertoire-too-long");
  }
  return readStudy(await response.text());
}

/** @param {{ wins: number, draws: number, losses: number } | undefined} results */
const counts = (results) =>
  results ? [results.wins, results.draws, results.losses].join(" / ") : "—";
