import { act } from "../api.js";
import { correctionText, draw } from "../board.js";
import { Chess } from "../chess.js";
import { $, button, modal, node, notice, page, panel, row, title } from "../dom.js";
import { playerName, t } from "../locale.js";
import { corrections } from "../position.js";
import { attempt, currentPuzzle, goalTexts } from "../puzzles.js";
import { hooks, save, store } from "../store.js";
import { boardMoves, record } from "../training.js";
import { notation } from "../variations.js";

// A session repeats mistakes at the end of the queue. An exercise gets
// a single grade, even if the player tries several moves before solving it.
export function playExercises(session, player, history, back, checkpoint) {
  const { queue } = session;
  store.tab = "Practice";
  page.hidden = true;
  $("workspace").hidden = false;
  $("topSide").hidden = $("bottomSide").hidden = true;
  const displayName = playerName(player);
  let physical = false;
  function show() {
    const item = queue[0];
    let position = currentPuzzle(session),
      fen = position.fen();
    let pick,
      finished = false,
      armed = false,
      last;
    const message = node("p");
    message.setAttribute("role", "status");
    const sensor = node("p", "", "muted");
    const status = node("p", "", "muted");
    function submit(lan) {
      if (finished) return;
      pick = null;
      const { right, done, grade } = attempt(session, lan);
      if (grade !== undefined) history = record(history, item.key, grade);
      try {
        if (grade !== undefined) save("practice." + player, history);
        checkpoint?.(session);
      } catch (error) {
        console.warn(error);
        notice(t("could-not-save-progress"));
      }
      if (!done) {
        if (right) {
          position = currentPuzzle(session);
          fen = position.fen();
          message.textContent = t("reply") + " · " + item.notation[session.ply - 1];
        } else message.textContent = t("try-again");
        draw(fen, click);
        armed = false;
        last = null;
        refresh();
        return;
      }
      finished = true;
      const final = new Chess(item.fen);
      let move;
      for (const token of item.line) move = final.move(token);
      draw(final.fen(), null, null, [move.from, move.to]);
      message.textContent =
        (right ? t("correct") : t("show-solution")) + " · " + item.notation.join(" ");
      const score = history[item.key];
      status.textContent =
        displayName +
        (score
          ? " · " +
            score.correct +
            " / " +
            score.tries +
            (score.missed ? " · " + t("to-review") : "")
          : "");
      buttons.replaceChildren(
        ...(queue.length ? [button(t("next"), show, "")] : []),
        button(t("back"), back),
      );
      sensor.textContent = physical ? t("restore-board") : "";
    }
    function click(sq) {
      if (finished || physical) return;
      if (!pick) {
        pick = sq;
        draw(fen, click, null, [sq]);
        return;
      }
      const from = pick;
      pick = null;
      const choices = position.moves({ square: from, verbose: true }).filter((m) => m.to === sq);
      const promotion = choices.length > 1 ? prompt("Q R B N", "Q")?.toLowerCase() : undefined;
      const selected = choices.find((m) => m.promotion === promotion);
      if (selected) submit(selected.lan);
      else {
        draw(fen, click);
        if (from !== sq) message.textContent = t("try-again");
      }
    }
    const connect = button(t("physical-board"), async () => {
      if (!store.state.paused && !confirm(t("pause-to-set-up"))) return;
      connect.disabled = true;
      try {
        await act("practice", undefined, {
          paused: store.state.paused,
          confirmed: true,
        });
        if (!connect.isConnected) return;
        physical = true;
        last = null;
        refresh();
      } finally {
        connect.disabled = false;
      }
    });
    const check = button(t("check-move"), () => {
      if (
        !physical ||
        !armed ||
        !store.state.paused ||
        !store.state.connected ||
        !store.state.practiceReady
      )
        return;
      const moves = boardMoves(fen, store.state);
      if (moves.length === 1) return submit(moves[0]);
      if (moves.length > 1) {
        // An occupancy sensor cannot identify the promotion piece or always
        // distinguish captures. Offer exactly the moves matching the sensors.
        const snapshot = JSON.stringify(moves);
        modal(
          title(t("check-move")),
          row(
            ...moves.map((uci) =>
              button(notation(fen, [uci]), () => {
                $("modal").close();
                if (
                  !check.isConnected ||
                  check.disabled ||
                  !armed ||
                  !store.state.practiceReady ||
                  !store.state.paused ||
                  !store.state.connected ||
                  JSON.stringify(boardMoves(fen, store.state)) !== snapshot
                )
                  return notice(t("try-again"));
                submit(uci);
              }),
            ),
          ),
        );
      } else message.textContent = t("try-again");
    });
    const onScreen = button(t("on-screen"), () => {
      physical = false;
      armed = false;
      last = null;
      sensor.textContent = "";
      draw(fen, click);
      refresh();
    });
    const buttons = row(
      button(t("show-solution"), () => submit(null)),
      onScreen,
      connect,
      check,
      button(t("back"), back),
    );
    function refresh() {
      if (finished) return;
      const snapshot = JSON.stringify([
        store.state.actual,
        store.state.occupied,
        store.state.paused,
        store.state.connected,
        store.state.practiceReady,
        physical,
      ]);
      if (last === snapshot) return;
      last = snapshot;
      const available = store.state.connected && (store.state.actual || store.state.occupied);
      if (physical && (!available || !store.state.practiceReady || !store.state.paused))
        armed = false;
      onScreen.hidden = !physical;
      connect.hidden = !!physical || !available || !store.state.practiceReady;
      check.hidden = !physical;
      check.disabled = true;
      if (!physical) return;
      if (!store.state.paused || !available || !store.state.practiceReady) {
        sensor.textContent = t(!available ? "board-disconnected" : "board-busy");
        return;
      }
      const changes = corrections(fen, store.state);
      if (!changes.length) armed = true;
      check.disabled = !armed || !changes.length;
      sensor.textContent =
        (store.state.occupied ? t("occupancy-only") + " " : "") +
        (armed ? t("play-then-check") : correctionText(changes));
      if (!pick) draw(fen, click, armed ? null : changes);
    }
    hooks.refreshGuide = refresh;
    panel.replaceChildren(
      node(
        "small",
        [
          displayName,
          t("train"),
          item.goal && t(goalTexts[item.goal]),
          session.total && session.total - queue.length + 1 + " / " + session.total,
        ]
          .filter(Boolean)
          .join(" · "),
      ),
      title(position.turn() === "w" ? t("white") : t("black")),
      message,
      status,
      sensor,
      buttons,
    );
    if (session.ply) message.textContent = t("reply") + " · " + item.notation[session.ply - 1];
    draw(fen, click);
    refresh();
  }
  show();
}
