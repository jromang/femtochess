import {
  ask,
  command,
  invitation,
  invite,
  pgn as readPgn,
  seen,
  spectatorQr,
  spectatorToken,
} from "../api.js";
import { clockText, correctionText, draw, moveList } from "../board.js";
import { Chess } from "../chess.js";
import { submitInvited, visiting } from "../connection.js";
import {
  $,
  button,
  download,
  input,
  joined,
  modal,
  node,
  onceClosed,
  panel,
  row,
  run,
  title,
  wrap,
} from "../dom.js";
import { t } from "../locale.js";
import { corrections, moveNumber } from "../position.js";
import { underway } from "../router.js";
import { game, save, store, stored } from "../store.js";
import { showAnnotations, startReview, stopLesson } from "./replay.js";
import { setup } from "./setup.js";
import { exploreVariations } from "./variations.js";

/** @import { State, PanelInput, PanelDisplay, PanelState } from "../api-types.d.ts" */
/** @import { MessageId } from "../locale.js" */

/** @type {Record<Exclude<State["phase"], "end">, MessageId>} */
const phases = {
  waiting: "phase-waiting",
  turn: "phase-turn",
  thinking: "phase-thinking",
  move: "phase-move",
};

/** The last drawing of the live game, so that nothing moves while nothing changes. */
let drawn = { key: "" };
let lessonOpen = false;
let preferSheet = false;
const sheet = $("scoresheet");

/** The live game, which follows the board. */
export function play() {
  lessonOpen = false;
  preferSheet = canReadMoves(game()) && stored("playView") === "scoresheet";
  drawn = { key: "" };
  underway.refresh = live;
  return live();
}

/** The clocks run on between two messages of the board. */
function clock() {
  const { state, receivedAt } = store;
  if (!state || store.tab !== "Play" || receivedAt === null) return;
  for (const [i, left] of state.clock.entries()) {
    const el = $(i === Number(store.reversed) ? "bottomSide" : "topSide");
    const [name, time] = /** @type {Iterable<HTMLElement>} */ (el.children);
    const running = i === state.running;
    const elapsed = running ? performance.now() - receivedAt : 0;
    const seconds = Math.max(0, Math.ceil((left - elapsed) / 1000));
    el.classList.toggle("running", running);
    el.classList.toggle("white", i === 0);
    el.classList.toggle("urgent", state.timed && running && seconds <= 10);
    time.textContent = state.timed ? clockText(seconds) : "—";
    name.textContent = joined(
      t(i ? "black" : "white"),
      i !== state.human && !state.online && state.opponent,
    );
  }
}
setInterval(clock, 200);

/** Leaves the clocks' full screen. */
function exitClock() {
  if (!document.body.classList.contains("clock")) return;
  document.body.classList.remove("clock");
  const list = sheet.querySelector(".moves");
  if (list) list.scrollTop = list.scrollHeight;
  if (document.fullscreenElement) document.exitFullscreen();
}
$("table").addEventListener("click", () => {
  if (document.body.classList.contains("clock")) exitClock();
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") exitClock();
});

function clockButton() {
  return button(t("clock"), () => {
    document.body.classList.add("clock");
    // Without full screen, which a browser may refuse, the clocks still fill the page.
    document.documentElement.requestFullscreen?.().catch(() => {});
  });
}

/** @param {boolean} show */
function chooseView(show) {
  preferSheet = show;
  save("playView", show ? "scoresheet" : "chessboard");
  const updating = live();
  if (window.scrollY > 0) $("workspace").scrollIntoView();
  return updating;
}

/** @param {State} s @param {string} heading */
function scoresheet(s, heading) {
  const selected = node("span", t("scoresheet"));
  selected.setAttribute("aria-current", "true");
  const back = button(t("chessboard"), () => chooseView(false));
  const latest = node("div", "", "latest");
  latest.setAttribute("role", "status");
  // The engine's reply only joins the PGN when the player copies it to the board.
  const san = s.pending || s.last;
  if (san) latest.append(node("small", moveNumber(s.fen, !s.pending)), node("strong", san));
  latest.append(node("div", heading));
  const history = wrap(
    "div",
    "score-history",
    wrap("div", "score-head", node("span"), node("span", t("white")), node("span", t("black"))),
  );
  if (!s.ply) history.append(node("p", t("no-moves"), "muted"));
  sheet.replaceChildren(wrap("div", "score-views", back, selected, clockButton()), latest, history);
  return history;
}

/** @param {State} s @param {boolean} showSheet */
function position(s, showSheet) {
  sheet.hidden = !showSheet;
  if (!showSheet) sheet.replaceChildren();
  const shared = s.guest && !s.online && s.lesson;
  if (!shared) lessonOpen = false;
  $("topSide").hidden = $("bottomSide").hidden = lessonOpen;
  if (shared && lessonOpen) {
    draw(shared.fen);
    showAnnotations(shared.marks);
    panel.replaceChildren(
      title(t("lesson-title")),
      node("p", joined(...shared.marks)),
      row(button(t("live-game"), toggleLesson), button(t("flip"), flip)),
    );
    return;
  }
  const placement = s.expected || s.fen;
  const changes = corrections(placement, s);
  const heading = s.paused
    ? t("pause")
    : s.phase === "end"
      ? s.result
      : visiting
        ? s.invited
          ? t("phase-turn")
          : t("invite-wait")
        : t(phases[s.phase]);
  panel.replaceChildren();
  if (!showSheet) {
    draw(placement, null, { changes, marked: s.highlight });
    panel.append(
      node("small", t("live-game")),
      title(heading),
      node("p", joined(s.last, s.opening)),
    );
  }
  if (changes.length) panel.append(node("p", correctionText(changes), "corrections"));
  if (s.occupied) panel.append(node("p", t("occupancy-only"), "muted"));
  if (s.pending && !showSheet) panel.append(title(s.pending));
  if (s.connected === false) panel.append(node("p", t("board-disconnected")));
  if (showSheet) return scoresheet(s, heading);
  const views = row(button(t("flip"), flip), clockButton());
  if (canReadMoves(s)) views.append(button(t("scoresheet"), () => chooseView(true)));
  panel.append(views);
}

/** Only local play has access to the game's PGN. @param {State} s */
function canReadMoves(s) {
  return !visiting && !s.guest && !s.online && s.invited === undefined;
}

function flip() {
  store.reversed = !store.reversed;
  return live();
}

function toggleLesson() {
  lessonOpen = !lessonOpen;
  return live();
}

/** @param {State} s */
function moveSource(s) {
  if ((!visiting && s.keyboard === undefined) || s.paused) return;
  const anchor = { id: s.id, ply: s.ply, fen: s.fen };
  if (!visiting && !s.keyboard) {
    if (s.ply === 0 && s.connected && s.phase === "turn") {
      panel.append(
        button(t("invite-player"), () => {
          const side = (/** @type {boolean} */ white) =>
            button(t(white ? "white" : "black"), async () => {
              const { token } = await invite(white, anchor);
              $("modal").close();
              shareInvitation(token);
            });
          modal(
            title(t("invite-colour")),
            node("p", t("invite-scope")),
            row(side(true), side(false)),
          );
        }),
      );
    }
    panel.append(
      button(t("keyboard-use"), () => {
        if (confirm(t("keyboard-confirm"))) return command("useKeyboard", anchor);
      }),
    );
    return;
  }
  panel.append(node("strong", visiting ? t(s.human ? "white" : "black") : t("keyboard-active")));
  if (visiting ? s.invited : s.phase === "turn") {
    const field = input(t("keyboard-notation"));
    field.maxLength = 12;
    field.spellcheck = false;
    field.autocomplete = "off";
    field.autocapitalize = "none";
    const send = button(
      t("keyboard-play"),
      async () => {
        if (send.disabled || !field.value.trim()) return;
        send.disabled = true;
        try {
          const notation = field.value.trim();
          if (visiting) await submitInvited(anchor, notation);
          else await command({ enterMove: { notation } }, anchor);
          field.value = "";
        } finally {
          send.disabled = false;
        }
      },
      "",
    );
    field.onkeydown = (event) => {
      if (event.key === "Enter" && !event.repeat && !event.isComposing) send.click();
    };
    panel.append(row(field, send));
  }
  if (!visiting)
    panel.append(
      button(t("keyboard-return"), () => {
        if (confirm(t("keyboard-handover"))) return command("useBoard", anchor);
      }),
    );
}

/** @param {string} token */
function shareInvitation(token) {
  const link = input(t("invite-link"), `${location.origin}/#opponent=${token}`);
  link.readOnly = true;
  modal(title(t("invite-link")), node("p", t("invite-scope")), link);
  link.select();
}

/** What the player may ask of the game. @param {State} s */
function commands(s) {
  const controls = row();
  if (s.panel) {
    controls.append(button(t("panel-open"), machinePanel));
    if (s.paused) return controls;
  }
  /** @type {(id: MessageId, op: "resume" | "pause" | "undo" | "moveNow" | "switchSides") => HTMLButtonElement} */
  const control = (id, op) => button(t(id), () => command(op));
  if (s.paused) controls.append(control("resume", "resume"));
  else {
    controls.append(button(t("new-game"), () => setup(), ""));
    if (s.connected && s.phase !== "end") controls.append(control("pause", "pause"));
    if (s.ply) controls.append(control("take-back", "undo"));
    if (s.moveNow) controls.append(control("move-now", "moveNow"));
    if (s.switchSides) controls.append(control("switch-sides", "switchSides"));
  }
  controls.append(button(t("explore-variations"), () => exploreVariations(s.fen)));
  return controls;
}

/** @param {PanelDisplay} display */
function machineDisplay(display) {
  if (display === "starting") return node("p", t("panel-starting"));
  if (display === "failed") return node("p", t("panel-failed"));
  if ("lines" in display) return node("pre", display.lines.join("\n"), "machine-lcd");
  const digits = node("div", "", "machine-digits");
  for (const mask of display.digits) {
    const digit = node("span");
    for (let i = 0; i < 7; i++) digit.append(node("i", "", mask & (1 << i) ? "lit" : ""));
    digits.append(digit);
  }
  return digits;
}

/** Capture one pointer until its release, including a release outside the key. A keyboard
 * activation sends the same two edges. The release always follows the acknowledged press.
 * @param {string} label @param {number} index
 * @param {(input:PanelInput)=>Promise<unknown>} send */
function machineKey(label, index, send) {
  const key = node("button", label, "quiet");
  key.type = "button";
  /** @type {number|undefined} */
  let pointer;
  /** @type {Promise<unknown>|undefined} */
  let pressed;
  key.onpointerdown = (event) => {
    if (pointer !== undefined || event.button !== 0) return;
    key.setPointerCapture(event.pointerId);
    pointer = event.pointerId;
    pressed = send({ down: index });
    const pending = pressed;
    run(() => pending);
  };
  key.onlostpointercapture = (event) => {
    if (pointer !== event.pointerId || !pressed) return;
    pointer = undefined;
    const pending = pressed;
    pressed = undefined;
    run(async () => {
      await pending;
      await send("up");
    });
  };
  key.onclick = (event) => {
    if (event.detail === 0 && pointer === undefined)
      run(async () => {
        await send({ down: index });
        await send("up");
      });
  };
  return key;
}

async function machinePanel() {
  const anchor = seen();
  let state = await ask("panel");
  if (!state) {
    await command("openPanel", anchor);
    state = await ask("panel");
  }
  if (!state) return;
  const lcd = node("div"),
    status = node("small"),
    keys = node("div", "", "machine-keys");
  const stop = new AbortController();
  let drawnKeys = "";
  /** @param {number} ticket @param {PanelInput} input */
  async function press(ticket, input) {
    const updated = await command({ panel: { ticket, input } }, anchor);
    if (stop.signal.aborted || state?.ticket !== ticket) return;
    state = updated;
    if (state) drawPanel(state);
  }
  /** @param {PanelState} current */
  function drawPanel(current) {
    const { ticket, display, levels, held } = current;
    const keypad = JSON.stringify([ticket, levels, current.keys]);
    lcd.replaceChildren(machineDisplay(display));
    status.textContent = current.speed;
    reset.disabled = held !== null || typeof display === "string";
    if (drawnKeys !== keypad) {
      drawnKeys = keypad;
      /** @param {PanelInput} input */
      const send = (input) => press(ticket, input);
      keys.replaceChildren(
        ...(levels === null
          ? current.keys.map((label, i) => machineKey(label, i, send))
          : Array.from({ length: levels }, (_, i) =>
              button(String(i + 1), () => send({ level: i + 1 })),
            )),
      );
    }
    for (const [i, key] of Array.from(keys.children).entries())
      key.classList.toggle("held", held === i);
  }
  const reset = button(t("panel-reset"), async () => {
    if (state && confirm(t("panel-confirm"))) await press(state.ticket, "reset");
  });
  const close = button(
    t("panel-guided"),
    async () => {
      if (state) await command({ panel: { ticket: state.ticket, input: "close" } }, anchor);
      $("modal").close();
    },
    "",
  );
  modal(title(t("panel-open")), status, lcd, keys, row(reset, close));
  onceClosed(() => stop.abort());
  while (!stop.signal.aborted) {
    if (!state) {
      $("modal").close();
      return;
    }
    drawPanel(state);
    await new Promise((resolve) => setTimeout(resolve, 300));
    if (!stop.signal.aborted) {
      /** @type {PanelState|null} */
      const last = state;
      const fresh = await ask("panel");
      if (last === state) state = fresh;
    }
  }
}

/** @param {State} state */
function broadcast(state) {
  const status = state.broadcast;
  if (!status) return;
  const anchor = { id: state.id, ply: state.ply, fen: state.fen };
  if (status === "available") {
    panel.append(
      button(t("broadcast-live"), () => {
        const event = input(t("event"));
        const round = input(t("round"));
        const delay = input(t("broadcast-delay"), 0);
        delay.type = "number";
        delay.min = "0";
        delay.max = "3600";
        const start = button(
          t("broadcast-request"),
          async () => {
            await command(
              {
                prepareBroadcast: {
                  title: event.value.trim(),
                  round: round.value.trim(),
                  delaySeconds: delay.valueAsNumber,
                },
              },
              anchor,
            );
            $("modal").close();
          },
          "",
        );
        const validate = () => {
          start.disabled =
            ![event, round].every((field) => {
              const length = Array.from(field.value.trim()).length;
              return length >= 3 && length <= 80;
            }) ||
            !delay.value ||
            !delay.validity.valid;
        };
        for (const field of [event, round, delay]) field.oninput = validate;
        validate();
        modal(
          title(t("broadcast-live")),
          node("p", t("broadcast-warning")),
          row(
            button(t("broadcast-scope"), async () => {
              await command("authoriseBroadcast", anchor);
              $("modal").close();
            }),
          ),
          row(event, round),
          row(t("broadcast-delay"), delay),
          row(start),
        );
      }),
    );
    return;
  }
  if (typeof status === "object") {
    const link = node("a", t("broadcast-live"));
    link.href = status.live;
    link.target = "_blank";
    link.rel = "noopener noreferrer";
    panel.append(row(link));
  } else {
    const message =
      status === "failed"
        ? "broadcast-failed"
        : status === "starting"
          ? "broadcast-starting"
          : "confirm-on-device";
    panel.append(node("strong", t(message)));
  }
  panel.append(
    button(t(status === "failed" ? "close" : "broadcast-stop"), () =>
      command("stopBroadcast", anchor),
    ),
  );
}

async function showSpectatorLink() {
  const key = await spectatorToken();
  const link = input(t("spectator-link"), `${location.origin}/#watch=${key}`);
  link.readOnly = true;
  const club = node("a", t("club"));
  club.href = `/club.html#watch=${key}`;
  club.target = "_blank";
  club.rel = "noopener noreferrer";
  const canvas = node("canvas");
  canvas.setAttribute("aria-label", t("spectator-link"));
  canvas.hidden = true;
  modal(title(t("spectator-link")), link, row(club), row(canvas));
  link.select();
  const matrix = await spectatorQr();
  const scale = 5;
  canvas.width = canvas.height = (matrix.length + 8) * scale;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.fillStyle = "#fff";
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.fillStyle = "#000";
  for (const [y, line] of matrix.entries()) {
    for (const [x, dark] of line.entries()) {
      if (dark) ctx.fillRect((x + 4) * scale, (y + 4) * scale, scale, scale);
    }
  }
  canvas.hidden = false;
}

async function live() {
  clock();
  const s = game();
  const showSheet = preferSheet && canReadMoves(s);
  const key = JSON.stringify([
    showSheet,
    s.id,
    s.ply,
    s.last,
    s.keyboard,
    s.invited,
    s.broadcast,
    s.panel,
    s.lesson,
    lessonOpen,
    s.fen,
    s.expected,
    s.actual,
    s.occupied,
    s.pending,
    s.phase,
    s.paused,
    s.connected,
    s.lines,
    s.opening,
    s.opponent,
    store.reversed,
  ]);
  if (drawn.key === key) return;
  const drawing = { key };
  drawn = drawing;
  const history = position(s, showSheet);
  if (s.lesson && !s.online && !visiting && !lessonOpen) {
    panel.append(
      s.guest ? button(t("lesson-title"), toggleLesson) : button(t("lesson-stop"), stopLesson),
    );
  }
  if (visiting) return moveSource(s);
  if (s.guest || s.online) return;
  if (s.invited !== undefined) {
    const anchor = { id: s.id, ply: s.ply, fen: s.fen };
    panel.append(
      row(
        button(t("invite-link"), async () => shareInvitation((await invitation()).token)),
        button(t("invite-stop"), () => {
          if (confirm(t("invite-confirm"))) return command("endInvitation", anchor);
        }),
      ),
    );
    return;
  }
  moveSource(s);
  const controls = commands(s);
  panel.append(controls);
  broadcast(s);
  for (const line of s.lines || []) panel.append(node("p", line));
  const pgn = await readPgn();
  if (drawn !== drawing || store.tab !== "Play") return;
  if (s.ply) {
    const played = new Chess();
    played.loadPgn(pgn);
    if (s.phase === "end") controls.append(button(t("replay"), () => startReview(pgn)));
    const list = moveList(played, (i) => startReview(pgn, i), s.ply);
    (history ?? panel).append(list);
    list.scrollTop = list.scrollHeight;
  }
  panel.append(
    row(
      button("PGN", () => download("FemtoChess.pgn", pgn)),
      button(t("spectator-link"), showSpectatorLink),
    ),
  );
}
