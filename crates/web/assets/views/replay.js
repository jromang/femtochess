import { draw, moveList } from "../board.js";
import { Chess } from "../chess.js";
import { $, button, download, node, page, panel, row, title } from "../dom.js";
import { t } from "../locale.js";
import { parserText } from "../pgn.js";
import { navigate, views } from "../router.js";
import { mainLine } from "../stats.js";
import { hooks, store } from "../store.js";
import { reviewAnalysis } from "./analysis.js";
import { sendPosition } from "./setup.js";

export function startReview(pgn, ply = 0) {
  const game = new Chess();
  game.loadPgn(parserText(pgn));
  const moves = game.history({ verbose: true });
  const initial = moves[0]?.before || game.fen();
  const notes = [...mainLine(pgn)];
  const intro = game.getComments().find((c) => c.fen === initial)?.comment;
  const finished =
    ["1-0", "0-1", "1/2-1/2"].includes(game.getHeaders().Result) || game.isGameOver();
  const analysis =
    finished && moves.length ? reviewAnalysis(moves, initial, go, game.getHeaders()) : null;
  store.tab = "Review";
  store.revision = null;
  page.hidden = true;
  $("workspace").hidden = false;
  $("topSide").hidden = $("bottomSide").hidden = true;
  function go(i) {
    const fen = i ? moves[i - 1].after : initial;
    const note = notes[i - 1];
    const list = moveList(game, go, i);
    draw(fen);
    const headers = game.getHeaders();
    const first = button("|◀", () => go(0)),
      last = button("▶|", () => go(moves.length));
    first.setAttribute("aria-label", t("start"));
    last.setAttribute("aria-label", t("end"));
    analysis?.select(i);
    panel.replaceChildren(
      node("small", t("replay")),
      title([headers.White, headers.Black].join(" · ")),
      row(
        first,
        button("◀", () => go(Math.max(0, i - 1))),
        node("span", i + " / " + moves.length),
        button("▶", () => go(Math.min(moves.length, i + 1))),
        last,
      ),
      ...(analysis ? [analysis.block] : []),
      list,
      ...(note?.emt || note?.clk
        ? [
            node(
              "small",
              [note.emt && t("move-time") + " " + note.emt, note.clk && t("clock") + " " + note.clk]
                .filter(Boolean)
                .join(" · "),
            ),
          ]
        : []),
      node("p", i ? note?.comment || "" : intro || ""),
      row(
        button(t("analyse"), async () => {
          await hooks.exitReview?.();
          if (store.tab === "Review") views.Analyse(new Chess(fen));
        }),
        button(
          t("play-from-here"),
          () =>
            sendPosition(
              initial,
              "position",
              moves
                .slice(0, i)
                .map((m) => m.lan)
                .join(" "),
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
  go(ply);
}
