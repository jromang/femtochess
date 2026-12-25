import { act, api } from "../api.js";
import { correctionText, draw, moveList } from "../board.js";
import { Chess } from "../chess.js";
import { $, button, download, input, modal, node, panel, row, t, title } from "../dom.js";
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
      t(i ? "Black" : "White") +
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
    node("small", t("Live game")),
    title(s.paused ? "Pause" : s.phase === "end" ? s.result : s.phase),
    node("p", [s.last, s.opening].filter(Boolean).join(" · ")),
  );
  if (changes.length) panel.append(node("p", correctionText(changes), "corrections"));
  if (s.occupied)
    panel.append(node("p", t("Occupancy only. Check each piece and colour."), "muted"));
  if (s.pending) panel.append(title(s.pending));
  if (s.connected === false) panel.append(node("p", t("Board disconnected")));
  const actions = row(
    button("Flip", () => {
      store.reversed = !store.reversed;
      return live();
    }),
    button("Clock", () => {
      document.body.classList.add("clock");
      document.documentElement.requestFullscreen?.().catch(() => {});
    }),
  );
  panel.append(actions);
  if (s.guest || s.online) return;
  const controls = row();
  const command = (name, op) => button(name, () => act(op));
  if (s.paused) controls.append(command("Resume", "resume"));
  else {
    controls.append(
      button("New game", () => setup(), ""),
      ...(!s.connected || s.phase === "end" ? [] : [command("Pause", "pause")]),
    );
    if (s.ply) controls.append(command("Take back", "undo"));
    if (s.moveNow) controls.append(command("Move now", "now"));
    if (s.switchSides) controls.append(command("Switch sides", "switch"));
  }
  controls.append(button("Explore variations", () => temporary(s.fen)));
  panel.append(controls);
  for (const line of s.lines || []) panel.append(node("p", line));
  const pgn = await api("pgn");
  if (store.revision !== rev || store.tab !== "Play") return;
  historyGame = new Chess();
  historyGame.loadPgn(pgn);
  if (s.ply) {
    if (s.phase === "end") controls.append(button("Replay", () => startReview(pgn)));
    const list = moveList(historyGame, (i) => startReview(pgn, i), s.ply);
    panel.append(list);
    list.scrollTop = list.scrollHeight;
  }
  panel.append(
    row(
      button("PGN", () => download("FemtoChess.pgn", pgn)),
      button("Spectator link", async () => {
        const link = input(
          "Spectator link",
          location.origin + "/#watch=" + (await api("guest")).token,
        );
        link.readOnly = true;
        modal(title("Spectator link"), link);
        link.select();
      }),
    ),
  );
}
