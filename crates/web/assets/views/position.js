import { ask, command } from "../api.js";
import { askPromotion, correctionText, diagram, draw, figure, pieceLabel } from "../board.js";
import { Chess } from "../chess.js";
import {
  button,
  checkbox,
  choose,
  iconButton,
  input,
  node,
  notice,
  panel,
  row,
  title,
  wrap,
} from "../dom.js";
import { t } from "../locale.js";
import { castlingOptions, corrections, enPassantOptions, fullFen, paint } from "../position.js";
import { navigate, showBoard, underway } from "../router.js";
import { game as live, store } from "../store.js";
import { photograph } from "./photograph.js";
import { puzzleEditor } from "./puzzles.js";
import { sendPosition } from "./setup.js";
import { exploreVariations } from "./variations.js";

/** @import { Move, Square } from "../chess.js" */

const EMPTY = "8/8/8/8/8/8/8/8 w - - 0 1";
/** How many edits can be taken back. */
const KEPT = 64;

/**
 * Shows a position, which moves or the palette change.
 * @param {Chess} game
 */
export function editPosition(game) {
  store.tab = "Analyse";
  showBoard();
  new PositionEditor(game).render();
}

class PositionEditor {
  /** @type {string | null} The square a move leaves. */
  pick = null;
  /** @type {string | null} The palette's piece, or a space to empty squares. */
  brush = null;
  /** @type {string | null} A position made by hand. It may have no kings yet: the legal moves of `game` stay apart. */
  draft = null;
  /** Whether the page helps to set the position up on the physical board. */
  guiding = false;
  /** @type {(string | null)[]} */
  history = [];
  /** @type {Move | null} */
  lastMove = null;

  // What `render` draws anew each time.
  /** The position drawn. */
  current = "";
  fen = input("FEN");
  error = node("p");
  setup = node("details");
  guide = node("div");
  sensor = node("p");
  resume = node("button");
  read = node("button");
  compare = node("button");

  /** @param {Chess} game */
  constructor(game) {
    this.game = game;
  }

  get position() {
    return this.draft ?? fullFen(this.game, this.lastMove);
  }

  /** @param {string} next */
  edit(next, tool = this.brush) {
    if (next !== this.position) {
      if (this.history.length === KEPT) this.history.shift();
      this.history.push(this.draft);
    }
    this.draft = next;
    this.choosePiece(tool);
  }

  /** @param {string | null} piece */
  choosePiece(piece) {
    this.brush = piece;
    this.pick = null;
    this.guiding = false;
    this.render(true);
  }

  takeBack() {
    if (this.history.length) this.draft = this.history.pop() ?? null;
    else if (!this.draft && this.game.undo())
      this.lastMove = this.game.history({ verbose: true }).at(-1) ?? null;
    this.pick = null;
    this.guiding = false;
    this.render(this.setup.open);
  }

  /**
   * Draws everything.
   * @param {boolean} [expanded] Whether the palette is open.
   * @param {string} [typed] What the FEN field holds.
   */
  render(expanded = !!this.brush, typed = this.position) {
    this.current = this.position;
    this.fen = input("FEN", typed);
    this.fen.maxLength = 128;
    this.fen.spellcheck = false;
    this.fen.autocapitalize = "off";
    this.fen.readOnly = this.guiding;
    this.error = node("p", "", "corrections");
    this.error.hidden = true;
    this.error.setAttribute("role", "alert");
    this.fen.oninput = () => {
      this.error.hidden = true;
    };
    this.setup = this.palette();
    this.setup.open = expanded;
    this.followBoard();
    panel.replaceChildren(
      ...(this.guiding
        ? [
            title(t("guide-placement")),
            this.guide,
            this.sensor,
            row(this.compare, this.flip(), this.resume),
            this.fen,
            this.error,
          ]
        : [
            title(t("analyse")),
            node("p", this.draft ? "" : this.game.history().join(" ")),
            this.fen,
            this.error,
            this.tools(),
            button(t("photo-import"), () => photograph((fen) => this.edit(fen, " "))),
            this.setup,
            row(this.read, this.compare, this.resume),
            this.sensor,
          ]),
      this.uses(),
      button(t("live"), () => navigate("Play")),
    );
  }

  /** @param {string} text */
  fail(text) {
    this.error.textContent = text;
    this.error.hidden = false;
  }

  /** Whether the FEN field says what the board shows; tells the player if not. */
  isShown(typed = this.fen.value) {
    if (typed !== this.current) this.fail(t("import-fen-first"));
    return typed === this.current;
  }

  /**
   * Hands over the FEN that was typed, once the board finds it legal.
   * @param {(position: Chess, fen: string) => unknown} action
   */
  async checked(action) {
    const { fen } = this;
    const typed = fen.value;
    const value = typed.trim().replace(/\s+/g, " ");
    let position;
    try {
      position = new Chess(value);
    } catch {
      return this.fail(t("invalid-position"));
    }
    const legal = await ask({ isLegal: { fen: value } });
    if (!fen.isConnected || typed !== fen.value) return;
    if (!legal) return this.fail(t("invalid-position"));
    this.error.hidden = true;
    return action(position, value);
  }

  /** @param {string} square */
  click(square) {
    if (!this.isShown()) return;
    if (this.brush) return this.edit(paint(this.current, square, this.brush));
    if (this.draft) return this.fail(t("finish-editing"));
    const from = this.pick;
    this.pick = from ? null : square;
    if (!from) return this.board();
    if (from !== square) this.play(from, square);
    this.render();
  }

  /**
   * @param {string} from
   * @param {string} to
   */
  play(from, to) {
    const promotes = this.game.get(/** @type {Square} */ (from))?.type === "p" && /[18]$/.test(to);
    try {
      this.lastMove = this.game.move({ from, to, promotion: promotes ? askPromotion() : "q" });
    } catch {
      notice(t("try-again"));
    }
  }

  /** @param {ReturnType<typeof corrections>} [changes] */
  board(changes) {
    draw(this.current, this.guiding ? null : (square) => this.click(square), {
      changes,
      marked: [this.pick],
    });
  }

  // ---- The physical board ----

  /** Makes what depends on the physical board, and keeps it up to date. */
  followBoard() {
    const { fen } = this;
    this.guide = node("div", "", "placement");
    this.guide.setAttribute("role", "status");
    this.sensor = node("p", t("occupancy-only"), "muted");
    this.resume = button(t("resume"), async () => {
      await command("resume");
      if (!fen.isConnected) return;
      this.guiding = false;
      this.render(false);
    });
    this.read = button(t("physical-board"), () => {
      const { actual, occupied } = live();
      if (actual && !occupied) this.edit(`${actual} ${this.current.split(" ")[1]} - - 0 1`, null);
    });
    this.compare = button(t(this.guiding ? "back" : "guide-placement"), () => this.toggleGuide());
    let seen = "";
    underway.refresh = () => {
      const { actual, occupied, paused, connected } = live();
      const key = JSON.stringify([actual, occupied, paused, connected]);
      if (key === seen) return;
      seen = key;
      this.refresh();
    };
    underway.refresh();
  }

  async toggleGuide() {
    if (this.guiding) {
      this.guiding = false;
      return this.render(this.setup.open);
    }
    const { fen } = this;
    await this.checked(async (_, value) => {
      if (!this.isShown(value)) return;
      if (!live().paused) {
        if (!confirm(t("pause-to-set-up"))) return;
        await command("pause");
        if (!fen.isConnected) return;
      }
      this.guiding = true;
      this.brush = this.pick = null;
      this.render(false);
    });
  }

  refresh() {
    const state = live();
    const available = !!(state.actual || state.occupied);
    const changes = this.guiding && state.paused ? corrections(this.current, state) : [];
    this.resume.hidden = !state.paused;
    this.read.disabled = !state.actual || !!state.occupied;
    this.sensor.hidden = !state.occupied;
    this.compare.disabled = !this.guiding && !available;
    this.board(changes);
    this.guide.hidden = !this.guiding;
    if (!this.guiding) return;
    const text = !state.paused
      ? t("pause-to-set-up")
      : !available
        ? t("board-disconnected")
        : changes.length
          ? correctionText(changes)
          : t("board-matches");
    this.guide.replaceChildren(node("p", text, changes.length ? "corrections" : ""));
  }

  // ---- The panel's parts ----

  flip() {
    return button(t("flip"), () => {
      store.reversed = !store.reversed;
      this.render(this.setup.open, this.fen.value);
    });
  }

  tools() {
    return row(
      button(t("import"), () => this.checked(editPosition)),
      button(t("copy-fen"), () => this.copy()),
      button("PNG", () => this.checked((_, value) => diagram(value))),
      this.flip(),
      button(t("take-back"), () => this.takeBack()),
    );
  }

  /** The page is not served over HTTPS: a browser may then have no clipboard to offer. */
  async copy() {
    this.fen.focus();
    this.fen.select();
    try {
      if (navigator.clipboard) await navigator.clipboard.writeText(this.fen.value);
      else if (!document.execCommand("copy")) return notice(t("copy-fen-by-hand"));
      notice(t("fen-copied"));
    } catch {
      notice(t("copy-fen-by-hand"));
    }
  }

  /** What to do with the position. */
  uses() {
    /** @param {"play" | "analyse"} op */
    const replace = (op) =>
      this.checked((position, value) => {
        if (!this.isShown(value)) return;
        if (position.isGameOver()) return this.fail(t("game-over"));
        return sendPosition(value, op);
      });
    return row(
      button(
        t("explore-variations"),
        () => this.checked((_, value) => this.isShown(value) && exploreVariations(value)),
        "",
      ),
      button(t("save-as-puzzle"), () => this.checked((_, value) => puzzleEditor({ fen: value }))),
      button(t("play-from-here"), () => replace("play")),
      button(t("analyse-on-device"), () => replace("analyse")),
    );
  }

  /** The pieces to place, and what a FEN says besides them. */
  palette() {
    const box = wrap("details", "", node("summary", t("setup")));
    for (const group of ["KQRBNP", "kqrbnp"]) {
      const pieces = Array.from(group, (piece) => {
        const choice = button(
          "",
          () => this.isShown() && this.choosePiece(piece),
          piece === this.brush ? "" : "quiet",
        );
        choice.append(figure(piece));
        choice.setAttribute("aria-label", pieceLabel(piece));
        choice.setAttribute("aria-pressed", String(piece === this.brush));
        return choice;
      });
      box.append(wrap("div", "palette", ...pieces));
    }
    box.append(
      row(
        iconButton(
          "×",
          t("empty-square"),
          () => this.choosePiece(" "),
          this.brush === " " ? "" : "quiet",
        ),
        button(t("clear-board"), () => this.edit(EMPTY, "K")),
        iconButton("↺", t("starting-position"), () => this.edit(new Chess().fen(), " ")),
        button(t("play"), () => this.checked(editPosition), ""),
      ),
      ...this.fields(),
    );
    return box;
  }

  /** The side to move, the castling rights and the en passant square. */
  fields() {
    const parts = this.current.split(" ");
    const [placement, side, rights, target] = parts;
    /** @param {Record<number, string>} changes By the field's place in the FEN. */
    const set = (changes) => this.edit(Object.assign(parts, changes).join(" "));
    const allowed = castlingOptions(placement);
    const flags = Array.from("KQkq", (right) => {
      const flag = checkbox(right);
      flag.disabled = !allowed.includes(right);
      flag.checked = rights.includes(right);
      flag.onchange = () =>
        set({ 2: Array.from("KQkq", (r, i) => (flags[i].checked ? r : "")).join("") || "-" });
      return flag;
    });
    const squares = ["-", ...enPassantOptions(placement, side)];
    return [
      choose(
        t("side"),
        [
          ["w", t("white")],
          ["b", t("black")],
        ],
        side,
        (value) => set({ 1: value, 3: "-" }),
      ).label,
      node("small", t("castling")),
      row(...flags.map((flag) => wrap("label", "row", flag, flag.placeholder))),
      choose(
        t("en-passant"),
        squares.map((square) => [square, square]),
        target,
        (value) => set(value === "-" ? { 3: value } : { 3: value, 4: "0" }),
      ).label,
    ];
  }
}
