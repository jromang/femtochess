import { act } from "../api.js";
import { correctionText, diagram, draw, figure } from "../board.js";
import { Chess } from "../chess.js";
import { $, button, choose, input, node, notice, page, panel, row, title, wrap } from "../dom.js";
import { t } from "../locale.js";
import { castlingOptions, corrections, enPassantOptions, fullFen, paint } from "../position.js";
import { navigate } from "../router.js";
import { hooks, store } from "../store.js";
import { puzzleEditor } from "./puzzles.js";
import { sendPosition } from "./setup.js";
import { temporary } from "./variations.js";

export function explore(game) {
  store.tab = "Analyse";
  page.hidden = true;
  $("workspace").hidden = false;
  store.revision = null;
  $("topSide").hidden = $("bottomSide").hidden = true;
  let pick,
    brush,
    draft,
    guiding = false;
  const history = [];
  let lastMove;
  const position = () => draft ?? fullFen(game, lastMove);
  // A draft may have no kings yet. Keep it separate from the legal move history.
  function edit(next, tool = brush) {
    if (next !== position()) {
      if (history.length === 64) history.shift();
      history.push(draft);
    }
    draft = next;
    brush = tool;
    pick = null;
    guiding = false;
    render(true);
  }
  function render(expanded = !!brush, fieldValue = position()) {
    const current = position(),
      parts = current.split(" ");
    const fen = input("FEN", fieldValue);
    fen.maxLength = 128;
    fen.spellcheck = false;
    fen.autocapitalize = "off";
    const error = node("p", "", "corrections");
    error.hidden = true;
    error.setAttribute("role", "alert");
    const fail = (message) => {
      error.textContent = message;
      error.hidden = false;
    };
    fen.oninput = () => {
      error.hidden = true;
    };
    async function checked(action, value = fen.value.trim().replace(/\s+/g, " ")) {
      const original = fen.value;
      let next;
      try {
        next = new Chess(value);
      } catch {
        return fail(t("invalid-position"));
      }
      const legal = await act("validatePosition", value);
      if (!fen.isConnected || original !== fen.value) return;
      if (!legal) return fail(t("invalid-position"));
      error.hidden = true;
      return action(next, value);
    }
    const click = (sq) => {
      if (fen.value !== current) return fail(t("import-fen-first"));
      if (brush) return edit(paint(current, sq, brush));
      if (draft) return fail(t("finish-editing"));
      if (!pick) {
        pick = sq;
        draw(current, click, null, [sq]);
        return;
      }
      const from = pick;
      pick = null;
      if (from !== sq) {
        const promote = game.get(from)?.type === "p" && /[18]$/.test(sq);
        try {
          lastMove = game.move({
            from,
            to: sq,
            promotion: promote ? prompt("Q R B N", "Q")?.toLowerCase() : "q",
          });
        } catch {
          notice(t("try-again"));
        }
      }
      render();
    };
    const resume = button(t("resume"), async () => {
      await act("resume");
      guiding = false;
      render(false);
    });
    const guide = node("div", "", "placement");
    guide.setAttribute("role", "status");
    const read = button(t("physical-board"), () => {
      if (!store.state.actual || store.state.occupied) return;
      edit(store.state.actual + " " + parts[1] + " - - 0 1", null);
    });
    const compare = button(
      guiding ? t("back") : t("guide-placement"),
      () => {
        if (guiding) {
          guiding = false;
          render(expanded);
        } else {
          return checked(async (next, value) => {
            if (value !== current) return fail(t("import-fen-first"));
            if (!store.state.paused) {
              if (!confirm(t("pause-to-set-up"))) return;
              await act("pause");
              if (!fen.isConnected) return;
            }
            guiding = true;
            brush = pick = null;
            render(false);
          });
        }
      },
      "quiet",
    );
    const sensor = node("p", t("occupancy-only"), "muted");
    let last;
    hooks.refreshGuide = () => {
      const key = JSON.stringify([
        store.state.actual,
        store.state.occupied,
        store.state.paused,
        store.state.connected,
      ]);
      if (key === last) return;
      last = key;
      resume.hidden = !store.state.paused;
      read.disabled = !store.state.actual || !!store.state.occupied;
      sensor.hidden = !store.state.occupied;
      const available = !!(store.state.actual || store.state.occupied);
      compare.disabled = !guiding && !available;
      const changes = guiding && store.state.paused ? corrections(current, store.state) : [];
      draw(current, guiding ? null : click, changes, pick ? [pick] : []);
      guide.hidden = !guiding;
      if (guiding) {
        guide.replaceChildren(
          node(
            "p",
            !store.state.paused
              ? t("pause-to-set-up")
              : !available
                ? t("board-disconnected")
                : changes.length
                  ? correctionText(changes)
                  : t("board-matches"),
            changes.length ? "corrections" : "",
          ),
        );
      }
    };
    hooks.refreshGuide();
    const editor = wrap("details", "", node("summary", t("setup")));
    for (const group of ["KQRBNP", "kqrbnp"]) {
      const palette = node("div", "", "palette");
      for (const piece of group) {
        const choice = button(
          "",
          () => {
            if (fen.value !== current) return fail(t("import-fen-first"));
            brush = piece;
            pick = null;
            guiding = false;
            render(true);
          },
          piece === brush ? "" : "quiet",
        );
        choice.append(figure(piece));
        choice.setAttribute("aria-label", t(group[0] === "K" ? "white" : "black") + " " + piece);
        choice.setAttribute("aria-pressed", String(piece === brush));
        palette.append(choice);
      }
      editor.append(palette);
    }
    editor.append(
      row(
        button(
          "×",
          () => {
            brush = " ";
            pick = null;
            guiding = false;
            render(true);
          },
          brush === " " ? "" : "quiet",
        ),
        button(t("clear-board"), () => edit("8/8/8/8/8/8/8/8 w - - 0 1", "K")),
        button("↺", () => edit(new Chess().fen(), " ")),
        button(t("play"), () => checked((next) => explore(next)), ""),
      ),
    );
    const castling = row();
    const options = castlingOptions(parts[0]);
    const flags = [..."KQkq"].map((p) => {
      const checkbox = input(p);
      checkbox.type = "checkbox";
      checkbox.disabled = !options.includes(p);
      checkbox.checked = parts[2].includes(p);
      checkbox.onchange = () => {
        parts[2] = [..."KQkq"].filter((p, i) => flags[i].checked).join("") || "-";
        edit(parts.join(" "));
      };
      castling.append(wrap("label", "row", checkbox, p));
      return checkbox;
    });
    editor.append(
      choose(
        t("side"),
        [
          ["w", t("white")],
          ["b", t("black")],
        ],
        parts[1],
        (v) => {
          parts[1] = v;
          parts[3] = "-";
          edit(parts.join(" "));
        },
      ),
      node("small", t("castling")),
      castling,
      choose(
        t("en-passant"),
        ["-", ...enPassantOptions(parts[0], parts[1])].map((k) => [k, k]),
        parts[3],
        (v) => {
          parts[3] = v;
          if (v !== "-") parts[4] = "0";
          edit(parts.join(" "));
        },
      ),
    );
    editor.open = expanded;
    const flip = button(t("flip"), () => {
      store.reversed = !store.reversed;
      render(editor.open, fen.value);
    });
    const tools = row(
      button(t("import"), () => checked((next) => explore(next))),
      button(t("copy-fen"), async () => {
        fen.focus();
        fen.select();
        try {
          if (navigator.clipboard) await navigator.clipboard.writeText(fen.value);
          else if (!document.execCommand("copy")) throw Error("copy");
          notice(t("fen-copied"));
        } catch {
          notice(t("copy-fen-by-hand"));
        }
      }),
      button("PNG", () => checked((next, value) => diagram(value))),
      flip,
      button(t("take-back"), () => {
        if (history.length) draft = history.pop();
        else if (!draft && game.undo()) lastMove = game.history({ verbose: true }).at(-1);
        pick = null;
        guiding = false;
        render(editor.open);
      }),
    );
    const replace = (op) =>
      checked((next, value) => {
        if (value !== current) return fail(t("import-fen-first"));
        if (next.isGameOver()) return fail(t("game-over"));
        return sendPosition(value, op);
      });
    fen.readOnly = guiding;
    const controls = guiding
      ? [title(t("guide-placement")), guide, sensor, row(compare, flip, resume), fen, error]
      : [
          title(t("analyse")),
          node("p", draft ? "" : game.history().join(" ")),
          fen,
          error,
          tools,
          editor,
          row(read, compare, resume),
          sensor,
        ];
    panel.replaceChildren(
      ...controls,
      row(
        button(
          t("explore-variations"),
          () =>
            checked((_, value) =>
              value === current ? temporary(value) : fail(t("import-fen-first")),
            ),
          "",
        ),
        button(t("save-as-puzzle"), () => checked((_, value) => puzzleEditor({ fen: value }))),
        button(t("play-from-here"), () => replace("position")),
        button(t("analyse-on-device"), () => replace("analyse")),
      ),
      button(t("live"), () => navigate("Play")),
    );
  }
  render();
}
