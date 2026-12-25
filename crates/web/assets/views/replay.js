import { draw, moveList } from "../board.js";
import { Chess } from "../chess.js";
import { button, download, joined, node, panel, row, title } from "../dom.js";
import { t } from "../locale.js";
import { parserText } from "../pgn.js";
import { navigate, showBoard, underway, views } from "../router.js";
import { mainLine } from "../stats.js";
import { store } from "../store.js";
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

  /** @param {number} ply */
  function steps(ply) {
    const first = button("|◀", () => go(0)),
      last = button("▶|", () => go(moves.length));
    first.setAttribute("aria-label", t("start"));
    last.setAttribute("aria-label", t("end"));
    return row(
      first,
      button("◀", () => go(Math.max(0, ply - 1))),
      node("span", `${ply} / ${moves.length}`),
      button("▶", () => go(Math.min(moves.length, ply + 1))),
      last,
    );
  }

  /** @param {number} ply */
  function go(ply) {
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
      title(`${headers.White} · ${headers.Black}`),
      steps(ply),
      ...(analysis ? [analysis.block] : []),
      list,
      ...(times ? [node("small", times)] : []),
      node("p", ply ? note?.comment : intro),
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
              "position",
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
