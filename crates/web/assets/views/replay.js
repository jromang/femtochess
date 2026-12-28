import { command } from "../api.js";
import { diagram, draw, moveList, overlay, pieceLabel } from "../board.js";
import { Chess } from "../chess.js";
import {
  button,
  download,
  iconButton,
  input,
  joined,
  node,
  notice,
  panel,
  row,
  title,
} from "../dom.js";
import { t } from "../locale.js";
import { parserText } from "../pgn.js";
import { navigate, showBoard, underway, views } from "../router.js";
import { mainLine } from "../stats.js";
import { isOwner, store } from "../store.js";
import { DRAWN, MAX_ARROWS } from "../variations.js";
import { gameAnalysis } from "./analysis.js";
import { sendPosition } from "./setup.js";

/**
 * Replays a game, from one of its positions.
 * @param {string} pgn
 * @param {number} [start]
 */
export function startReview(pgn, start = 0) {
  const game = new Chess();
  game.loadPgn(parserText(pgn));
  const headers = game.getHeaders();
  const moves = game.history({ verbose: true });
  const initial = moves[0]?.before || game.fen();
  const notes = [...mainLine(pgn)];
  const intro = game.getComments().find((c) => c.fen === initial)?.comment;
  const finished = ["1-0", "0-1", "1/2-1/2"].includes(headers.Result) || game.isGameOver();
  const analysis = finished && moves.length ? gameAnalysis(moves, initial, go, headers) : null;
  store.tab = "Review";
  underway.refresh = null;
  showBoard();

  const players = `${headers.White} · ${headers.Black}`;
  const guess = exercise(moves, players, go);

  /** @param {number} ply */
  function steps(ply) {
    return row(
      iconButton("|◀", t("start"), () => go(0)),
      iconButton("◀", t("previous-move"), () => go(Math.max(0, ply - 1))),
      node("span", `${ply} / ${moves.length}`),
      iconButton("▶", t("next-move"), () => go(Math.min(moves.length, ply + 1))),
      iconButton("▶|", t("end"), () => go(moves.length)),
    );
  }

  /** @param {number} ply */
  function go(ply) {
    if (!isOwner()) return;
    const fen = ply ? moves[ply - 1].after : initial;
    const note = notes[ply - 1];
    const times = joined(
      note?.emt && `${t("move-time")} ${note.emt}`,
      note?.clk && `${t("clock")} ${note.clk}`,
    );
    const list = moveList(game, go, ply);
    draw(fen);
    analysis?.select(ply);
    panel.replaceChildren(
      node("small", t("replay")),
      title(players),
      steps(ply),
      ...(ply < moves.length ? [button(t("guess-move"), () => guess(ply))] : []),
      ...(analysis ? [analysis.block] : []),
      list,
      ...(times ? [node("small", times)] : []),
      node("p", ply ? note?.comment : intro),
      teachingDiagram(fen),
      row(
        button(t("analyse"), async () => {
          await underway.stopAnalysis?.();
          if (store.tab === "Review") views.Analyse(new Chess(fen));
        }),
        button(
          t("play-from-here"),
          () =>
            sendPosition(
              initial,
              "play",
              moves.slice(0, ply).map((m) => m.lan),
            ),
          "",
        ),
      ),
      row(
        button("PGN", () => download("game.pgn", pgn)),
        button(t("back"), () => navigate("Games")),
      ),
    );
    const active = list.querySelector(".active");
    if (active)
      list.scrollTop =
        active.getBoundingClientRect().top -
        list.getBoundingClientRect().top -
        list.clientHeight / 2;
  }
  go(start);
}

/**
 * @param {import("../chess.js").Move[]} moves
 * @param {string} players
 * @param {(ply: number) => void} go
 */
function exercise(moves, players, go) {
  /** @param {number} ply */
  async function guess(ply) {
    await underway.stopAnalysis?.();
    if (!isOwner() || store.tab !== "Review" || !moves[ply]) return;
    const move = moves[ply];
    draw(move.before);
    const answer = input(t("guess-notation"));
    answer.maxLength = 12;
    answer.autocomplete = "off";
    answer.autocapitalize = "none";
    answer.spellcheck = false;
    const feedback = node("p");
    feedback.setAttribute("role", "status");
    const piece = pieceLabel(move.color === "w" ? move.piece.toUpperCase() : move.piece);
    /** @param {string} result */
    function advance(result) {
      if (!isOwner()) return;
      notice(`${result} · ${move.san}`);
      if (ply + 1 === moves.length) return go(ply + 1);
      return guess(ply + 1);
    }
    const check = () => {
      if (!isOwner()) return;
      const notation = answer.value.trim();
      const legal = new Chess(move.before).moves({ verbose: true });
      const candidate = legal.find(
        (m) => m.lan === notation || m.san === notation || m.san.replace(/[+#]$/, "") === notation,
      );
      if (candidate?.lan === move.lan) return advance(t("correct"));
      feedback.textContent = candidate ? t("guess-other") : t("guess-illegal");
      answer.select();
    };
    answer.onkeydown = (event) => {
      if (event.key === "Enter" && !event.repeat && !event.isComposing) check();
    };
    panel.replaceChildren(
      node("small", t("guess-move")),
      title(players),
      node("p", t(move.color === "w" ? "white" : "black")),
      row(answer, button(t("check-move"), check, "")),
      feedback,
      row(
        button(t("guess-piece"), () => {
          feedback.textContent = piece;
        }),
        button(t("show-solution"), () => advance(t("played"))),
        button(t("back"), () => go(ply)),
      ),
      teachingDiagram(move.before),
    );
    answer.focus();
  }
  return guess;
}

/** @param {string[]} marks */
function annotations(marks) {
  const circles = marks.filter((mark) => mark.length === 2);
  /** @type {import("../variations.js").Arrow[]} */
  const arrows = marks.filter((mark) => mark.length === 4).map((mark) => [mark, DRAWN]);
  return { circles, arrows };
}

/** @param {string[]} marks */
export function showAnnotations(marks) {
  const { arrows, circles } = annotations(marks);
  overlay(arrows, circles);
}

export async function stopLesson() {
  await command("stopDiagram");
  notice(t("lesson-stopped"));
}

/** @param {string} fen */
function teachingDiagram(fen) {
  const section = node("details");
  const field = input(t("mark-example"));
  field.maxLength = 4;
  field.autocomplete = "off";
  field.autocapitalize = "none";
  const summary = node("summary", t("mark-diagram"));
  const list = node("p");
  list.setAttribute("aria-live", "polite");
  /** @type {Set<string>} */
  const marks = new Set();
  const stop = button(t("lesson-stop"), stopLesson);
  const share = button(t("lesson-share"), async () => {
    share.disabled = true;
    try {
      await command({ shareDiagram: { fen, marks: [...marks] } });
      stop.hidden = false;
      notice(t("lesson-shared"));
    } finally {
      share.disabled = false;
    }
  });
  const refresh = () => {
    stop.hidden = !store.state?.lesson;
  };
  underway.refresh = refresh;
  refresh();
  function paint() {
    showAnnotations([...marks]);
    list.textContent = [...marks].join(" · ");
    field.value = "";
    field.focus();
  }
  function toggle() {
    const key = field.value.trim().toLowerCase();
    if (!/^([a-h][1-8]){1,2}$/.test(key) || key.slice(0, 2) === key.slice(2))
      return notice(t("mark-example"));
    if (!marks.delete(key)) {
      if (marks.size >= MAX_ARROWS) return notice(t("clear-arrows"));
      marks.add(key);
    }
    paint();
  }
  field.onkeydown = (event) => {
    if (event.key === "Enter" && !event.repeat && !event.isComposing) toggle();
  };
  section.append(
    summary,
    row(field, button(t("mark-toggle"), toggle)),
    list,
    row(
      button(t("clear-arrows"), () => {
        marks.clear();
        paint();
      }),
      button("PNG", () => {
        const { arrows, circles } = annotations([...marks]);
        return diagram(fen, arrows, circles);
      }),
    ),
    node("p", t("lesson-audience"), "muted"),
    row(share, stop),
  );
  return section;
}
