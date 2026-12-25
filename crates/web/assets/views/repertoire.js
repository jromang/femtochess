import { act, addFile, openFile, sizeOf, writeFile } from "../api.js";
import { hex } from "../backup.js";
import { askPromotion, draw } from "../board.js";
import { Chess } from "../chess.js";
import {
  button,
  choose,
  download,
  joined,
  node,
  notice,
  page,
  panel,
  quiet,
  report,
  row,
  wrap,
} from "../dom.js";
import { Denied, Refusal } from "../errors.js";
import { t } from "../locale.js";
import { sideToMove } from "../position.js";
import {
  addMove,
  chapter,
  coverage,
  maxMoves,
  maxStudy,
  readStudy,
  sideOf,
  writeStudy,
} from "../repertoire.js";
import { navigate, showBoard, underway } from "../router.js";
import { game, isOwner, store } from "../store.js";

/** @import { Square } from "../chess.js" */
/** @import { Chapter, Line, Move, Side } from "../repertoire.js" */
/** @typedef {(text: Uint8Array) => string} Digest */

/** How many moves of the line are buttons. */
const PATH = 48;

/**
 * Edits a repertoire of the card, or a new one that the player names.
 * @param {string} [name]
 * @param {number} [index] The chapter to open.
 */
export async function editStudy(name = "", index = 0) {
  const origin = page.firstChild;
  const { sha256 } = await import("../hash.min.js");
  /** @type {Digest} */
  const digest = (bytes) => hex(sha256(bytes));
  let study;
  try {
    study = name ? await openStudy(name, digest) : newStudy();
  } catch (error) {
    return report(error);
  }
  if (!study || store.tab !== "Games" || origin !== page.firstChild || !isOwner()) return;
  new StudyEditor(study, digest, name, index).open();
}

function newStudy() {
  const event = prompt(t("new-repertoire"))?.trim();
  return event ? { chapters: [chapter(event)], original: "" } : null;
}

/**
 * @param {string} name
 * @param {Digest} digest
 */
async function openStudy(name, digest) {
  const response = await openFile("repertoires", name);
  if (sizeOf(response) >= maxStudy) throw new Refusal("repertoire-too-long");
  const data = new Uint8Array(await response.arrayBuffer());
  const text = new TextDecoder("utf-8", { fatal: true }).decode(data);
  return { chapters: readStudy(text), original: digest(data) };
}

class StudyEditor {
  /** Whether the board is asked something: the editor waits. */
  pending = false;
  /** @type {string | null} The square a move leaves. */
  pick = null;

  /**
   * @param {{ chapters: Chapter[], original: string }} study `original` is the file's SHA-256: the
   *   board refuses to replace another version.
   * @param {Digest} digest
   * @param {string} name The file's, once there is one.
   * @param {number} index
   */
  constructor({ chapters, original }, digest, name, index) {
    this.chapters = chapters;
    this.original = original;
    this.digest = digest;
    this.name = name;
    this.index = index;
    /** @type {Line} */
    this.current = chapters[index].root;
    this.side = sideOf(chapters[index]);
    this.summary = coverage(chapters, this.side);
    /** Whether something is not saved. */
    this.dirty = !name;
  }

  open() {
    const previous = store.reversed;
    // The player learns at once if the card cannot hold it as it is.
    if (this.name) this.text();
    store.reversed = this.side === "black";
    store.tab = "Editor";
    showBoard();
    underway.editor = this;
    this.exit = (/** @type {boolean} */ force) => {
      const kept = this.pending || (this.dirty && !confirm(t("discard-changes")));
      if (!force && kept) return false;
      store.reversed = previous;
      underway.editor = null;
      return true;
    };
    this.render();
  }

  /** Whether the view may be left. @type {(force: boolean) => boolean} */
  exit = () => true;

  isOpen() {
    return underway.editor === this;
  }

  /** The study as the card keeps it, or nothing when it cannot: the player reads why. */
  text() {
    try {
      return writeStudy(this.chapters, this.side);
    } catch (error) {
      report(error);
      return null;
    }
  }

  change() {
    this.dirty = true;
    this.summary = coverage(this.chapters, this.side);
  }

  /** @param {Line} at */
  show(at) {
    this.current = at;
    this.pick = null;
    this.render();
  }

  /** @param {(string | null)[]} marked */
  board(marked) {
    draw(this.current.fen, (square) => this.click(square), { marked });
  }

  /** @param {string} square */
  click(square) {
    if (this.pending) return;
    const { current, pick: from } = this;
    const position = new Chess(current.fen);
    if (position.get(/** @type {Square} */ (square))?.color === position.turn()) {
      this.pick = from === square ? null : square;
      return this.board([this.pick]);
    }
    this.pick = null;
    if (!from) return;
    const choices = position
      .moves({ square: /** @type {Square} */ (from), verbose: true })
      .filter((m) => m.to === square);
    if (!choices.length) {
      this.board([]);
      return notice(t("try-again"));
    }
    const promotion = choices.length > 1 ? askPromotion() : undefined;
    const move = choices.find((m) => m.promotion === promotion);
    if (!move) return;
    const known = current.children.find((child) => child.lan === move.lan);
    if (known) return this.show(known);
    if (this.summary.moves >= maxMoves) return notice(t("repertoire-too-long"));
    const next = addMove(current, move.san);
    this.change();
    this.show(next);
  }

  // ---- What the board is asked ----

  /** Keeps the player from changing anything meanwhile. @param {() => Promise<void>} action */
  async wait(action) {
    this.pending = true;
    this.render();
    try {
      await action();
    } finally {
      this.pending = false;
      if (this.isOpen()) this.render();
    }
  }

  /** @param {boolean} copy */
  async persist(copy) {
    const text = this.text();
    if (text === null) return;
    const edits = !!this.name && !copy;
    if (edits && !confirm(t("update-repertoire"))) return;
    await this.wait(async () => {
      try {
        if (edits && !(await act("editOpening"))) return notice(t("board-busy"));
        const { name, original } = this;
        const stem = (this.chapters[0].headers.Event || name || "repertoire")
          .replace(/[^a-zA-Z0-9_-]/g, "_")
          .slice(0, 70);
        const written = edits
          ? await writeFile("repertoires", name, text, { original })
          : await addFile("repertoires", stem, text);
        this.name = written.name;
        this.original = this.digest(new TextEncoder().encode(text));
        this.dirty = false;
        notice(t("changes-saved"));
      } catch (error) {
        if (!edits || !(error instanceof Denied) || error.status !== 409) return report(error);
        console.warn(error);
        notice(t("repertoire-changed"));
      }
    });
  }

  async train() {
    if (this.text() === null || !confirm(t("start-on-board"))) return;
    await this.wait(async () => {
      const { name, original: digest, side } = this;
      const { paused } = game();
      try {
        await act("trainOpening", name, { digest, side, confirmed: true, paused });
        if (this.isOpen()) notice(t("follow-the-board"));
      } catch (error) {
        console.warn(error);
        notice(t("training-refused"));
      }
    });
  }

  // ---- The panel ----

  render() {
    const { current, summary } = this;
    const { Event: event } = this.chapters[this.index].headers;
    const note = node("textarea");
    note.rows = 2;
    note.placeholder = t("comment");
    note.setAttribute("aria-label", t("comment"));
    note.value = current.comment;
    const keep = button(t("save"), () => this.persist(false), "");
    const start = button(t("physical-board"), () => this.train());
    const filename = node("small", "", "muted");
    const update = () => {
      keep.disabled = !this.dirty;
      start.disabled = this.dirty || !summary.ready;
      filename.textContent = (this.dirty ? "● " : "") + (this.name || event);
    };
    note.oninput = () => {
      this.dirty = true;
      current.comment = note.value;
      update();
    };
    update();
    const line = this.line();
    const form = wrap(
      "div",
      "study-editor",
      filename,
      this.options(),
      line,
      node("small", joined(t(sideToMove(current.fen)), t("add-a-branch"))),
      wrap(
        "div",
        "row repertoire-choices",
        ...current.children.map((n, i) => button(n.label, () => this.show(n), quiet(!i))),
      ),
      note,
      this.actions(),
      row(
        keep,
        start,
        button("PGN", () => {
          const text = this.text();
          if (text !== null) download(this.name || "repertoire.pgn", text);
        }),
        ...(this.name ? [button(t("save-a-copy"), () => this.persist(true))] : []),
        button(t("back"), () => navigate("Games")),
      ),
    );
    form.inert = this.pending;
    panel.replaceChildren(form);
    line.scrollLeft = line.scrollWidth;
    this.board(current.lan ? [current.lan.slice(0, 2), current.lan.slice(2, 4)] : []);
  }

  /** The moves that lead here. */
  line() {
    const { root } = this.chapters[this.index];
    const steps = [];
    for (let n = this.current; n.parent && steps.length < PATH; n = n.parent) {
      const step = n;
      steps.unshift(button(n.label ?? "", () => this.show(step), quiet(n === this.current)));
    }
    return wrap(
      "div",
      "row repertoire-path",
      button("|◀", () => this.show(root)),
      ...steps,
    );
  }

  /** The chapter, the side and the board's direction. */
  options() {
    const side = choose(
      t("side"),
      [
        ["white", t("white")],
        ["black", t("black")],
      ],
      this.side,
      (value) => {
        this.side = /** @type {Side} */ (value);
        store.reversed = value === "black";
        this.change();
        this.show(this.current);
      },
    );
    const flip = button(t("flip"), () => {
      store.reversed = !store.reversed;
      this.show(this.current);
    });
    if (this.chapters.length === 1) return row(side.label, flip);
    const select = node("select");
    select.setAttribute("aria-label", t("chapter"));
    for (const [i, { headers }] of this.chapters.entries()) {
      const text = `${i + 1} · ${headers.Event || "?"}`;
      select.add(new Option(text, String(i), false, i === this.index));
    }
    select.onchange = () => {
      this.index = Number(select.value);
      this.show(this.chapters[this.index].root);
    };
    return row(select, side.label, flip);
  }

  /** What can be done with the move, and the next position with no reply. */
  actions() {
    const { current } = this;
    const { gaps } = this.summary;
    const { parent } = current;
    const actions = row();
    if (parent) {
      const { children } = parent;
      const at = children.indexOf(/** @type {Move} */ (current));
      actions.append(button("◀", () => this.show(parent)));
      if (at > 0)
        actions.append(
          button(t("make-main-line"), () => {
            children.unshift(...children.splice(at, 1));
            this.change();
            this.show(current);
          }),
        );
      actions.append(
        button(t("delete"), () => {
          if (!confirm(t("delete-moves"))) return;
          children.splice(at, 1);
          this.change();
          this.show(parent);
        }),
      );
    }
    const gap = button(`${t("missing-replies")} · ${gaps.length}`, () => {
      const next = gaps[(gaps.findIndex((g) => g.at === current) + 1) % gaps.length];
      this.index = next.index;
      this.show(next.at);
    });
    gap.disabled = !gaps.length;
    actions.append(gap);
    return actions;
  }
}
