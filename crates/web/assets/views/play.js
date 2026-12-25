import { act, api } from "../api.js";
import { correctionText, draw, moveList } from "../board.js";
import { Chess } from "../chess.js";
import { $, button, download, input, modal, node, panel, row, title } from "../dom.js";
import { t } from "../locale.js";
import { corrections } from "../position.js";
import { store } from "../store.js";
import { startReview } from "./replay.js";
import { setup } from "./setup.js";
import { temporary } from "./variations.js";

function clock() {
  if (!store.state || store.tab !== "Play" || !store.playedAt) return;
  for (let i = 0; i < 2; i++) {
    const el = $(i === Number(store.reversed) ? "bottomSide" : "topSide");
    const active = i === store.state.running;
    el.classList.toggle("running", active);
    const left = Math.max(
      0,
      Math.ceil((store.state.clock[i] - (active ? performance.now() - store.playedAt : 0)) / 1000),
    );
    el.lastChild.textContent = store.state.timed
      ? Math.floor(left / 60) + ":" + String(left % 60).padStart(2, "0")
      : "—";
    el.firstChild.textContent =
      t(i ? "black" : "white") +
      (i === store.state.human || store.state.online ? "" : " · " + store.state.opponent);
  }
}

setInterval(clock, 200);

function exitClock() {
  document.body.classList.remove("clock");
  if (document.fullscreenElement) document.exitFullscreen();
}

$("table").addEventListener("click", () => {
  if (document.body.classList.contains("clock")) exitClock();
});

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") exitClock();
});

const phases = {
  waiting: "phase-waiting",
  turn: "phase-turn",
  thinking: "phase-thinking",
  move: "phase-move",
};

let historyGame;

export async function live() {
  clock();
  const rev = JSON.stringify([
    store.state.id,
    store.state.fen,
    store.state.expected,
    store.state.actual,
    store.state.occupied,
    store.state.pending,
    store.state.phase,
    store.state.paused,
    store.state.connected,
    store.state.lines,
    store.state.opening,
    store.state.opponent,
    store.reversed,
  ]);
  if (store.revision === rev) return;
  store.revision = rev;
  const s = store.state;
  const changes = corrections(s.expected || s.fen, s);
  draw(s.expected || s.fen, null, changes, s.highlight || []);
  panel.replaceChildren(
    node("small", t("live-game")),
    title(s.paused ? t("pause") : s.phase === "end" ? s.result : t(phases[s.phase])),
    node("p", [s.last, s.opening].filter(Boolean).join(" · ")),
  );
  if (changes.length) panel.append(node("p", correctionText(changes), "corrections"));
  if (s.occupied) panel.append(node("p", t("occupancy-only"), "muted"));
  if (s.pending) panel.append(title(s.pending));
  if (s.connected === false) panel.append(node("p", t("board-disconnected")));
  const actions = row(
    button(t("flip"), () => {
      store.reversed = !store.reversed;
      return live();
    }),
    button(t("clock"), () => {
      document.body.classList.add("clock");
      document.documentElement.requestFullscreen?.().catch(() => {});
    }),
  );
  panel.append(actions);
  if (s.guest || s.online) return;
  const controls = row();
  const command = (id, op) => button(t(id), () => act(op));
  if (s.paused) controls.append(command("resume", "resume"));
  else {
    controls.append(
      button(t("new-game"), () => setup(), ""),
      ...(!s.connected || s.phase === "end" ? [] : [command("pause", "pause")]),
    );
    if (s.ply) controls.append(command("take-back", "undo"));
    if (s.moveNow) controls.append(command("move-now", "now"));
    if (s.switchSides) controls.append(command("switch-sides", "switch"));
  }
  controls.append(button(t("explore-variations"), () => temporary(s.fen)));
  panel.append(controls);
  for (const line of s.lines || []) panel.append(node("p", line));
  const pgn = await api("pgn");
  if (store.revision !== rev || store.tab !== "Play") return;
  historyGame = new Chess();
  historyGame.loadPgn(pgn);
  if (s.ply) {
    if (s.phase === "end") controls.append(button(t("replay"), () => startReview(pgn)));
    const list = moveList(historyGame, (i) => startReview(pgn, i), s.ply);
    panel.append(list);
    list.scrollTop = list.scrollHeight;
  }
  panel.append(
    row(
      button("PGN", () => download("FemtoChess.pgn", pgn)),
      button(t("spectator-link"), async () => {
        const link = input(
          t("spectator-link"),
          location.origin + "/#watch=" + (await api("guest")).token,
        );
        link.readOnly = true;
        modal(title(t("spectator-link")), link);
        link.select();
      }),
    ),
  );
}
