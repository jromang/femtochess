import { act, api, request } from "../api.js";
import { hex } from "../backup.js";
import { draw } from "../board.js";
import { Chess } from "../chess.js";
import { $, button, choose, download, node, notice, page, panel, row, wrap } from "../dom.js";
import { Refusal } from "../errors.js";
import { t } from "../locale.js";
import { addMove, chapter, coverage, readStudy, writeStudy } from "../repertoire.js";
import { navigate } from "../router.js";
import { hooks, store } from "../store.js";

export function studyError(error) {
  notice(t(error instanceof Refusal ? error.id : "invalid-request"));
}

export async function editStudy(name = "", index = 0) {
  const origin = page.firstChild;
  const { sha256 } = await import("../hash.min.js");
  const encode = (text) => new TextEncoder().encode(text);
  let digest, chapters;
  try {
    if (name) {
      const response = await request("file", name, {
        "X-Collection": "repertoires",
      });
      if (Number(response.headers.get("content-length")) >= 2 * 1024 * 1024)
        throw new Refusal("repertoire-too-long");
      const data = new Uint8Array(await response.arrayBuffer());
      digest = hex(sha256(data));
      chapters = readStudy(new TextDecoder("utf-8", { fatal: true }).decode(data));
    } else {
      const event = prompt(t("new-repertoire"))?.trim();
      if (!event) return;
      chapters = [chapter(event)];
    }
  } catch (error) {
    return studyError(error);
  }
  if (
    store.tab !== "Games" ||
    origin !== page.firstChild ||
    !store.state ||
    store.state.guest ||
    store.state.online
  )
    return;
  const previous = store.reversed;
  let side = chapters[index].headers.Orientation?.toLowerCase() === "black" ? "black" : "white";
  let current = chapters[index].root,
    dirty = !name,
    pending = false,
    pick;
  if (name) {
    try {
      writeStudy(chapters, side);
    } catch (error) {
      studyError(error);
    }
  }
  let summary = coverage(chapters, side);
  store.reversed = side === "black";
  store.tab = "Editor";
  page.hidden = true;
  $("workspace").hidden = false;
  $("topSide").hidden = $("bottomSide").hidden = true;
  const editor = (hooks.leaveEditor = {
    dirty: () => dirty,
    exit: (force) => {
      if (!force && (pending || (dirty && !confirm(t("discard-changes"))))) return false;
      store.reversed = previous;
      hooks.leaveEditor = null;
      return true;
    },
  });
  function change() {
    dirty = true;
    summary = coverage(chapters, side);
  }
  function show(at) {
    current = at;
    pick = null;
    render();
  }
  function click(square) {
    if (pending) return;
    const game = new Chess(current.fen);
    const piece = game.get(square);
    if (piece?.color === game.turn()) {
      pick = pick === square ? null : square;
      draw(current.fen, click, null, pick ? [pick] : []);
      return;
    }
    const from = pick;
    pick = null;
    if (!from) return;
    const choices = game.moves({ square: from, verbose: true }).filter((m) => m.to === square);
    if (!choices.length) {
      draw(current.fen, click);
      return notice(t("try-again"));
    }
    const promotion = choices.length > 1 ? prompt("Q R B N", "Q")?.toLowerCase() : undefined;
    const move = choices.find((m) => m.promotion === promotion);
    if (!move) return;
    const known = current.children.find((child) => child.lan === move.lan);
    if (known) return show(known);
    if (summary.moves >= 20000) return notice(t("repertoire-too-long"));
    const next = addMove(current, move.san);
    change();
    show(next);
  }
  async function persist(copy) {
    let text;
    try {
      text = writeStudy(chapters, side);
    } catch (error) {
      return studyError(error);
    }
    const edit = name && !copy;
    if (edit && !confirm(t("update-repertoire"))) return;
    const stem = chapters[0].headers.Event || name || "repertoire";
    pending = true;
    render();
    try {
      if (edit && !(await act("editOpening"))) return notice(t("board-busy"));
      const result = await api(
        "repertoires",
        text,
        edit
          ? { "X-Restore-Name": hex(encode(name)), "X-Original": digest }
          : { "X-Name": stem.replace(/[^a-zA-Z0-9_-]/g, "_").slice(0, 70) },
      );
      name = result.name;
      digest = hex(sha256(encode(text)));
      dirty = false;
      notice(t("changes-saved"));
    } catch (error) {
      notice(edit && error.message === "409" ? t("repertoire-changed") : t("invalid-request"));
    } finally {
      pending = false;
      if (hooks.leaveEditor === editor) render();
    }
  }
  async function train() {
    try {
      writeStudy(chapters, side);
    } catch (error) {
      return studyError(error);
    }
    if (!confirm(t("start-on-board"))) return;
    pending = true;
    render();
    try {
      await act("trainOpening", name, {
        digest,
        side,
        confirmed: true,
        paused: store.state.paused,
      });
      if (hooks.leaveEditor !== editor) return;
      notice(t("follow-the-board"));
    } catch {
      notice(t("training-refused"));
    } finally {
      pending = false;
      if (hooks.leaveEditor === editor) render();
    }
  }
  function render() {
    const entry = chapters[index];
    const parent = current.parent;
    const path = [];
    for (let n = current; n.parent && path.length < 48; n = n.parent) path.unshift(n);
    const line = wrap(
      "div",
      "row repertoire-path",
      button("|◀", () => show(entry.root)),
      ...path.map((n) => button(n.label, () => show(n), n === current ? "quiet active" : "quiet")),
    );
    const note = node("textarea");
    note.rows = 2;
    note.placeholder = t("comment");
    note.setAttribute("aria-label", t("comment"));
    note.value = current.comment;
    const saveButton = button(t("save"), () => persist(false), "");
    const start = button(t("physical-board"), train);
    const filename = node("small", name || entry.headers.Event, "muted");
    const update = () => {
      saveButton.disabled = !dirty;
      start.disabled = dirty || !summary.ready;
      filename.textContent = (dirty ? "● " : "") + (name || entry.headers.Event);
    };
    note.oninput = () => {
      dirty = true;
      current.comment = note.value;
      update();
    };
    const controls = row(
      saveButton,
      start,
      button("PGN", () => {
        try {
          download(name || "repertoire.pgn", writeStudy(chapters, side));
        } catch (e) {
          studyError(e);
        }
      }),
      ...(name ? [button(t("save-a-copy"), () => persist(true))] : []),
      button(t("back"), () => navigate("Games")),
    );
    const options = row(
      choose(
        t("side"),
        [
          ["white", t("white")],
          ["black", t("black")],
        ],
        side,
        (value) => {
          side = value;
          store.reversed = side === "black";
          change();
          show(current);
        },
      ),
      button(t("flip"), () => {
        store.reversed = !store.reversed;
        show(current);
      }),
    );
    if (chapters.length > 1) {
      const select = node("select");
      select.setAttribute("aria-label", t("chapter"));
      chapters.forEach((c, i) =>
        select.add(new Option(i + 1 + " · " + (c.headers.Event || "?"), i, false, i === index)),
      );
      select.onchange = () => {
        index = Number(select.value);
        show(chapters[index].root);
      };
      options.prepend(select);
    }
    const actions = row();
    if (parent) {
      actions.append(button("◀", () => show(parent)));
      if (parent.children[0] !== current)
        actions.append(
          button(t("make-main-line"), () => {
            parent.children.splice(parent.children.indexOf(current), 1);
            parent.children.unshift(current);
            change();
            show(current);
          }),
        );
      actions.append(
        button(t("delete"), () => {
          if (!confirm(t("delete-moves"))) return;
          parent.children.splice(parent.children.indexOf(current), 1);
          change();
          show(parent);
        }),
      );
    }
    const { gaps } = summary;
    const gap = button(t("missing-replies") + " · " + gaps.length, () => {
      const next = gaps[(gaps.findIndex((g) => g.at === current) + 1) % gaps.length];
      index = next.index;
      show(next.at);
    });
    gap.disabled = !gaps.length;
    actions.append(gap);
    const replies = wrap(
      "div",
      "row repertoire-choices",
      ...current.children.map((n, i) =>
        button(n.label, () => show(n), i ? "quiet" : "quiet active"),
      ),
    );
    const hint = node(
      "small",
      t(current.fen.split(" ")[1] === "w" ? "white" : "black") + " · " + t("add-a-branch"),
    );
    const form = wrap(
      "div",
      "study-editor",
      filename,
      options,
      line,
      hint,
      replies,
      note,
      actions,
      controls,
    );
    update();
    if (pending) form.inert = true;
    panel.replaceChildren(form);
    line.scrollLeft = line.scrollWidth;
    draw(
      current.fen,
      click,
      null,
      current.lan ? [current.lan.slice(0, 2), current.lan.slice(2, 4)] : [],
    );
  }
  render();
}
