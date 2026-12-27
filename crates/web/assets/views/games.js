import { ask, listFiles, openFile } from "../api.js";
import { Chess } from "../chess.js";
import {
  $,
  button,
  checkbox,
  choose,
  download,
  iconButton,
  input,
  joined,
  modal,
  node,
  notice,
  page,
  row,
  run,
  title,
  wrap,
} from "../dom.js";
import { t } from "../locale.js";
import { gamesOf, gameText, noteId, parserText, tagTexts } from "../pgn.js";
import { navigate } from "../router.js";
import { addRecord } from "../stats.js";
import { isOwner, save, store, stored } from "../store.js";
import { mergeReviews, tutorExercises } from "../training.js";
import { backups } from "./backup.js";
import { importer } from "./import.js";
import { lichessImporter } from "./lichess.js";
import { editStudy } from "./repertoire.js";
import { startReview } from "./replay.js";
import { playerStats } from "./results.js";
import { trainingTools } from "./training.js";
import { exploreVariations } from "./variations.js";

/** @import { Folder } from "../api-types.d.ts" */
/** @import { Item, Played } from "../stats.js" */
/** @import { Exercise } from "../training.js" */
/**
 * A game of a file: `part` is its place there, `words` what a search looks into. When chess.js
 * does not read it, it is `unknown` and can only be downloaded.
 * @typedef {Item & { id: string, name: string, part: number, words: string }} Entry
 */

/** How many cards are added at a time. */
const PAGE = 24;
const MAX_EXERCISES = 512;

/** @param {"Games" | "Train"} view */
export function games(view) {
  return view === "Train" ? new Training().open() : new Library(store.folder).open();
}

/**
 * Cards made from the files of a collection. The board gives one file at a time: they are read as
 * long as cards are missing.
 * @template T
 */
class Shelf {
  /** @type {string[]} The files. */
  names = [];
  /** How many of them were read. */
  read = 0;
  shown = PAGE;
  busy = false;
  cards = node("div", "", "grid");
  progress = node("p", "…", "muted");

  /**
   * @param {"Games" | "Train"} view
   * @param {Folder} folder
   * @param {string} placeholder
   */
  constructor(view, folder, placeholder) {
    this.view = view;
    this.folder = folder;
    this.search = input(placeholder);
    this.search.oninput = () => {
      this.shown = PAGE;
      this.filter();
      run(() => this.load());
    };
    this.more = button(t("next"), async () => {
      this.shown += PAGE;
      this.filter();
      await this.load();
    });
    this.more.hidden = true;
  }

  /** What goes above the cards. @returns {Node[]} */
  tools() {
    return [];
  }
  /** The entries that the search finds. @returns {T[]} */
  filtered() {
    return [];
  }
  /** Whether nothing more is taken from the files. */
  isFull() {
    return false;
  }
  /**
   * Takes a game of a file.
   * @param {string} _name
   * @param {number} _part
   * @param {string} _raw
   */
  add(_name, _part, _raw) {}
  /** @param {T} _item @returns {Node} */
  card(_item) {
    return row();
  }
  /** What is said above the cards. @param {T[]} _items */
  summary(_items) {
    return "";
  }

  isCurrent() {
    return store.tab === this.view && page.contains(this.cards);
  }

  async open() {
    page.append(...this.tools(), this.progress, this.cards, this.more);
    this.names = await listFiles(this.folder, () => this.isCurrent());
    if (this.isCurrent()) await this.load();
  }

  filter() {
    const items = this.filtered();
    this.cards.replaceChildren(...items.slice(0, this.shown).map((item) => this.card(item)));
    this.progress.textContent = this.summary(items);
    this.more.hidden =
      this.shown >= items.length && (this.read >= this.names.length || this.isFull());
    this.more.disabled = this.busy;
  }

  /** Reads files until the cards are there, or all of them. */
  async load(all = false) {
    if (this.busy) return;
    this.busy = true;
    this.more.disabled = true;
    try {
      while (
        this.read < this.names.length &&
        !this.isFull() &&
        this.isCurrent() &&
        (all || this.filtered().length < this.shown)
      ) {
        const name = this.names[this.read];
        const text = await (await openFile(this.folder, name)).text();
        this.read++;
        if (!this.isCurrent()) return;
        for (const [part, raw] of gamesOf(text).entries()) {
          if (this.isFull()) break;
          this.add(name, part, raw);
        }
        this.progress.textContent = `${this.read} / ${this.names.length}`;
      }
    } finally {
      this.busy = false;
      if (this.isCurrent()) this.filter();
    }
  }
}

/** @param {string} raw */
function parsed(raw) {
  const game = new Chess();
  try {
    game.loadPgn(parserText(raw));
    return game;
  } catch {
    // The card shows it as a file to download, and training leaves it out.
    return null;
  }
}

/** The tutor's corrections, and the turning points kept from the replays. @extends {Shelf<Exercise>} */
class Training extends Shelf {
  /** @type {Map<string, Exercise>} */
  exercises = new Map();
  /** @type {Record<string, Record<string, string>>} */
  headers = stored("headers");

  constructor() {
    super("Train", "games", t("search-by-player"));
    this.trainer = trainingTools(
      () => this.filter(),
      async () => {
        if (this.busy) return;
        await this.load(true);
        if (this.isCurrent()) return this.filtered();
      },
    );
    for (const item of mergeReviews(stored("practiceReviews"), [])) this.keep(item);
  }

  /** @param {Exercise} item */
  keep(item) {
    if (!this.isFull() && !this.exercises.has(item.key)) this.exercises.set(item.key, item);
  }

  tools() {
    return [row(this.search, button(t("import"), importer, "")), this.trainer.controls];
  }
  filtered() {
    const words = this.search.value.toLocaleLowerCase();
    return [...this.exercises.values()].filter((item) =>
      item.player.toLocaleLowerCase().includes(words),
    );
  }
  isFull() {
    return this.exercises.size >= MAX_EXERCISES;
  }
  /** @type {Shelf<Exercise>["add"]} */
  add(name, part, raw) {
    const game = parsed(raw);
    if (!game) return;
    const headers = { ...game.getHeaders(), ...this.headers[noteId("games", name, part)] };
    for (const exercise of tutorExercises(game, headers)) {
      this.keep(exercise);
      if (this.isFull()) return;
    }
  }
  /** @param {Exercise} item */
  card(item) {
    return this.trainer.card(item);
  }
  /** @param {Exercise[]} items */
  summary(items) {
    this.trainer.update(items, this.busy);
    if (this.isFull()) return t("exercise-limit-reached");
    if (this.read < this.names.length) return `${this.read} / ${this.names.length}`;
    if (items.length) return "";
    return t(this.exercises.size ? "no-exercises" : "training-empty");
  }
  async load(all = false) {
    if (!this.busy) this.trainer.update(this.filtered(), true);
    await super.load(all);
  }
}

/** The games or the repertoires of the card. @extends {Shelf<Entry>} */
class Library extends Shelf {
  /** @type {Entry[]} */
  entries = [];
  /** @type {Set<string>} The games ticked. */
  selected = new Set();
  /** @type {Record<string, string>} What this browser notes about the games, by `noteId`. */
  notes = stored("notes");
  /** @type {Record<string, Record<string, string>>} And how it corrects their headers. */
  headers = stored("headers");
  plain = checkbox(t("main-line"));
  white = input(t("white"));
  black = input(t("black"));

  /** @param {Folder} folder */
  constructor(folder) {
    super("Games", folder, t("search"));
    this.white.oninput = this.search.oninput;
    this.black.oninput = this.search.oninput;
  }

  tools() {
    const { folder, plain } = this;
    const studies = folder === "repertoires";
    return [
      row(
        choose(
          t("collection"),
          [
            ["games", t("games")],
            ["repertoires", t("repertoire")],
          ],
          folder,
          (value) => {
            store.folder = value === "repertoires" ? "repertoires" : "games";
            return navigate("Games");
          },
        ).label,
        this.search,
        ...(studies ? [] : [this.white, this.black]),
        button(t("import"), importer, ""),
        button("Lichess", lichessImporter),
        studies
          ? button(t("new-repertoire"), () => editStudy())
          : button(t("personal-opening-explorer"), () =>
              exploreVariations(new Chess().fen(), true),
            ),
        button(t("download"), () => this.exportGames()),
        button(t("backup"), backups),
        wrap("label", "row", plain, t("main-line")),
        button(t("results"), async () => {
          if (this.busy) return notice(t("try-again"));
          await this.load(true);
          if (this.isCurrent()) await this.showResults();
        }),
      ),
    ];
  }
  filtered() {
    const words = this.search.value.toLocaleLowerCase();
    const white = this.white.value.trim().toLocaleLowerCase();
    const black = this.black.value.trim().toLocaleLowerCase();
    return this.entries.filter(
      ({ h, words: index }) =>
        index.includes(words) &&
        (!white || h.White?.toLocaleLowerCase().includes(white)) &&
        (!black || h.Black?.toLocaleLowerCase().includes(black)),
    );
  }
  /** @type {Shelf<Entry>["add"]} */
  add(name, part, raw) {
    const game = parsed(raw);
    const id = noteId(this.folder, name, part);
    const edits = (game && this.headers[id]) || {};
    const h = game ? { ...game.getHeaders(), ...edits } : {};
    const entry = { id, name, part, raw, edits, h, words: "", unknown: !game };
    this.index(entry);
    this.entries.push(entry);
  }
  /** @param {Entry} item */
  index(item) {
    item.words = [item.name, ...Object.values(item.h), this.notes[item.id]]
      .join(" ")
      .toLocaleLowerCase();
  }
  /** @param {Entry[]} items */
  summary(items) {
    if (!this.names.length) return t("no-games");
    return joined(`${this.read} / ${this.names.length}`, `${items.length} ${t("games")}`);
  }

  /** @param {Entry} item */
  card(item) {
    const { name, h, id, part } = item;
    const studies = this.folder === "repertoires";
    const tree = studies ? [button(t("edit-repertoire"), () => editStudy(name, part))] : [];
    if (item.unknown)
      return row(
        button(name, () => download(name, item.raw)),
        ...tree,
      );
    const event = studies && h.Event !== "?" && h.Event;
    const tag = input(t("tags"), this.notes[id] || "");
    const keepTag = () => {
      this.notes[id] = tag.value;
      save("notes", this.notes);
      this.index(item);
    };
    tag.onchange = keepTag;
    const check = checkbox(t("select"));
    check.checked = this.selected.has(id);
    check.onchange = () => {
      if (check.checked) this.selected.add(id);
      else this.selected.delete(id);
    };
    return wrap(
      "article",
      "",
      node("small", name),
      node("h3", h.ChapterName || event || `${h.White} – ${h.Black}`),
      node("p", joined(h.Date, h.Result, h.ECO, h.Opening, h.TimeControl)),
      row(
        check,
        button(t("replay"), () => startReview(gameText(item)), ""),
        button("PGN", () => download(name, gameText(item))),
        ...tree,
        button(t("edit"), () => this.edit(item)),
        iconButton("★", t("toggle-favourite"), () => {
          tag.value = tag.value.includes("★") ? tag.value.replace("★", "") : `★ ${tag.value}`;
          keepTag();
        }),
      ),
      tag,
    );
  }

  /** Corrects a game's headers, for this browser. @param {Entry} item */
  edit(item) {
    const fields = Object.entries(tagTexts).map(([key, id]) => {
      const field = input(t(id), item.h[key] || "");
      return { key, field, label: wrap("label", "", t(id), field) };
    });
    const keep = () => {
      item.edits = Object.fromEntries(fields.map(({ key, field }) => [key, field.value]));
      this.headers[item.id] = item.edits;
      save("headers", this.headers);
      Object.assign(item.h, item.edits);
      this.index(item);
      $("modal").close();
      this.filter();
    };
    modal(
      title(t("edit")),
      node("small", t("this-browser")),
      ...fields.map(({ label }) => label),
      button(t("save"), keep, ""),
    );
  }

  /** Downloads the games ticked, or all that the search finds. */
  async exportGames() {
    const { selected, plain } = this;
    if (this.busy) return notice(t("try-again"));
    const checked = this.filtered().filter((item) => selected.has(item.id));
    if (!checked.length) await this.load(true);
    if (!this.isCurrent()) return;
    const items = checked.length ? checked : this.filtered();
    if (items.length)
      download("FemtoChess.pgn", items.map((item) => gameText(item, plain.checked)).join("\n\n"));
  }

  async showResults() {
    /** @type {Map<string, Played[]>} */
    const players = new Map();
    const items = this.filtered();
    this.busy = true;
    try {
      for (const [i, item] of items.entries()) {
        if (i && i % 25 === 0) {
          this.progress.textContent = `${i} / ${items.length}`;
          await new Promise((resolve) => setTimeout(resolve, 0));
          if (!this.isCurrent()) return;
        }
        addRecord(players, item);
      }
      const device = this.folder === "games" ? await ask("progress") : null;
      if (this.isCurrent() && isOwner()) modal(title(t("results")), playerStats(players, device));
    } finally {
      this.busy = false;
      if (this.isCurrent()) this.filter();
    }
  }
}
