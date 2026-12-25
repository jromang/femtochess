import { mainLine, addRecord, totals, scorecard, summarize } from "./stats.js";
import {
  noteId,
  romName,
  tags,
  createBackup,
  previewBackup,
  mergedData,
  collections,
  maxFile,
  hex,
} from "./backup.js";
import {
  squares,
  corrections,
  fullFen,
  castlingOptions,
  enPassantOptions,
  paint,
} from "./position.js";
import {
  root,
  branch,
  notation,
  drawArrows,
  comparisonRows,
} from "./variations.js";
import { analyseGame, maxPlies, plot, plyAt, turningPoints } from "./review.js";
import {
  exercise,
  tutorExercises,
  reviewExercises,
  mergeReviews,
  practiceOrder,
  record,
  boardMoves,
} from "./training.js";
import { Chess } from "./chess.js";
import { parserText, lichessSource, fetchLichess } from "./pgn.js";
import {
  puzzle,
  goals,
  maxPuzzles,
  endgames,
  newSession,
  restoreSession,
  currentPuzzle,
  attempt,
} from "./puzzles.js";
import {
  savedGame,
  atPosition,
  repertoireReplies,
  firstDeparture,
} from "./personal.js";
import {
  chapter,
  readStudy,
  writeStudy,
  coverage,
  addMove,
} from "./repertoire.js";
import { languages, translate } from "./locale.js";
const $ = (id) => document.getElementById(id);
const locale = languages.includes(navigator.language.slice(0, 2))
  ? navigator.language.slice(0, 2)
  : "en";
const t = (key) => translate(locale, key);
document.documentElement.lang = locale;
const node = (tag, text = "", cls = "") => {
  const el = document.createElement(tag);
  el.className = cls;
  el.textContent = String(text ?? "");
  return el;
};
const wrap = (kind, cls, ...kids) => {
  const el = node(kind, "", cls);
  el.append(...kids);
  return el;
};
const row = (...kids) => wrap("div", "row", ...kids);
const panel = $("panel"),
  page = $("page"),
  sheet = $("sheet"),
  board = $("board");
function button(text, action, cls = "quiet") {
  const el = node("button", t(text), cls);
  el.type = "button";
  el.onclick = () => run(action);
  return el;
}
const title = (text) => node("h2", t(text));
const input = (placeholder = "", value = "") => {
  const el = node("input");
  el.placeholder = t(placeholder);
  el.value = value;
  el.setAttribute("aria-label", el.placeholder);
  return el;
};
function choose(label, entries, value, change) {
  const select = node("select");
  for (const [id, name] of entries)
    select.add(new Option(t(name), id, false, String(value) === String(id)));
  if (change) select.onchange = () => run(() => change(select.value));
  return wrap("label", "", t(label), select);
}
const indexed = (list) => list.map((name, i) => [i, name]);
let timer;
function notice(msg) {
  clearTimeout(timer);
  $("notice").hidden = false;
  $("notice").textContent = t(msg);
  timer = setTimeout(() => ($("notice").hidden = true), 3800);
}
async function run(action) {
  try {
    await action();
  } catch (error) {
    console.warn(error);
    $("modal").close();
    notice("Invalid file or request");
  }
}
function modal(...kids) {
  sheet.replaceChildren(...kids);
  $("modal").showModal();
}
function download(name, data, type = "application/x-chess-pgn") {
  const link = node("a");
  link.download = name;
  link.href = URL.createObjectURL(new Blob([data], { type }));
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}
let state,
  token = sessionStorage.getItem("access"),
  socket,
  retry = 0,
  tab = "Play",
  reversed = false,
  revision,
  historyGame,
  playedAt = 0,
  selected,
  collection;
const hash = new URLSearchParams(location.hash.slice(1));
history.replaceState(null, "", location.pathname);
async function request(path, body, extra = {}, signal) {
  const response = await fetch("/api/v1/" + path, {
    method: body === undefined ? "GET" : "POST",
    headers: { Authorization: "Bearer " + token, ...extra },
    signal,
    body,
  });
  if (!response.ok) throw Error(response.status);
  return response;
}
async function api(path, body, extra) {
  const response = await request(path, body, extra);
  return path === "file" ? response.text() : response.json();
}
const act = (op, value, more = {}) =>
  api(
    "action",
    JSON.stringify({
      op,
      value,
      id: state.id,
      ply: state.ply,
      position: state.fen,
      ...more,
    }),
  );
$("connect").textContent = t("Connect");
$("close").textContent = t("Close");
$("instructions").textContent = t(
  "Enter the PIN shown in Settings › FemtoChess Web.",
);
$("pair").onsubmit = (e) => {
  e.preventDefault();
  run(() => pair($("code").value));
};
function login() {
  sessionStorage.removeItem("access");
  token = null;
  $("pair").hidden = false;
  for (const id of ["workspace", "page", "nav"]) $(id).hidden = true;
  $("modal").close();
  document.body.classList.remove("clock");
}
async function pair(pin) {
  login();
  const result = await api("pair", pin.toLowerCase(), { "X-Femto": "pair" });
  $("code").value = "";
  connect(result.token);
}
function connect(key) {
  if (!/^[a-f0-9]{32}$/.test(key)) return login();
  sessionStorage.setItem("access", key);
  token = key;
  const stream = new WebSocket("ws://" + location.host + "/api/v1/live", token);
  socket = stream;
  stream.onmessage = (event) =>
    run(async () => {
      if (stream !== socket) return;
      const initial = !state || retry > 0;
      retry = 0;
      $("pair").hidden = true;
      $("status").className = "live";
      $("status").textContent = t("Connected");
      const prev = state;
      state = JSON.parse(event.data);
      playedAt = performance.now();
      if (
        initial ||
        state.online !== prev.online ||
        state.guest !== prev.guest
      ) {
        revision = null;
        $("nav").hidden = false;
        $("nav").replaceChildren(
          ...(state.guest || state.online
            ? ["Play"]
            : ["Play", "Games", "Analyse", "Train", "Vintage", "Settings"]
          ).map((name) => button(name, () => navigate(name), "nav")),
        );
        $("modal").close();
        await navigate("Play");
      }
      if (tab === "Play") await live();
      else if (tab === "Analyse" || tab === "Practice") refreshGuide?.();
    });
  stream.onclose = () => {
    if (stream !== socket) return;
    if (tab === "Practice") {
      refreshGuide = null;
      $("workspace").hidden = true;
    }
    exitReview?.();
    exitTrial?.(false);
    $("status").textContent = t("Offline");
    $("status").className = "";
    if (++retry <= 4) setTimeout(() => connect(key), 1500);
    else {
      state = null;
      retry = 0;
      login();
    }
  };
}
const pieces = "KQRBNPkqrbnp";
let refreshGuide;
// Cburnett figures, in two rows of six. Share the tile coordinates
// between live positions, thumbnails, the setup palette and PNG exports.
function tile(piece) {
  const i = pieces.indexOf(piece);
  return [i % 6, Math.floor(i / 6)];
}
function figure(piece) {
  const [col, row] = tile(piece);
  const el = node("span", "", "piece");
  el.style.backgroundPosition = `${col * 20}% ${row * 100}%`;
  return el;
}
function draw(fen, click, changes, highlight = [], target = board) {
  const pos = squares(fen);
  target.replaceChildren();
  for (let i = 0; i < 64; i++) {
    const j = reversed ? 63 - i : i,
      x = j % 8,
      y = Math.floor(j / 8),
      sq = "abcdefgh"[x] + (8 - y),
      p = pos[j];
    const el = node(click ? "button" : "div", "", "square");
    if (p !== " ") el.append(figure(p));
    el.classList.toggle("dark", Boolean((x + y) % 2));
    el.classList.toggle("changed", !!changes?.some((c) => c.square === sq));
    el.classList.toggle("selected", highlight.includes(sq));
    el.setAttribute("aria-label", sq + " " + p);
    if (click) el.onclick = () => run(() => click(sq));
    if (i % 8 === 0) el.append(node("small", sq[1]));
    if (i > 55) el.append(node("small", sq[0], "file"));
    target.append(el);
  }
}
function clock() {
  if (!state || tab !== "Play" || !playedAt) return;
  for (let i = 0; i < 2; i++) {
    const el = $(i === Number(reversed) ? "bottomSide" : "topSide");
    const active = i === state.running;
    el.classList.toggle("running", active);
    const left = Math.max(
      0,
      Math.ceil(
        (state.clock[i] - (active ? performance.now() - playedAt : 0)) / 1000,
      ),
    );
    el.lastChild.textContent = state.timed
      ? Math.floor(left / 60) + ":" + String(left % 60).padStart(2, "0")
      : "—";
    el.firstChild.textContent =
      t(i ? "Black" : "White") +
      (i === state.human || state.online ? "" : " · " + state.opponent);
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
async function navigate(name) {
  if (leaveEditor && !leaveEditor.exit(state.online || state.guest)) return;
  if (exitReview) {
    const stopping = exitReview();
    if (!state.online && !state.guest) await stopping;
  }
  if (exitTrial) await exitTrial(!state.online && !state.guest);
  if (state.online || state.guest) name = "Play";
  tab = name;
  refreshGuide = null;
  selected = null;
  revision = null;
  for (const b of $("nav").children)
    b.classList.toggle("active", b.textContent === t(name));
  $("workspace").hidden = !["Play", "Analyse"].includes(name);
  page.hidden = !$("workspace").hidden;
  page.replaceChildren(title(name));
  panel.replaceChildren();
  $("topSide").hidden = $("bottomSide").hidden = name !== "Play";
  if (name === "Play") return live();
  if (name === "Games" || name === "Train") return games(name);
  if (name === "Settings") return preferences();
  if (name === "Vintage") return vintage();
  if (name === "Analyse") return explore(new Chess(state.fen));
}
function moveList(game, go, ply) {
  const list = node("div", "", "moves");
  const moves = game.history({ verbose: true });
  moves.forEach((move, i) => {
    if (move.color === "w" || i === 0)
      list.append(node("small", move.before.split(" ")[5] + "."));
    if (i === 0 && move.color === "b") list.append(node("span"));
    list.append(
      button(
        move.san,
        () => go(i + 1),
        i + 1 === ply ? "quiet active" : "quiet",
      ),
    );
  });
  return list;
}
function correctionText(changes) {
  return changes
    .map(({ piece, square }) => (piece === " " ? "×" : piece) + " " + square)
    .join(" · ");
}
async function live() {
  clock();
  const rev = JSON.stringify([
    state.id,
    state.fen,
    state.expected,
    state.actual,
    state.occupied,
    state.pending,
    state.phase,
    state.paused,
    state.connected,
    state.lines,
    state.opening,
    state.opponent,
    reversed,
  ]);
  if (revision === rev) return;
  revision = rev;
  const s = state;
  const changes = corrections(s.expected || s.fen, s);
  draw(s.expected || s.fen, null, changes, s.highlight || []);
  panel.replaceChildren(
    node("small", t("Live game")),
    title(s.paused ? "Pause" : s.phase === "end" ? s.result : s.phase),
    node("p", [s.last, s.opening].filter(Boolean).join(" · ")),
  );
  if (changes.length)
    panel.append(node("p", correctionText(changes), "corrections"));
  if (s.occupied)
    panel.append(
      node("p", t("Occupancy only. Check each piece and colour."), "muted"),
    );
  if (s.pending) panel.append(title(s.pending));
  if (s.connected === false) panel.append(node("p", t("Board disconnected")));
  const actions = row(
    button("Flip", () => {
      reversed = !reversed;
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
  if (revision !== rev || tab !== "Play") return;
  historyGame = new Chess();
  historyGame.loadPgn(pgn);
  if (s.ply) {
    if (s.phase === "end")
      controls.append(button("Replay", () => startReview(pgn)));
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
async function catalogue() {
  if (!collection) {
    const programs = [];
    for (let i = 0; ; i += 32) {
      const batch = await act("vintage", i);
      programs.push(...batch);
      if (batch.length < 32) break;
    }
    collection = programs;
  }
  return collection;
}
function stored(name) {
  try {
    return JSON.parse(localStorage.getItem("femto." + name)) || {};
  } catch {
    return {};
  }
}
function save(name, value) {
  localStorage.setItem("femto." + name, JSON.stringify(value));
}
async function setup(machine, profile, source, selectedName = "") {
  const base = await api("settings");
  const p = { ...base, ...profile };
  const shared = base.profiles;
  const local = stored("profiles");
  const fields = {};
  const message = node("p", "", "muted");
  const startButton = button("Start", () => launch(), "");
  const saveLocal = button("Save", () => saveAs("local"));
  const saveShared = button("Save on device", () => saveAs("device"));
  const duplicate = button("Duplicate", () => saveAs(source, true));
  const controls = [startButton, saveLocal, saveShared, duplicate];
  let pending = false;
  function validate() {
    const missing = Object.values(fields).find(
      (f) => !f.parentElement.hidden && f.selectedOptions[0]?.disabled,
    );
    message.textContent = missing ? missing.selectedOptions[0].textContent : "";
    for (const control of controls) control.disabled = !!missing || pending;
    if (
      shared.revision == null ||
      (source !== "device" && shared.items.length >= shared.limit)
    )
      saveShared.disabled = true;
    if (source === "device" && shared.items.length >= shared.limit)
      duplicate.disabled = true;
  }
  function option(name, label, values, current, change = validate) {
    const widget = choose(label, values, current, change);
    const select = widget.lastChild;
    fields[name] = select;
    if (
      current != null &&
      !values.some(([id]) => String(id) === String(current))
    ) {
      const absent = new Option(
        t("Unavailable") + " · " + current,
        current,
        false,
        true,
      );
      select.add(absent);
      absent.disabled = true;
    }
    return widget;
  }
  const rating = input("Elo", p.elo);
  rating.type = "number";
  rating.min = 600;
  rating.max = 2600;
  rating.required = true;
  const vintageBox = node("div");
  let generation = 0;
  async function update() {
    const id = ++generation;
    const vintage = fields.engine.value === "Vintage";
    rating.parentElement.hidden = fields.engine.value !== "HumanLike";
    vintageBox.hidden = !vintage;
    fields.clock.parentElement.hidden = vintage;
    for (const key of ["level", "module", "vintage"]) delete fields[key];
    pending = vintage;
    validate();
    if (!vintage) return;
    const list = (await catalogue()).filter((m) => m.installed);
    if (id !== generation) return;
    const slot = node("div"),
      levelsBox = node("div");
    async function setLevel() {
      const chosen = fields.vintage.value;
      const item = list.find((m) => m.id === chosen);
      delete fields.level;
      delete fields.module;
      slot.replaceChildren();
      levelsBox.replaceChildren();
      pending = true;
      validate();
      if (!item) return;
      const levels = await act("levels", chosen);
      if (id !== generation || fields.vintage.value !== chosen) return;
      fields.clock.parentElement.hidden = levels.length > 0;
      if (levels.length)
        levelsBox.append(
          option(
            "level",
            "Level",
            levels.map((text, i) => [i + 1, text]),
            chosen === p.vintage ? p.level : 1,
          ),
        );
      const module = chosen === p.vintage ? p.module : "auto";
      if (item.modules.length || !["auto", "none"].includes(module))
        slot.append(
          option(
            "module",
            "Module",
            [
              ["auto", "Auto"],
              ["none", "Off"],
              ...item.modules.map((m) => [m, m]),
            ],
            module,
          ),
        );
      pending = false;
      validate();
    }
    vintageBox.replaceChildren(
      option(
        "vintage",
        "Vintage",
        list.map((m) => [m.id, m.name]),
        machine || p.vintage,
        setLevel,
      ),
      levelsBox,
      slot,
    );
    await setLevel();
  }
  function values() {
    return {
      ...Object.fromEntries(
        Object.entries(fields).map(([k, v]) => [k, v.value]),
      ),
      elo: fields.engine.value === "HumanLike" ? +rating.value : base.elo,
      level: Number(fields.level?.value) || 1,
      module: fields.module?.value || "auto",
    };
  }
  function ready() {
    return fields.engine.value !== "HumanLike" || rating.reportValidity();
  }
  async function launch() {
    if (!ready() || (state.ply && !confirm(t("Replace the current game?"))))
      return;
    await act("start", null, values());
    $("modal").close();
    await navigate("Play");
  }
  async function saveAs(target, copy = false) {
    if (!ready()) return;
    const previous = !copy && source === target ? selectedName : "";
    const name = prompt(
      t("Profiles") +
        " · " +
        t(target === "device" ? "On device" : "This browser"),
      previous,
    )?.trim();
    if (!name) return;
    if (
      Array.from(name).length > 24 ||
      /\p{Cc}/u.test(name) ||
      Object.hasOwn(Object.prototype, name) ||
      name === "prototype"
    ) {
      message.textContent = t("Invalid profile name");
      return;
    }
    const names =
      target === "device"
        ? shared.items.map((p) => p.name)
        : Object.keys(local);
    if (name !== previous && names.includes(name)) {
      message.textContent = t("Name already used");
      return;
    }
    const next = values();
    if (target === "device") {
      try {
        await act("saveProfile", name, {
          ...next,
          previous,
          revision: shared.revision,
        });
      } catch {
        message.textContent = t("Could not save profile");
        return;
      }
    } else {
      if (previous && previous !== name) delete local[previous];
      local[name] = next;
      save("profiles", local);
    }
    notice("Changes saved");
    await setup(null, next, target, name);
  }
  function saved(target, name, data) {
    const pick = button("", () => setup(null, data, target, name));
    pick.textContent = name;
    const remove = button("Delete", async () => {
      if (!confirm(t("Delete") + " · " + name + "?")) return;
      if (target === "device")
        await act("deleteProfile", name, { revision: shared.revision });
      else {
        delete local[name];
        save("profiles", local);
      }
      await setup();
    });
    return row(
      pick,
      remove,
      ...(data.missing
        ? [node("small", t("Unavailable") + " · " + data.missing)]
        : []),
    );
  }
  const clocks = base.clockKeys.map((key, i) => [key, base.cadences[i]]);
  for (const key of [base.clock, ...shared.items.map((item) => item.clock)]) {
    if (!clocks.some(([v]) => v === key)) clocks.push([key, key]);
  }
  const selectedClock =
    profile?.clock ?? base.clockKeys[profile?.cadence] ?? base.clock;
  const choices = (ids, labels) => [
    ["", "Off"],
    ...ids.map((id, i) => [id, labels[i]]),
  ];
  const packs = base.audio ? base.voicePacks : [];
  modal(
    title("New game"),
    ...(selectedName
      ? [
          node(
            "strong",
            selectedName +
              " · " +
              t(source === "device" ? "On device" : "This browser"),
          ),
        ]
      : []),
    option(
      "engine",
      "Opponent",
      base.engines.map((k) => [
        k,
        { HumanLike: "Maia", Strong: "Gaia", Vintage: "Vintage" }[k],
      ]),
      machine ? "Vintage" : p.engine,
      update,
    ),
    wrap("label", "", "Elo", rating),
    vintageBox,
    option(
      "color",
      "Side",
      ["White", "Black", "Random"].map((k) => [k, k]),
      p.color,
    ),
    option("clock", "Time control", clocks, selectedClock),
    option(
      "tutor",
      "Tutor",
      [
        ["off", "Off"],
        ["mistakes", "Mistakes"],
        ["players", "Players"],
      ],
      p.tutor,
    ),
    ...(packs.length || profile?.voicePack
      ? [
          option(
            "voicePack",
            "Voice",
            choices(packs, base.voices),
            profile?.voicePack ?? packs[base.voice - 1] ?? "",
          ),
        ]
      : []),
    ...(base.books.length || profile?.bookFile
      ? [
          option(
            "bookFile",
            "Book",
            choices(base.bookFiles, base.books),
            profile?.bookFile ?? base.bookFiles[base.book] ?? "",
          ),
        ]
      : []),
    message,
    row(
      startButton,
      saveLocal,
      ...(base.card ? [saveShared] : []),
      ...(selectedName ? [duplicate] : []),
    ),
    ...(base.card
      ? [
          node(
            "h3",
            t("On device") + " · " + shared.items.length + " / " + shared.limit,
          ),
          ...(shared.revision == null
            ? [node("small", t("Could not save profile"))]
            : []),
          ...shared.items.map((item) => saved("device", item.name, item)),
        ]
      : []),
    ...(Object.keys(local).length
      ? [
          node("h3", t("This browser")),
          ...Object.entries(local).map(([name, data]) =>
            saved("local", name, data),
          ),
        ]
      : []),
  );
  await update();
}

let exitReview;

function reviewAnalysis(moves, initial, go, headers) {
  const block = node("div", "", "game-analysis");
  if (moves.length > maxPlies) {
    block.append(node("small", t("Analysis limited to 512 half-moves")));
    return { block, select: () => {} };
  }
  const positions = [initial, ...moves.map((m) => m.after)];
  const points = [];
  let selected = 0,
    controller,
    task,
    message = "";
  const chart = node("canvas");
  chart.width = 800;
  chart.height = 208;
  chart.tabIndex = 0;
  chart.setAttribute("role", "slider");
  chart.setAttribute("aria-label", t("Evaluation for White"));
  chart.setAttribute("aria-valuemin", "0");
  chart.setAttribute("aria-valuemax", moves.length);
  const jump = (ply) => {
    const focus = document.activeElement === chart;
    go(ply);
    if (focus) chart.focus({ preventScroll: true });
  };
  chart.onclick = (e) => {
    const box = chart.getBoundingClientRect();
    jump(plyAt((e.clientX - box.left) / box.width, moves.length));
  };
  chart.onkeydown = (e) => {
    const keys = {
      ArrowLeft: selected - 1,
      ArrowDown: selected - 1,
      ArrowRight: selected + 1,
      ArrowUp: selected + 1,
      Home: 0,
      End: moves.length,
    };
    if (Object.hasOwn(keys, e.key)) {
      e.preventDefault();
      jump(Math.max(0, Math.min(moves.length, keys[e.key])));
    }
  };
  const action = button(
    "Analyse game",
    () => (controller ? stop() : start()),
    "",
  );
  const status = node("small");
  status.setAttribute("role", "status");
  const detail = node("div");
  const turns = node("div", "", "turns");
  const label = (i) => {
    if (!i) return t("Start");
    const m = moves[i - 1];
    return m.before.split(" ")[5] + (m.color === "w" ? ". " : "… ") + m.san;
  };
  let savedCount = 0;
  const add = button("Add to training", () => {
    if (savedCount === points.length) return navigate("Train");
    const additions = reviewExercises(moves, points, headers);
    if (!additions.length) return notice("No exercises");
    save("practiceReviews", mergeReviews(stored("practiceReviews"), additions));
    savedCount = points.length;
    notice("Changes saved");
    paint();
  });
  block.append(row(action, status), chart, detail, turns, add);
  function paint() {
    action.textContent = t(
      controller
        ? "Cancel analysis"
        : points.length
          ? "Resume analysis"
          : "Analyse game",
    );
    action.hidden = !controller && points.length === positions.length;
    const progress = points.length + " / " + positions.length;
    status.textContent = [
      t(message),
      controller || points.length ? progress : "",
    ]
      .filter(Boolean)
      .join(" · ");
    add.hidden = true;
    chart.hidden = detail.hidden = points.length === 0;
    if (!points.length) return;
    const changes = turningPoints(moves, points);
    add.hidden =
      !!controller ||
      !changes.some(
        ({ ply }) =>
          points[ply - 1].best && points[ply - 1].best !== moves[ply - 1].lan,
      );
    add.textContent = t(
      savedCount === points.length ? "Train" : "Add to training",
    );
    plot(chart, points, moves.length, selected, changes);
    const value = points[selected]?.score || "…";
    chart.setAttribute("aria-valuenow", selected);
    chart.setAttribute("aria-valuetext", label(selected) + " · " + value);
    detail.replaceChildren(
      node("small", t("Evaluation for White") + " · "),
      node("strong", label(selected) + " · " + value),
    );
    const before = points[selected - 1];
    if (
      points[selected] &&
      before?.best &&
      before.best !== moves[selected - 1].lan
    ) {
      const best = notation(positions[selected - 1], [before.best]);
      if (best)
        detail.append(node("div", t("Alternative") + " · " + best, "muted"));
    }
    turns.replaceChildren();
    if (changes.length) {
      turns.append(node("small", t("Turning points")));
      for (const { ply } of changes)
        turns.append(
          button(
            label(ply) +
              " · " +
              points[ply - 1].score +
              " → " +
              points[ply].score,
            () => go(ply),
            ply === selected ? "quiet active" : "quiet",
          ),
        );
    }
  }
  function stop() {
    controller?.abort();
    return task;
  }
  function start() {
    if (!state.reviewReady) {
      message = "Wait until the board is idle";
      paint();
      return;
    }
    const anchor = { id: state.id, ply: state.ply, position: state.fen };
    const send = (op, value, more) => act(op, value, { ...anchor, ...more });
    controller = new AbortController();
    message = "Analysing…";
    paint();
    exitReview = stop;
    task = analyseGame(positions, points, send, controller.signal, paint)
      .then((result) => (message = result))
      .catch(
        () =>
          (message = state?.reviewReady
            ? "Analysis stopped"
            : "Wait until the board is idle"),
      )
      .finally(() => {
        if (exitReview === stop) exitReview = null;
        controller = null;
        paint();
      });
    return task;
  }
  return {
    block,
    select: (i) => {
      selected = i;
      paint();
    },
  };
}

function startReview(pgn, ply = 0) {
  const game = new Chess();
  game.loadPgn(parserText(pgn));
  const moves = game.history({ verbose: true });
  const initial = moves[0]?.before || game.fen();
  const notes = [...mainLine(pgn)];
  const intro = game.getComments().find((c) => c.fen === initial)?.comment;
  const finished =
    ["1-0", "0-1", "1/2-1/2"].includes(game.getHeaders().Result) ||
    game.isGameOver();
  const analysis =
    finished && moves.length
      ? reviewAnalysis(moves, initial, go, game.getHeaders())
      : null;
  tab = "Review";
  revision = null;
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
    first.setAttribute("aria-label", t("Start"));
    last.setAttribute("aria-label", t("End"));
    analysis?.select(i);
    panel.replaceChildren(
      node("small", t("Replay")),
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
              [
                note.emt && t("Move time") + " " + note.emt,
                note.clk && t("Clock") + " " + note.clk,
              ]
                .filter(Boolean)
                .join(" · "),
            ),
          ]
        : []),
      node("p", i ? note?.comment || "" : intro || ""),
      row(
        button("Analyse", async () => {
          await exitReview?.();
          if (tab === "Review") explore(new Chess(fen));
        }),
        button(
          "Play from here",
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
        button("Back", () => navigate("Games")),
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
async function sendPosition(fen, op, moves = "") {
  if (!confirm(t("Replace the current game?"))) return;
  await act(op, fen, { moves, confirmed: true, paused: state.paused });
  await navigate("Play");
}
async function diagram(fen, arrows = []) {
  const pos = squares(fen);
  const sprite = new Image();
  sprite.src = "/pieces.svg";
  await sprite.decode();
  const canvas = node("canvas");
  canvas.width = canvas.height = 800;
  const ctx = canvas.getContext("2d");
  for (let i = 0; i < 64; i++) {
    const x = i % 8,
      y = Math.floor(i / 8),
      p = pos[reversed ? 63 - i : i];
    ctx.fillStyle = (x + y) % 2 ? "#739889" : "#f2ecd9";
    ctx.fillRect(x * 100, y * 100, 100, 100);
    if (p === " ") continue;
    const [col, row] = tile(p);
    ctx.drawImage(sprite, col * 100, row * 100, 100, 100, x * 100, y * 100, 100, 100);
  }
  drawArrows(ctx, reversed, arrows);
  canvas.toBlob((blob) => download("FemtoChess.png", blob, "image/png"));
}
// The card serves one PGN at a time. This index lives only for the current
// exploration, so following a move never triggers another library scan.
function personalExplorer(move, replay) {
  const box = node("section", "", "personal");
  box.hidden = true;
  const status = node("small"),
    controls = row(),
    results = node("div");
  box.append(node("strong", t("My games")), status, controls, results);
  let generation = 0,
    fen,
    report,
    render,
    updateTree;
  const toggle = button("My games", () => open(box.hidden));
  toggle.setAttribute("aria-pressed", "false");
  function open(on) {
    box.hidden = !on;
    toggle.setAttribute("aria-pressed", String(on));
    toggle.classList.toggle("active", on);
    render = updateTree = null;
    controls.replaceChildren();
    results.replaceChildren();
    status.textContent = "…";
    const version = ++generation;
    const active = () =>
      version === generation &&
      box.isConnected &&
      state &&
      !state.online &&
      !state.guest;
    if (on)
      return scan(active).catch((error) => {
        if (active()) {
          status.textContent = t("Unavailable");
          throw error;
        }
      });
  }
  async function scan(active) {
    const headers = stored("headers"),
      games = [];
    let skipped = 0,
      limited = false,
      plies = 0,
      bytes = 0;
    const names = await listFiles("games", active, 2049);
    const utf8 = new TextEncoder(),
      decoder = new TextDecoder();
    files: for (const [index, name] of names.entries()) {
      if (!active()) return;
      if (index >= 2048 || games.length >= 2048) {
        limited = true;
        break;
      }
      status.textContent = index + " / " + names.length;
      let response;
      try {
        response = await request("file", name, { "X-Collection": "games" });
      } catch (error) {
        if (error.message !== "403" && error.message !== "404") throw error;
        skipped++;
        continue;
      }
      if (!active()) {
        await response.body?.cancel();
        return;
      }
      if (Number(response.headers.get("content-length")) > maxFile) {
        await response.body?.cancel();
        skipped++;
        continue;
      }
      const text = await response.text();
      for (const [part, raw] of text
        .trim()
        .split(/\r?\n\s*\r?\n(?=\[|\uFEFF\[)/)
        .entries()) {
        if (!active()) return;
        if (!raw) continue;
        const data = utf8.encode(raw);
        if (data.length > 65536) {
          skipped++;
          continue;
        }
        if (games.length >= 2048 || bytes + data.length > 8 * 1024 * 1024) {
          limited = true;
          break files;
        }
        try {
          // Detach this PGN from the source string, which can include large skipped games.
          const game = savedGame(
            decoder.decode(data),
            headers[noteId("games", name, part)],
          );
          plies += game.line.length - 1;
          if (plies > 100000) {
            limited = true;
            break files;
          }
          bytes += data.length;
          games.push(game);
        } catch {
          skipped++;
        }
        if (part % 8 === 7) await new Promise((r) => setTimeout(r, 0));
      }
    }
    if (!active()) return;
    status.textContent = [
      t("Games") + " " + games.length,
      skipped ? t("Skipped") + " " + skipped : "",
      limited ? t("Index limit reached") : "",
    ]
      .filter(Boolean)
      .join(" · ");
    const player = input("Search by player");
    let book,
      side = "white",
      replies,
      revision = 0;
    const colour = choose(
      "Side",
      [
        ["white", "White"],
        ["black", "Black"],
      ],
      side,
      (value) => {
        side = value;
        replies = repertoireReplies(book, side);
        render();
      },
    );
    colour.hidden = true;
    const files = await listFiles("repertoires", active);
    if (!active()) return;
    const select = choose(
      "Repertoire",
      [["", "Off"], ...files.map((name) => [name, name])],
      "",
      async (name) => {
        const id = ++revision;
        book = replies = null;
        colour.hidden = true;
        render();
        if (!name) return;
        try {
          const response = await request("file", name, {
            "X-Collection": "repertoires",
          });
          if (
            Number(response.headers.get("content-length")) >=
            2 * 1024 * 1024
          ) {
            await response.body?.cancel();
            throw Error("Repertoire limit exceeded");
          }
          const text = await response.text();
          if (!active() || revision !== id) return;
          book = readStudy(text);
          side =
            book[0].headers.Orientation?.toLowerCase() === "black"
              ? "black"
              : "white";
          replies = repertoireReplies(book, side);
          colour.querySelector("select").value = side;
          colour.hidden = false;
          render();
        } catch (error) {
          if (!active() || revision !== id) return;
          select.querySelector("select").value = "";
          studyError(error);
        }
      },
    );
    controls.append(player);
    if (files.length) controls.append(select, colour);
    function card({ game, ply }) {
      const { White, Black, Result, Date } = game.h;
      const item = node("div", "", "match");
      item.append(
        node("strong", (White || "?") + " – " + (Black || "?")),
        node(
          "small",
          [Date?.includes("?") ? null : Date, Result, game.line[ply].san]
            .filter(Boolean)
            .join(" · "),
        ),
      );
      const actions = row(button("Replay", () => replay(gameText(game), ply)));
      const miss = replies && firstDeparture(game, replies);
      if (miss) {
        const { move, choices } = miss;
        const parts = move.fen.split(" ");
        const label = parts[5] + (side === "white" ? ". " : "… ") + move.san;
        item.append(
          node(
            "small",
            t("First departure") +
              " · " +
              label +
              " → " +
              [...choices.values()].join(", "),
          ),
        );
        actions.append(button(label, () => replay(gameText(game), miss.ply)));
        let answer = choices.keys().next().value;
        if (choices.size > 1)
          actions.append(
            choose("Repertoire", [...choices], answer, (v) => (answer = v)),
          );
        actions.append(
          button("Add to training", () => {
            const task = exercise(
              move.fen,
              answer,
              side === "white" ? White : Black,
              move.uci,
            );
            if (!task) return notice("No exercises");
            save(
              "practiceReviews",
              mergeReviews(stored("practiceReviews"), [task]),
            );
            notice("Changes saved");
          }),
        );
      }
      item.append(actions);
      return item;
    }
    render = () => {
      const { matches, moves } = atPosition(
        games,
        fen,
        player.value,
        book ? side : undefined,
      );
      results.replaceChildren(
        node(
          "strong",
          t("Position") + " · " + matches.length + " / " + games.length,
        ),
      );
      if (!matches.length) results.append(node("small", t("No games")));
      else if (matches.length < 5)
        results.append(node("small", t("Small sample")));
      const comparison = node("div");
      // A late card read must not reset pagination or the chosen training answer.
      updateTree = () => {
        comparison.replaceChildren();
        const tree = new Map((report?.moves || []).map((m) => [m.uci, m]));
        const local = new Map(moves.map((m) => [m.uci, m]));
        const candidates = new Set([...local.keys(), ...tree.keys()]);
        if (candidates.size) {
          const table = node("table", "", "comparison");
          const header = table.createTHead().insertRow();
          for (const label of ["Move", "My games", "Opening tree"])
            header.append(node("th", t(label)));
          const body = table.createTBody();
          for (const uci of candidates) {
            const tr = body.insertRow();
            tr.insertCell().append(
              button(notation(fen, [uci]), () => move(uci)),
            );
            for (const data of [local.get(uci), tree.get(uci)]) {
              const cell = tr.insertCell();
              cell.textContent = data
                ? [data.wins, data.draws, data.losses].join(" / ")
                : "—";
              if (data?.unknown)
                cell.append(node("small", "+ " + data.unknown + " ?"));
            }
          }
          comparison.append(
            node(
              "small",
              t("Wins / draws / losses") +
                " · " +
                t(fen.split(" ")[1] === "w" ? "White" : "Black") +
                " · ? " +
                t("Unknown"),
            ),
            table,
          );
        }
        if (report && !report.sampleBusy) {
          const sample = report.sample;
          const [low, high] = sample?.range || [];
          comparison.append(
            node(
              "small",
              [
                t("Opening tree"),
                sample?.source,
                low == null
                  ? ""
                  : "Elo " + low + (high == null ? "+" : "–" + high),
                sample
                  ? sample.games
                    ? t("Top eight moves")
                    : t("No games")
                  : t("Unavailable"),
              ]
                .filter(Boolean)
                .join(" · "),
            ),
          );
        }
      };
      updateTree();
      results.append(
        comparison,
        paged(matches, (items) => wrap("div", "", ...items.map(card))),
      );
    };
    player.oninput = render;
    render();
  }
  return {
    toggle,
    box,
    open,
    update(position, data) {
      if (fen === position && report && !report.sampleBusy && data) return;
      fen = position;
      report = data;
      if (data) updateTree?.();
      else render?.();
    },
  };
}
let exitTrial;
function temporary(fen, personal = false) {
  if (exitTrial || state.guest || state.online) return;
  if (!state.paused && !confirm(t("Pause the game to explore variations?")))
    return;
  page.hidden = true;
  $("workspace").hidden = false;
  const tree = root(fen);
  const library = personalExplorer(move, async (pgn, ply) => {
    if (!anchor.paused && !confirm(t("Leave exploration and resume the game?")))
      return;
    await exitTrial?.(true);
    if (tab === "Analyse" && state && !state.online && !state.guest)
      startReview(pgn, ply);
  });
  let current = tree,
    pick,
    annotate = false,
    best;
  const report = node("div", "", "report");
  const path = row(),
    next = row();
  const back = button("Back", () => go(current.parent));
  let compare = false,
    elo = 1600,
    band = false,
    epoch = 0;
  const filters = row(
    choose(
      "Maia Elo",
      Array.from({ length: 21 }, (_, i) => [
        600 + 100 * i,
        String(600 + 100 * i),
      ]),
      elo,
      (value) => {
        elo = Number(value);
        go(current);
      },
    ),
    choose(
      "Played games",
      [
        ["all", "All ratings"],
        ["band", "Same Elo band"],
      ],
      "all",
      (value) => {
        band = value === "band";
        go(current);
      },
    ),
  );
  filters.hidden = true;
  const toggle = button("Compare moves", () => {
    compare = !compare;
    filters.hidden = !compare;
    toggle.setAttribute("aria-pressed", String(compare));
    toggle.classList.toggle("active", compare);
    go(current);
  });
  toggle.setAttribute("aria-pressed", "false");
  const pen = button("Arrows", () => {
    annotate = !annotate;
    pen.setAttribute("aria-pressed", String(annotate));
    pen.classList.toggle("active", annotate);
    pick = null;
    paintBoard();
  });
  const arrows = () => [
    ...(best ? [[best, "#006bbddd"]] : []),
    ...current.arrows.map((m) => [m, "#c4450cdd"]),
  ];
  function overlay() {
    board.querySelector("canvas")?.remove();
    if (!best && !current.arrows.length) return;
    const canvas = node("canvas");
    canvas.width = canvas.height = 800;
    drawArrows(canvas.getContext("2d"), reversed, arrows());
    board.append(canvas);
  }
  function paintBoard() {
    draw(current.fen, click, null, pick ? [pick] : []);
    overlay();
  }
  function move(uci) {
    let target;
    try {
      target = branch(tree, current, uci);
    } catch {
      paintBoard();
      return notice("Try again");
    }
    if (!target) return notice("Variation limit reached");
    go(target);
  }
  function click(sq) {
    const from = pick;
    pick = null;
    if (!from) pick = sq;
    else if (from !== sq) {
      const uci = from + sq;
      if (annotate) {
        const list = current.arrows,
          at = list.indexOf(uci);
        if (at >= 0) list.splice(at, 1);
        else if (list.length < 8) list.push(uci);
        else notice("Clear arrows");
      } else {
        const promote =
          new Chess(current.fen).get(from)?.type === "p" && /[18]$/.test(sq);
        const suffix = promote ? prompt("Q R B N", "Q")?.toLowerCase() : "";
        if (!promote || suffix) return move(uci + suffix);
      }
    }
    paintBoard();
  }
  function go(target) {
    epoch++;
    current = target;
    library.update(target.fen);
    best = pick = null;
    paintBoard();
    back.disabled = current === tree;
    const trail = [];
    for (let n = current; n.parent; n = n.parent)
      trail.unshift(
        button(n.label, () => go(n), n === current ? "quiet active" : "quiet"),
      );
    path.replaceChildren(...trail);
    path.scrollLeft = path.scrollWidth;
    next.replaceChildren(
      ...current.children.map((n) => button("↳ " + n.label, () => go(n))),
    );
    report.replaceChildren(node("small", t("Analysing…")));
    if (!pending) schedule(180);
  }
  function comparison(data) {
    const sample = data.sample;
    const percent = (p) =>
      p == null
        ? "—"
        : p.toLocaleString(locale, {
            style: "percent",
            maximumFractionDigits: 1,
          });
    const table = node("table", "", "comparison");
    const header = table.createTHead().insertRow();
    for (const text of [
      t("Move"),
      data.source,
      "Maia " + data.elo,
      t("Played"),
    ])
      header.append(node("th", text));
    const body = table.createTBody();
    for (const r of comparisonRows(data)) {
      const san = notation(current.fen, [r.uci]);
      if (!san) continue;
      const tr = body.insertRow();
      tr.insertCell().append(button(san, () => move(r.uci)));
      tr.insertCell().textContent = r.score ?? "—";
      tr.insertCell().textContent = percent(r.probability);
      const played = tr.insertCell();
      played.textContent = percent(r.frequency);
      if (r.count != null)
        played.append(node("small", r.count.toLocaleString(locale)));
    }
    if (sample) {
      const [low, high] = sample.range || [];
      const range =
        low == null
          ? t("All ratings")
          : "Elo " + low + (high == null ? "+" : "–" + high);
      report.append(
        node(
          "small",
          [
            sample.source,
            range,
            sample.games
              ? t("Games") + " " + sample.games.toLocaleString(locale)
              : t("No games"),
          ]
            .filter(Boolean)
            .join(" · "),
        ),
      );
    } else if (!data.sampleBusy)
      report.append(
        node("small", t("Played games") + " · " + t("Unavailable")),
      );
    if (!data.maiaBusy && !data.maia.length)
      report.append(node("small", "Maia · " + t("Unavailable")));
    if (!data.busy && !data.lines.length)
      report.append(node("small", data.source + " · " + t("Unavailable")));
    if (body.rows.length)
      report.append(
        table,
        node(
          "small",
          t("Evaluation for White") + " · — " + t("Outside the selection"),
        ),
      );
  }
  function show(data) {
    library.update(current.fen, data);
    const side = current.fen.split(" ")[1] === "w" ? "White" : "Black";
    const lines = node("div");
    best = null;
    for (const line of data.lines) {
      const san = notation(current.fen, line.moves);
      if (!san) continue;
      best ??= line.moves[0];
      const dtz = line.dtz == null ? "" : " · DTZ " + line.dtz;
      lines.append(
        button(line.score + dtz + "  " + san, () => move(line.moves[0])),
      );
    }
    overlay();
    const depth = data.depth ? " · " + t("Depth") + " " + data.depth : "";
    report.replaceChildren(
      node("strong", [t(side), data.opening].filter(Boolean).join(" · ")),
    );
    if (compare && !data.gameOver) comparison(data);
    if (best)
      report.append(
        node("small", data.source + depth + " · " + t("Evaluation for White")),
        lines,
      );
    if (data.busy) report.append(node("small", t("Analysing…")));
    else if (!best && (!compare || data.gameOver))
      report.append(
        node(
          "small",
          t(
            new Chess(current.fen).isGameOver()
              ? "Game over"
              : "No analysis available",
          ),
        ),
      );
    if (data.moves.length) {
      report.append(
        node(
          "small",
          t("Opening") + " · " + t("Wins / draws / losses") + " · " + t(side),
        ),
      );
      for (const m of data.moves) {
        const san = notation(current.fen, [m.uci]);
        if (!san) continue;
        const rating = m.rating ? " · Elo " + m.rating : "";
        report.append(
          button(
            san + "  " + [m.wins, m.draws, m.losses].join(" / ") + rating,
            () => move(m.uci),
          ),
        );
      }
    }
  }

  // Serialise position changes, polls and exit. Only the newest diagram matters.
  const anchor = {
    id: state.id,
    ply: state.ply,
    position: state.fen,
    paused: state.paused,
  };
  let rev,
    sent,
    timeout,
    pending,
    closed = false;
  async function update() {
    const target = current,
      version = epoch;
    if (sent !== version) {
      rev = await act("explore", target.fen, {
        ...anchor,
        ...(compare ? { elo, band } : {}),
        confirmed: true,
        revision: rev,
      });
      sent = version;
      if (closed || sent !== epoch) return 120;
    }
    const data = await act("exploreStatus", undefined, {
      ...anchor,
      revision: rev,
    });
    if (closed || sent !== epoch) return 120;
    show(data);
    return data.busy ? 450 : 3000;
  }
  function schedule(delay) {
    clearTimeout(timeout);
    timeout = setTimeout(async () => {
      pending = update();
      try {
        const delay = await pending;
        if (!closed) schedule(delay);
      } catch {
        if (!closed) {
          notice("Try again");
          await navigate("Play");
        }
      } finally {
        pending = null;
      }
    }, delay);
  }
  exitTrial = async (resume) => {
    exitTrial = null;
    closed = true;
    clearTimeout(timeout);
    panel.replaceChildren();
    board.replaceChildren();
    if (!resume) return;
    // A final position may still be awaiting its revision.
    try {
      await pending;
      if (rev !== undefined)
        await act("endExplore", undefined, { ...anchor, revision: rev });
    } catch {
      notice("Try again");
    }
  };
  tab = "Analyse";
  refreshGuide = revision = null;
  for (const b of $("nav").children)
    b.classList.toggle("active", b.textContent === t(tab));
  $("topSide").hidden = $("bottomSide").hidden = true;
  path.classList.add("trail");
  panel.replaceChildren(
    row(
      button("Return to game", () => navigate("Play"), ""),
      back,
      button("Flip", () => {
        reversed = !reversed;
        paintBoard();
      }),
    ),
    row(
      pen,
      button("Clear arrows", () => {
        current.arrows = [];
        pick = null;
        paintBoard();
      }),
      button("PNG", () => diagram(current.fen, arrows())),
      toggle,
      library.toggle,
    ),
    filters,
    path,
    next,
    library.box,
    report,
  );
  go(tree);
  schedule(0);
  if (personal) return library.open(true);
}
function explore(game) {
  tab = "Analyse";
  page.hidden = true;
  $("workspace").hidden = false;
  revision = null;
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
      error.textContent = t(message);
      error.hidden = false;
    };
    fen.oninput = () => {
      error.hidden = true;
    };
    async function checked(
      action,
      value = fen.value.trim().replace(/\s+/g, " "),
    ) {
      const original = fen.value;
      let next;
      try {
        next = new Chess(value);
      } catch {
        return fail("Invalid position");
      }
      const legal = await act("validatePosition", value);
      if (!fen.isConnected || original !== fen.value) return;
      if (!legal) return fail("Invalid position");
      error.hidden = true;
      return action(next, value);
    }
    const click = (sq) => {
      if (fen.value !== current) return fail("Import the FEN first.");
      if (brush) return edit(paint(current, sq, brush));
      if (draft) return fail("Select Play to finish editing.");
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
          notice("Try again");
        }
      }
      render();
    };
    const resume = button("Resume", async () => {
      await act("resume");
      guiding = false;
      render(false);
    });
    const guide = node("div", "", "placement");
    guide.setAttribute("role", "status");
    const read = button("Physical board", () => {
      if (!state.actual || state.occupied) return;
      edit(state.actual + " " + parts[1] + " - - 0 1", null);
    });
    const compare = button(
      guiding ? "Back" : "Guide placement",
      () => {
        if (guiding) {
          guiding = false;
          render(expanded);
        } else {
          return checked(async (next, value) => {
            if (value !== current) return fail("Import the FEN first.");
            if (!state.paused) {
              if (!confirm(t("Pause the game to set up the board?"))) return;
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
    const sensor = node(
      "p",
      t("Occupancy only. Check each piece and colour."),
      "muted",
    );
    let last;
    refreshGuide = () => {
      const key = JSON.stringify([
        state.actual,
        state.occupied,
        state.paused,
        state.connected,
      ]);
      if (key === last) return;
      last = key;
      resume.hidden = !state.paused;
      read.disabled = !state.actual || !!state.occupied;
      sensor.hidden = !state.occupied;
      const available = !!(state.actual || state.occupied);
      compare.disabled = !guiding && !available;
      const changes =
        guiding && state.paused ? corrections(current, state) : [];
      draw(current, guiding ? null : click, changes, pick ? [pick] : []);
      guide.hidden = !guiding;
      if (guiding) {
        guide.replaceChildren(
          node(
            "p",
            !state.paused
              ? t("Pause the game to set up the board?")
              : !available
                ? t("Board disconnected")
                : changes.length
                  ? correctionText(changes)
                  : t("Board matches"),
            changes.length ? "corrections" : "",
          ),
        );
      }
    };
    refreshGuide();
    const editor = wrap("details", "", node("summary", t("Setup")));
    for (const group of ["KQRBNP", "kqrbnp"]) {
      const palette = node("div", "", "palette");
      for (const piece of group) {
        const choice = button(
          "",
          () => {
            if (fen.value !== current) return fail("Import the FEN first.");
            brush = piece;
            pick = null;
            guiding = false;
            render(true);
          },
          piece === brush ? "" : "quiet",
        );
        choice.append(figure(piece));
        choice.setAttribute(
          "aria-label",
          t(group[0] === "K" ? "White" : "Black") + " " + piece,
        );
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
        button("Clear board", () => edit("8/8/8/8/8/8/8/8 w - - 0 1", "K")),
        button("↺", () => edit(new Chess().fen(), " ")),
        button("Play", () => checked((next) => explore(next)), ""),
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
        parts[2] =
          [..."KQkq"].filter((p, i) => flags[i].checked).join("") || "-";
        edit(parts.join(" "));
      };
      castling.append(wrap("label", "row", checkbox, p));
      return checkbox;
    });
    editor.append(
      choose(
        "Side",
        [
          ["w", "White"],
          ["b", "Black"],
        ],
        parts[1],
        (v) => {
          parts[1] = v;
          parts[3] = "-";
          edit(parts.join(" "));
        },
      ),
      node("small", t("Castling")),
      castling,
      choose(
        "En passant",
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
    const flip = button("Flip", () => {
      reversed = !reversed;
      render(editor.open, fen.value);
    });
    const tools = row(
      button("Import", () => checked((next) => explore(next))),
      button("Copy FEN", async () => {
        fen.focus();
        fen.select();
        try {
          if (navigator.clipboard)
            await navigator.clipboard.writeText(fen.value);
          else if (!document.execCommand("copy")) throw Error("copy");
          notice("FEN copied");
        } catch {
          notice("Copy the selected FEN.");
        }
      }),
      button("PNG", () => checked((next, value) => diagram(value))),
      flip,
      button("Take back", () => {
        if (history.length) draft = history.pop();
        else if (!draft && game.undo())
          lastMove = game.history({ verbose: true }).at(-1);
        pick = null;
        guiding = false;
        render(editor.open);
      }),
    );
    const replace = (op) =>
      checked((next, value) => {
        if (value !== current) return fail("Import the FEN first.");
        if (next.isGameOver()) return fail("Game over");
        return sendPosition(value, op);
      });
    fen.readOnly = guiding;
    const controls = guiding
      ? [
          title("Guide placement"),
          guide,
          sensor,
          row(compare, flip, resume),
          fen,
          error,
        ]
      : [
          title("Analyse"),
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
          "Explore variations",
          () =>
            checked((_, value) =>
              value === current
                ? temporary(value)
                : fail("Import the FEN first."),
            ),
          "",
        ),
        button("Save as puzzle", () =>
          checked((_, value) => puzzleEditor({ fen: value })),
        ),
        button("Play from here", () => replace("position")),
        button("Analyse on device", () => replace("analyse")),
      ),
      button("Live", () => navigate("Play")),
    );
  }
  render();
}
let gameFolder = "games";
async function listFiles(folder, current, limit = Infinity) {
  const names = [];
  while (current() && names.length < limit) {
    const batch = await api(folder, undefined, {
      "X-Offset": String(names.length),
    });
    names.push(...batch);
    if (batch.length < 64) break;
  }
  return names.sort().reverse();
}

function backups() {
  const inputZip = input("ZIP");
  inputZip.type = "file";
  inputZip.accept = ".zip";
  const progress = node("p", "", "muted"),
    summary = node("div");
  const controller = new AbortController(),
    signal = controller.signal;
  const local = () => ({
    profiles: stored("profiles"),
    notes: stored("notes"),
    headers: stored("headers"),
  });
  const current = () => !signal.aborted && !state.guest && !state.online;
  const active = () => {
    if (!current()) throw Error("cancelled");
  };
  function option(label) {
    const box = input(label);
    box.type = "checkbox";
    return wrap("label", "row", box, t(label));
  }
  const includeConfig = option("Device settings and progress");
  const includeRoms = option("Personal ROMs");
  async function inventory(config, roms) {
    const paths = [];
    for (const folder of collections) {
      const names = await listFiles(folder, current);
      active();
      paths.push(...names.map((name) => folder + "/" + name));
    }
    for (const folder of ["config", "roms"]) {
      if (!(folder === "config" ? config : roms)) continue;
      active();
      const names = await api("personal", undefined, {
        "X-Collection": folder,
      });
      paths.push(...names.map((name) => folder + "/" + name));
    }
    return paths;
  }
  async function read(folder, name) {
    active();
    const response = !collections.includes(folder)
      ? await request(
          "record",
          undefined,
          {
            "X-Collection": folder,
            "X-Name": folder === "roms" ? romName(name) : name,
          },
          signal,
        )
      : await request("file", name, { "X-Collection": folder }, signal);
    const length = Number(response.headers.get("content-length"));
    if (!(length > 0 && length <= maxFile)) {
      await response.body.cancel();
      throw Error("size");
    }
    return new Uint8Array(await response.arrayBuffer());
  }
  function task(action) {
    return async () => {
      includeConfig.firstChild.disabled =
        includeRoms.firstChild.disabled = true;
      saveZip.disabled = inspect.disabled = inputZip.disabled = true;
      progress.textContent = "…";
      summary.replaceChildren();
      try {
        await action();
      } catch (error) {
        if (!signal.aborted) {
          console.warn(error);
          progress.textContent = t("Invalid file or request");
        }
      } finally {
        includeConfig.firstChild.disabled =
          includeRoms.firstChild.disabled = false;
        saveZip.disabled = inputZip.disabled = false;
        inspect.disabled = !inputZip.files.length;
      }
    };
  }
  const saveZip = button(
    "Download ZIP",
    task(async () => {
      const archive = await import("./roms.js");
      const paths = await inventory(
        includeConfig.firstChild.checked,
        includeRoms.firstChild.checked,
      );
      let count = 0;
      const data = await createBackup(
        archive,
        paths,
        local(),
        async (folder, name) => {
          progress.textContent = ++count + " / " + paths.length + " · " + name;
          try {
            return await read(folder, name);
          } catch (error) {
            summary.append(node("p", folder + "/" + name));
            throw error;
          }
        },
      );
      active();
      download(
        "FemtoChess-" + new Date().toISOString().slice(0, 10) + ".zip",
        data,
        "application/zip",
      );
      progress.textContent =
        t("Files") +
        " " +
        paths.length +
        " · " +
        Math.ceil(data.length / 1024) +
        " KiB";
    }),
    "",
  );
  const inspect = button(
    "Preview",
    task(async () => {
      const archive = await import("./roms.js");
      const preview = await previewBackup(
        archive,
        inputZip.files[0],
        inventory,
        read,
        async () => (await (await fetch("/roms.json", { signal })).json()).roms,
      );
      active();
      const { meta, files } = preview,
        additions = files.filter((f) => f.state === "new");
      const matching = files.filter((f) => f.state === "same"),
        conflicts = files.filter((f) => f.state === "conflict");
      const profileNames = Object.keys(meta.profiles);
      const profiles = stored("profiles");
      const newProfiles = profileNames.filter(
        (name) => !Object.hasOwn(profiles, name),
      );
      progress.textContent = [
        t("New files") + " " + additions.length,
        t("Identical") + " " + matching.length,
        t("Conflicts") + " " + conflicts.length,
        t("Profiles") + " " + newProfiles.length + " / " + profileNames.length,
      ].join(" · ");
      const details = wrap("details", "", node("summary", t("Contents")));
      for (const file of files)
        details.append(
          node(
            "p",
            { new: "+ ", same: "= ", conflict: "× " }[file.state] + file.path,
          ),
        );
      for (const name of profileNames)
        details.append(
          node(
            "p",
            (newProfiles.includes(name) ? "+ " : "× ") +
              t("Profiles") +
              " · " +
              name,
          ),
        );
      const extras = [];
      const choices = new Map();
      for (const [folder, label] of [
        ["config", "Device settings and progress"],
        ["roms", "Personal ROMs"],
      ]) {
        const count = additions.filter((f) => f.folder === folder).length;
        if (count) {
          const labelBox = option(label);
          labelBox.append(" (" + count + ")");
          choices.set(folder, labelBox.firstChild);
          extras.push(labelBox);
        }
      }
      if (extras.length)
        extras.unshift(
          node("small", t("Select optional files while the board is idle.")),
        );
      const restore = button(
        "Restore",
        task(async () => {
          const accepted = [...matching],
            failed = [];
          const selected = additions.filter(
            (f) =>
              collections.includes(f.folder) || choices.get(f.folder)?.checked,
          );
          // Install ROMs before game preferences which can select one of them.
          selected.sort(
            (a, b) =>
              Number(a.folder === "config") - Number(b.folder === "config"),
          );
          for (const [i, file] of selected.entries()) {
            active();
            progress.textContent =
              i + 1 + " / " + selected.length + " · " + file.name;
            try {
              if (!collections.includes(file.folder)) {
                const rom = file.folder === "roms";
                const response = await request(
                  rom ? "rom" : "record",
                  file.data,
                  {
                    "X-Name": rom ? romName(file.name) : file.name,
                  },
                  signal,
                );
                if ((await response.json()) !== true) throw Error("restore");
                if (rom) collection = null;
                accepted.push(file);
                continue;
              }
              const header = hex(new TextEncoder().encode(file.name));
              const response = await request(
                file.folder,
                file.data,
                { "X-Restore-Name": header },
                signal,
              );
              if ((await response.json()).name !== file.name)
                throw Error("name");
              accepted.push(file);
            } catch (error) {
              active();
              failed.push(file.path);
            }
          }
          active();
          const merged = mergedData(meta, accepted, local());
          for (const [key, value] of Object.entries(merged)) save(key, value);
          progress.textContent =
            t("Restored") +
            " " +
            (accepted.length - matching.length) +
            " / " +
            selected.length +
            " · " +
            t("Profiles") +
            " " +
            newProfiles.length;
          if (failed.length)
            summary.append(
              node("p", t("Not restored")),
              ...failed.map((path) => node("p", path)),
            );
          if (current() && (tab === "Games" || tab === "Settings"))
            await navigate(tab);
        }),
        "",
      );
      summary.append(
        details,
        ...extras,
        node("p", t("Existing files and browser edits are kept.")),
        restore,
      );
      const update = () => {
        restore.disabled =
          !matching.length &&
          !newProfiles.length &&
          !additions.some(
            (f) =>
              collections.includes(f.folder) || choices.get(f.folder)?.checked,
          );
      };
      for (const box of choices.values()) box.onchange = update;
      update();
    }),
  );
  inspect.disabled = true;
  inputZip.onchange = () => {
    inspect.disabled = !inputZip.files.length;
    summary.replaceChildren();
    progress.textContent = "";
  };
  modal(
    title("Backup"),
    node("p", t("Games, repertoires, profiles, tags and header edits.")),
    node("small", "ZIP ≤ 64 MiB · 2 048 PGN · 16 MiB / PGN"),
    wrap(
      "details",
      "",
      node("summary", t("Include in ZIP")),
      includeConfig,
      includeRoms,
      node(
        "small",
        t("Keep this unencrypted ZIP private. Use a trusted network."),
      ),
    ),
    row(saveZip),
    node("h3", t("Restore")),
    inputZip,
    row(inspect),
    progress,
    summary,
  );
  $("modal").addEventListener("close", () => controller.abort(), {
    once: true,
  });
}

let leaveEditor;
window.addEventListener("beforeunload", (event) => {
  if (leaveEditor?.dirty()) event.preventDefault();
});

function studyError(error) {
  if (
    [
      "Repertoire limit exceeded",
      "Unsupported starting position",
      "Invalid comment",
      "Play a move first",
      "Duplicate variation",
    ].includes(error.message)
  )
    return notice(error.message);
  notice("Invalid file or request");
}

async function editStudy(name = "", index = 0) {
  const origin = page.firstChild;
  const { sha256 } = await import("./hash.min.js");
  const encode = (text) => new TextEncoder().encode(text);
  let digest, chapters;
  try {
    if (name) {
      const response = await request("file", name, {
        "X-Collection": "repertoires",
      });
      if (Number(response.headers.get("content-length")) >= 2 * 1024 * 1024)
        throw Error("Repertoire limit exceeded");
      const data = new Uint8Array(await response.arrayBuffer());
      digest = hex(sha256(data));
      chapters = readStudy(
        new TextDecoder("utf-8", { fatal: true }).decode(data),
      );
    } else {
      const event = prompt(t("New repertoire"))?.trim();
      if (!event) return;
      chapters = [chapter(event)];
    }
  } catch (error) {
    return studyError(error);
  }
  if (
    tab !== "Games" ||
    origin !== page.firstChild ||
    !state ||
    state.guest ||
    state.online
  )
    return;
  const previous = reversed;
  let side =
    chapters[index].headers.Orientation?.toLowerCase() === "black"
      ? "black"
      : "white";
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
  reversed = side === "black";
  tab = "Editor";
  page.hidden = true;
  $("workspace").hidden = false;
  $("topSide").hidden = $("bottomSide").hidden = true;
  const editor = (leaveEditor = {
    dirty: () => dirty,
    exit: (force) => {
      if (!force && (pending || (dirty && !confirm(t("Discard changes?")))))
        return false;
      reversed = previous;
      leaveEditor = null;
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
    const choices = game
      .moves({ square: from, verbose: true })
      .filter((m) => m.to === square);
    if (!choices.length) {
      draw(current.fen, click);
      return notice("Try again");
    }
    const promotion =
      choices.length > 1 ? prompt("Q R B N", "Q")?.toLowerCase() : undefined;
    const move = choices.find((m) => m.promotion === promotion);
    if (!move) return;
    const known = current.children.find((child) => child.lan === move.lan);
    if (known) return show(known);
    if (summary.moves >= 20000) return notice("Repertoire limit exceeded");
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
    if (edit && !confirm(t("Update this repertoire?"))) return;
    const stem = chapters[0].headers.Event || name || "repertoire";
    pending = true;
    render();
    try {
      if (edit && !(await act("editOpening")))
        return notice("Wait until the board is idle");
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
      notice("Changes saved");
    } catch (error) {
      notice(
        edit && error.message === "409"
          ? "Could not update. Reload or save a copy."
          : "Invalid file or request",
      );
    } finally {
      pending = false;
      if (leaveEditor === editor) render();
    }
  }
  async function train() {
    try {
      writeStudy(chapters, side);
    } catch (error) {
      return studyError(error);
    }
    if (!confirm(t("Start training on the board?"))) return;
    pending = true;
    render();
    try {
      await act("trainOpening", name, {
        digest,
        side,
        confirmed: true,
        paused: state.paused,
      });
      if (leaveEditor !== editor) return;
      notice("Follow the board display");
    } catch {
      notice("Check the board is idle and reload the repertoire");
    } finally {
      pending = false;
      if (leaveEditor === editor) render();
    }
  }
  function render() {
    const entry = chapters[index];
    const parent = current.parent;
    const path = [];
    for (let n = current; n.parent && path.length < 48; n = n.parent)
      path.unshift(n);
    const line = wrap(
      "div",
      "row repertoire-path",
      button("|◀", () => show(entry.root)),
      ...path.map((n) =>
        button(
          n.label,
          () => show(n),
          n === current ? "quiet active" : "quiet",
        ),
      ),
    );
    const note = node("textarea");
    note.rows = 2;
    note.placeholder = t("Comment");
    note.setAttribute("aria-label", t("Comment"));
    note.value = current.comment;
    const saveButton = button("Save", () => persist(false), "");
    const start = button("Physical board", train);
    const filename = node("small", name || entry.headers.Event, "muted");
    const update = () => {
      saveButton.disabled = !dirty;
      start.disabled = dirty || !summary.ready;
      filename.textContent =
        (dirty ? "● " : "") + (name || entry.headers.Event);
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
      ...(name ? [button("Save a copy", () => persist(true))] : []),
      button("Back", () => navigate("Games")),
    );
    const options = row(
      choose(
        "Side",
        [
          ["white", "White"],
          ["black", "Black"],
        ],
        side,
        (value) => {
          side = value;
          reversed = side === "black";
          change();
          show(current);
        },
      ),
      button("Flip", () => {
        reversed = !reversed;
        show(current);
      }),
    );
    if (chapters.length > 1) {
      const select = node("select");
      select.setAttribute("aria-label", t("Chapter"));
      chapters.forEach((c, i) =>
        select.add(
          new Option(
            i + 1 + " · " + (c.headers.Event || "?"),
            i,
            false,
            i === index,
          ),
        ),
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
          button("Make main line", () => {
            parent.children.splice(parent.children.indexOf(current), 1);
            parent.children.unshift(current);
            change();
            show(current);
          }),
        );
      actions.append(
        button("Delete", () => {
          if (!confirm(t("Delete this move and its continuations?"))) return;
          parent.children.splice(parent.children.indexOf(current), 1);
          change();
          show(parent);
        }),
      );
    }
    const { gaps } = summary;
    const gap = button(t("Missing replies") + " · " + gaps.length, () => {
      const next =
        gaps[(gaps.findIndex((g) => g.at === current) + 1) % gaps.length];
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
      t(current.fen.split(" ")[1] === "w" ? "White" : "Black") +
        " · " +
        t("Play a move to add a branch"),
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

function lichessImporter() {
  const link = node("input");
  link.placeholder = "https://lichess.org/…";
  link.type = "url";
  link.autocomplete = "off";
  link.spellcheck = false;
  const dialog = $("modal"),
    preview = node("div"),
    message = node("small");
  message.setAttribute("role", "status");
  const destination = choose(
    "Destination",
    [
      ["games", "Games"],
      ["repertoires", "Repertoire"],
    ],
    gameFolder,
    () => {
      message.textContent = "";
      render();
    },
  );
  const target = destination.lastChild;
  const load = button("Preview", start);
  const save = button("Import", upload, "");
  const summary = node("small");
  const actions = row(save, summary);
  const all = input("All");
  all.type = "checkbox";
  let source,
    entries = [],
    controller,
    busy = false;
  const visible = () =>
    dialog.open &&
    sheet.contains(link) &&
    state &&
    !state.online &&
    !state.guest;
  const eligible = (item) =>
    !item.problem && !(target.value === "repertoires" && item.custom);
  const selected = () =>
    entries.filter((item) => eligible(item) && item.checked);

  function update() {
    const count = selected().length;
    const available = entries.filter(eligible).length;
    summary.textContent = count + " / " + entries.length;
    all.disabled = busy || !available;
    all.checked = available > 0 && count === available;
    all.indeterminate = count > 0 && count < available;
    save.disabled = busy || !count;
    load.disabled = busy || !link.value.trim();
    target.disabled = busy;
    link.disabled = busy;
    actions.hidden = destination.hidden = !entries.length;
  }
  function render() {
    update();
    preview.replaceChildren();
    if (!entries.length) return;
    preview.append(
      wrap("label", "row", all, t("All")),
      paged(entries, (items) => {
        const list = node("div", "", "update-list");
        for (const item of items) {
          const check = node("input");
          check.type = "checkbox";
          check.checked = eligible(item) && item.checked;
          check.disabled = busy || !eligible(item);
          check.onchange = () => {
            item.checked = check.checked;
            update();
          };
          const detail = item.problem
            ? t(item.problem)
            : eligible(item)
              ? item.moves
              : t("Games only");
          list.append(
            wrap(
              "label",
              "",
              check,
              wrap(
                "span",
                "",
                item.title || t("Chapter") + " " + (entries.indexOf(item) + 1),
                node("small", detail),
              ),
            ),
          );
        }
        return list;
      }),
    );
  }
  all.onchange = () => {
    for (const item of entries) if (eligible(item)) item.checked = all.checked;
    render();
  };
  link.oninput = () => {
    entries = [];
    message.textContent = "";
    render();
  };
  async function start() {
    if (busy) return;
    entries = [];
    busy = true;
    render();
    message.textContent = "…";
    controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 45000);
    try {
      source = lichessSource(link.value);
      entries = await fetchLichess(source, controller.signal);
      for (const item of entries) item.checked = !item.problem;
      message.textContent = "";
    } catch (e) {
      message.textContent = t(
        e instanceof TypeError || controller.signal.aborted
          ? "Cannot reach Lichess"
          : e.message,
      );
    } finally {
      clearTimeout(timeout);
      busy = false;
      if (visible()) render();
    }
  }
  async function upload() {
    if (busy || !visible() || !selected().length) return;
    const folder = target.value;
    const text = selected()
      .map((item) => item.raw)
      .join("\n\n");
    if (folder === "repertoires") {
      try {
        readStudy(text);
      } catch {
        message.textContent = t("Cannot use as repertoire. Try Games.");
        return;
      }
    }
    busy = true;
    render();
    message.textContent = "…";
    try {
      const response = await request(
        folder,
        text,
        { "X-Name": source.name },
        controller.signal,
      );
      await response.json();
    } catch {
      busy = false;
      if (visible()) {
        message.textContent = t("Invalid file or request");
        render();
      }
      return;
    }
    if (!visible()) return;
    gameFolder = folder;
    dialog.close();
    notice("Changes saved");
    await navigate("Games");
  }
  modal(
    title("Lichess"),
    wrap("label", "", t("Public game, study or chapter link"), link),
    row(load, message),
    destination,
    actions,
    preview,
  );
  dialog.addEventListener("close", () => controller?.abort(), { once: true });
  render();
  link.focus();
}

function importer() {
  const files = input("PGN");
  files.type = "file";
  files.accept = ".pgn";
  files.multiple = true;
  const pasted = node("textarea");
  pasted.placeholder = "PGN";
  pasted.rows = 5;
  const destination = choose(
    "Import",
    [
      ["games", "Games"],
      ["repertoires", "Repertoire"],
    ],
    tab === "Train" ? "games" : gameFolder,
  );
  modal(
    title("Import"),
    files,
    pasted,
    destination,
    row(
      button(
        "Import",
        async () => {
          const items = [...files.files];
          if (pasted.value) items.push(new File([pasted.value], "game.pgn"));
          if (!items.length) throw Error("PGN");
          for (const file of items)
            await api(destination.lastChild.value, file, {
              "X-Name":
                file.name
                  .replace(/\.pgn$/i, "")
                  .replace(/[^a-zA-Z0-9_-]/g, "_")
                  .slice(0, 80) || "game",
            });
          gameFolder = destination.lastChild.value;
          $("modal").close();
          notice("Changes saved");
          await navigate("Games");
        },
        "",
      ),
    ),
  );
}
// Keep original PGN (including variations, NAGs and comments) until a plain
// main line is explicitly requested. Local header edits never replace the SD file.
function gameText(item, plain = false) {
  let raw = item.raw;
  for (const [key, value] of Object.entries(item.edits)) {
    if (!tags.includes(key)) continue;
    const tag = "[" + key + ' "' + value.replace(/["\\\r\n]/g, " ") + '"]';
    const match = new RegExp("^\\[" + key + "\\s+.*\\]", "m");
    raw = match.test(raw) ? raw.replace(match, () => tag) : tag + "\n" + raw;
  }
  if (!plain || item.unknown) return raw;
  const game = new Chess();
  game.loadPgn(parserText(raw));
  game.removeComments();
  return game.pgn();
}
// Collections are shared by this browser. Each player keeps an independent
// session snapshot, so editing a puzzle cannot change an attempt in progress.
function puzzleLibrary() {
  const data = stored("puzzles");
  if (!Array.isArray(data)) return [];
  return data.slice(0, maxPuzzles).flatMap((entry) => {
    try {
      if (
        typeof entry.name !== "string" ||
        !entry.name.trim() ||
        entry.name.length > 40
      )
        return [];
      return [
        {
          ...puzzle(entry.fen, entry.line.join(" "), entry.goal),
          name: entry.name,
        },
      ];
    } catch {
      return [];
    }
  });
}

function puzzleEditor(initial, index = -1, after) {
  const items = puzzleLibrary();
  if (index < 0 && items.length >= maxPuzzles)
    return notice("Exercise limit reached");
  const name = input("Collection", initial.name || t("My puzzles"));
  name.maxLength = 40;
  const list = node("datalist");
  list.id = "collectionNames";
  for (const value of new Set(items.map((i) => i.name)))
    list.append(new Option(value, value));
  name.setAttribute("list", list.id);
  const position = input("FEN", initial.fen);
  position.maxLength = 128;
  const solution = input(
    "Solution",
    initial.notation?.join(" ") || initial.san || "",
  );
  solution.maxLength = 256;
  const goal = choose(
    "Goal",
    goals.map((v) => [v, v]),
    initial.goal || goals[0],
  );
  const error = node("p", "", "corrections");
  error.setAttribute("role", "alert");
  const confirmSave = button(
    "Save",
    async () => {
      error.textContent = "";
      if (!name.value.trim()) return name.focus();
      const fen = position.value.trim().replace(/\s+/g, " ");
      confirmSave.disabled = true;
      try {
        if (!(await act("validatePosition", fen))) {
          error.textContent = t("Invalid position");
          return;
        }
        if (
          !position.isConnected ||
          !$("modal").open ||
          position.value.trim().replace(/\s+/g, " ") !== fen
        )
          return;
        let item;
        try {
          item = puzzle(fen, solution.value, goal.lastChild.value);
        } catch {
          error.textContent = t("Invalid solution");
          return;
        }
        item.name = name.value.trim();
        if (
          items.some(
            (m, i) => i !== index && m.name === item.name && m.key === item.key,
          )
        ) {
          error.textContent = t("Already in collection");
          return;
        }
        items[index < 0 ? items.length : index] = item;
        save("puzzles", items);
        $("modal").close();
        notice("Changes saved");
        after?.(item.name);
      } finally {
        confirmSave.disabled = false;
      }
    },
    "",
  );
  modal(
    title(index < 0 ? "New puzzle" : "Edit"),
    wrap("label", "", t("Collection"), name, list),
    wrap("label", "", "FEN", position),
    goal,
    wrap("label", "", t("Solution"), solution),
    node(
      "small",
      t("Enter both sides, ending on your move. Up to 15 half-moves.") +
        " 1. e4 e5 2. Nf3 · c7c8r",
    ),
    error,
    confirmSave,
  );
}

function sessionControls(player, back) {
  const storage = "puzzleSession." + player;
  const pending = restoreSession(stored(storage));
  const box = row();
  function checkpoint(session) {
    save(storage, session.queue.length ? session : null);
  }
  function launch(session) {
    session.due = 0;
    checkpoint(session);
    playExercises(
      session,
      player,
      stored("practice." + player),
      back,
      checkpoint,
    );
  }
  if (pending) {
    const scheduled = pending.due > 0;
    box.append(
      node(
        "small",
        [
          scheduled
            ? new Date(pending.due).toLocaleString(locale)
            : t("Resume session"),
          pending.queue.length + " / " + pending.total,
        ].join(" · "),
      ),
      button(
        scheduled ? "Start session" : "Resume session",
        () => launch(pending),
        "",
      ),
      button("Discard", () => {
        if (!confirm(t("Discard session?"))) return;
        save(storage, null);
        back();
      }),
    );
  }
  function start(session) {
    if (!session) return notice("No exercises");
    if (pending && !confirm(t("Replace the saved session?"))) return;
    if (session.due) {
      checkpoint(session);
      notice("Changes saved");
      back();
    } else launch(session);
  }
  return { box, start };
}

function collectionsPage(player, selected = "") {
  tab = "Puzzles";
  refreshGuide = null;
  page.hidden = false;
  $("workspace").hidden = true;
  panel.replaceChildren();
  const items = puzzleLibrary(),
    names = [...new Set(items.map((item) => item.name))];
  if (!names.includes(selected)) selected = "";
  const history = stored("practice." + player);
  const back = () => collectionsPage(player, selected);
  const { box, start } = sessionControls(player, back);
  const collection = choose(
    "Collection",
    [["", "Endgames"], ...names.map((n) => [n, n])],
    selected,
    (v) => collectionsPage(player, v),
  );
  const size = choose(
    "Session length",
    [1, 3, 5, 10, 20].map((n) => [n, String(n)]),
    5,
  );
  const when = input("Scheduled start");
  when.type = "datetime-local";
  const list = selected ? items.filter((i) => i.name === selected) : endgames;
  const cards = node("div");
  function edit(item) {
    puzzleEditor(item, items.indexOf(item), (name) =>
      collectionsPage(player, name),
    );
  }
  function render(goal = "") {
    const subset = list.filter((item) => !goal || item.goal === goal);
    function begin(repeat, due = 0) {
      start(
        newSession(subset, history, Number(size.lastChild.value), repeat, due),
      );
    }
    const schedule = button("Schedule", () => {
      const due = new Date(when.value).getTime();
      if (!Number.isFinite(due) || due <= Date.now())
        return notice("Choose a future time");
      begin(false, due);
    });
    const retry = button("Repeat missed", () => begin(true));
    retry.disabled = !subset.some((i) => history[i.key]?.missed);
    cards.replaceChildren(
      row(
        size,
        button("Start session", () => begin(false), ""),
        retry,
      ),
      row(wrap("label", "", t("Scheduled start"), when), schedule),
    );
    if (!subset.length) return cards.append(node("p", t("No exercises")));
    cards.append(
      paged(subset, (rows) =>
        wrap(
          "div",
          "grid",
          ...rows.map((item) => {
            const score = history[item.key];
            const preview = node("div", "", "mini-board");
            preview.setAttribute("role", "img");
            preview.setAttribute("aria-label", item.fen);
            draw(item.fen, null, null, [], preview);
            const card = wrap(
              "article",
              "puzzle-card",
              preview,
              node(
                "strong",
                t(item.goal) +
                  " · " +
                  t(item.fen.split(" ")[1] === "w" ? "White" : "Black"),
              ),
              node(
                "small",
                score
                  ? t(score.missed ? "To review" : "Solved") +
                      " · " +
                      score.correct +
                      " / " +
                      score.tries
                  : "",
              ),
              row(
                button(
                  "Train",
                  () => start(newSession([item], history, 1)),
                  "",
                ),
                button(selected ? "Edit" : "Save a copy", () => edit(item)),
              ),
            );
            if (selected)
              card.lastChild.append(
                button("Delete", () => {
                  if (!confirm(t("Delete puzzle?"))) return;
                  save(
                    "puzzles",
                    items.filter((i) => i !== item),
                  );
                  back();
                }),
              );
            return card;
          }),
        ),
      ),
    );
  }
  page.replaceChildren(
    title("Puzzle collections"),
    row(
      button("Back", () => navigate("Train")),
      node(
        "small",
        (player === "Player" || player === "Guest" ? t(player) : player) +
          " · " +
          t("This browser"),
      ),
    ),
    box,
    row(
      collection,
      choose("Goal", [["", "All"], ...goals.map((v) => [v, v])], "", render),
      button("New puzzle", () => edit({ name: selected, fen: state.fen })),
    ),
    cards,
  );
  render();
}

// A session repeats mistakes at the end of the queue. An exercise gets
// a single grade, even if the player tries several moves before solving it.
function playExercises(session, player, history, back, checkpoint) {
  const { queue } = session;
  tab = "Practice";
  page.hidden = true;
  $("workspace").hidden = false;
  $("topSide").hidden = $("bottomSide").hidden = true;
  const displayName =
    player === "Player" || player === "Guest" ? t(player) : player;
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
      } catch {
        notice("Could not save progress");
      }
      if (!done) {
        if (right) {
          position = currentPuzzle(session);
          fen = position.fen();
          message.textContent =
            t("Reply") + " · " + item.notation[session.ply - 1];
        } else message.textContent = t("Try again");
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
        (right ? t("Correct") : t("Show solution")) +
        " · " +
        item.notation.join(" ");
      const score = history[item.key];
      status.textContent =
        displayName +
        (score
          ? " · " +
            score.correct +
            " / " +
            score.tries +
            (score.missed ? " · " + t("To review") : "")
          : "");
      buttons.replaceChildren(
        ...(queue.length ? [button("Next", show, "")] : []),
        button("Back", back),
      );
      sensor.textContent = physical
        ? t("Restore the board before resuming play.")
        : "";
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
      const choices = position
        .moves({ square: from, verbose: true })
        .filter((m) => m.to === sq);
      const promotion =
        choices.length > 1 ? prompt("Q R B N", "Q")?.toLowerCase() : undefined;
      const selected = choices.find((m) => m.promotion === promotion);
      if (selected) submit(selected.lan);
      else {
        draw(fen, click);
        if (from !== sq) message.textContent = t("Try again");
      }
    }
    const connect = button("Physical board", async () => {
      if (!state.paused && !confirm(t("Pause the game to set up the board?")))
        return;
      connect.disabled = true;
      try {
        await act("practice", undefined, {
          paused: state.paused,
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
    const check = button("Check move", () => {
      if (
        !physical ||
        !armed ||
        !state.paused ||
        !state.connected ||
        !state.practiceReady
      )
        return;
      const moves = boardMoves(fen, state);
      if (moves.length === 1) return submit(moves[0]);
      if (moves.length > 1) {
        // An occupancy sensor cannot identify the promotion piece or always
        // distinguish captures. Offer exactly the moves matching the sensors.
        const snapshot = JSON.stringify(moves);
        modal(
          title("Check move"),
          row(
            ...moves.map((uci) =>
              button(notation(fen, [uci]), () => {
                $("modal").close();
                if (
                  !check.isConnected ||
                  check.disabled ||
                  !armed ||
                  !state.practiceReady ||
                  !state.paused ||
                  !state.connected ||
                  JSON.stringify(boardMoves(fen, state)) !== snapshot
                )
                  return notice("Try again");
                submit(uci);
              }),
            ),
          ),
        );
      } else message.textContent = t("Try again");
    });
    const onScreen = button("On screen", () => {
      physical = false;
      armed = false;
      last = null;
      sensor.textContent = "";
      draw(fen, click);
      refresh();
    });
    const buttons = row(
      button("Show solution", () => submit(null)),
      onScreen,
      connect,
      check,
      button("Back", back),
    );
    function refresh() {
      if (finished) return;
      const snapshot = JSON.stringify([
        state.actual,
        state.occupied,
        state.paused,
        state.connected,
        state.practiceReady,
        physical,
      ]);
      if (last === snapshot) return;
      last = snapshot;
      const available = state.connected && (state.actual || state.occupied);
      if (physical && (!available || !state.practiceReady || !state.paused))
        armed = false;
      onScreen.hidden = !physical;
      connect.hidden = !!physical || !available || !state.practiceReady;
      check.hidden = !physical;
      check.disabled = true;
      if (!physical) return;
      if (!state.paused || !available || !state.practiceReady) {
        sensor.textContent = t(
          !available ? "Board disconnected" : "Wait until the board is idle",
        );
        return;
      }
      const changes = corrections(fen, state);
      if (!changes.length) armed = true;
      check.disabled = !armed || !changes.length;
      sensor.textContent =
        (state.occupied
          ? t("Occupancy only. Check each piece and colour.") + " "
          : "") +
        (armed ? t("Play your move, then check it.") : correctionText(changes));
      if (!pick) draw(fen, click, armed ? null : changes);
    }
    refreshGuide = refresh;
    panel.replaceChildren(
      node(
        "small",
        [
          displayName,
          t("Train"),
          item.goal && t(item.goal),
          session.total &&
            session.total - queue.length + 1 + " / " + session.total,
        ]
          .filter(Boolean)
          .join(" · "),
      ),
      title(position.turn() === "w" ? "White" : "Black"),
      message,
      status,
      sensor,
      buttons,
    );
    if (session.ply)
      message.textContent = t("Reply") + " · " + item.notation[session.ply - 1];
    draw(fen, click);
    refresh();
  }
  show();
}

function trainingTools(refresh, collect) {
  const saved = stored("trainees");
  const names = new Set(["Player", "Guest"]);
  if (Array.isArray(saved.names))
    for (const name of saved.names.slice(0, 16))
      if (typeof name === "string" && name.length <= 32) names.add(name);
  const player = node("select");
  function option(name) {
    player.add(
      new Option(name === "Player" || name === "Guest" ? t(name) : name, name),
    );
  }
  names.forEach(option);
  if (names.has(saved.current)) player.value = saved.current;
  let history;
  const sessions = node("div");
  function sessionMenu() {
    sessions.replaceChildren(
      sessionControls(player.value, () => navigate("Train")).box,
    );
  }
  sessionMenu();
  function select() {
    sessionMenu();
    history = stored("practice." + player.value);
    refresh();
    save("trainees", { names: [...names], current: player.value });
  }
  player.onchange = () => run(select);
  history = stored("practice." + player.value);
  const add = button("New player", () => {
    if (names.size >= 16) return notice("Player limit reached");
    const name = prompt(t("Player"))?.trim();
    if (!name || name.length > 32) return;
    if (!names.has(name)) {
      names.add(name);
      option(name);
    }
    player.value = name;
    select();
  });
  const start = button("Start", () => begin(false), "");
  const repeat = button("Repeat missed", () => begin(true));
  start.disabled = repeat.disabled = true;
  const summary = node("small");
  const controls = wrap(
    "div",
    "",
    row(
      wrap("label", "", t("Player"), player),
      add,
      button("Puzzle collections", () => collectionsPage(player.value)),
    ),
    sessions,
    row(start, repeat),
    summary,
  );
  async function begin(onlyMissed) {
    const items = await collect();
    if (!items) return;
    const queue = practiceOrder(items, history, onlyMissed);
    if (!queue.length) return notice("No exercises");
    play(queue);
  }
  function play(queue) {
    const items = queue.map((item) => ({
      ...item,
      line: [item.answer],
      notation: [item.san],
    }));
    playExercises(
      { queue: items, ply: 0, missed: false },
      player.value,
      history,
      () => navigate("Train"),
    );
  }
  return {
    controls,
    update(items, busy) {
      const solved = items.filter(
        (i) => history[i.key]?.missed === false,
      ).length;
      const missed = items.filter((i) => history[i.key]?.missed).length;
      summary.textContent =
        t("Solved") +
        " " +
        solved +
        " / " +
        items.length +
        " · " +
        t("To review") +
        " " +
        missed +
        " · " +
        t("This browser");
      start.disabled = repeat.disabled = busy;
    },
    card(item) {
      const score = history[item.key];
      const fields = item.fen.split(" ");
      const side = t(fields[1] === "w" ? "White" : "Black");
      return wrap(
        "article",
        "",
        node(
          "small",
          item.player +
            " · " +
            side +
            " · " +
            fields[5] +
            (fields[1] === "w" ? "." : "…"),
        ),
        ...(score
          ? [
              node(
                "p",
                t(score.missed ? "To review" : "Solved") +
                  " · " +
                  score.correct +
                  " / " +
                  score.tries,
              ),
            ]
          : []),
        row(
          button("Train", () => play([item]), ""),
          button("Save as puzzle", () => puzzleEditor(item)),
        ),
      );
    },
  };
}
// Charts run in the browser. The board returns only its bounded rating histories.
function ratingPlot(values, caption) {
  const box = node("div", "", "rating-plot");
  if (!values.length) return box;
  const canvas = node("canvas");
  canvas.width = 760;
  canvas.height = 120;
  canvas.setAttribute("role", "img");
  canvas.setAttribute("aria-label", values.join(", "));
  const ctx = canvas.getContext("2d");
  const low = Math.min(...values),
    high = Math.max(...values),
    delta = values.at(-1) - values[0];
  ctx.strokeStyle = getComputedStyle(document.documentElement).getPropertyValue(
    "--accent",
  );
  ctx.lineWidth = 4;
  values.forEach((value, i) => {
    const x = 10 + (i * 740) / (values.length - 1 || 1),
      y = high === low ? 60 : 110 - (100 * (value - low)) / (high - low);
    ctx.lineTo(x, y);
  });
  ctx.stroke();
  if (values.length > 1) box.append(canvas);
  const change =
    values.length > 1 ? " (" + (delta > 0 ? "+" : "") + delta + ")" : "";
  box.prepend(
    row(node("small", caption), node("strong", values.at(-1) + change)),
  );
  return box;
}

function deviceProgress(data) {
  const box = wrap(
    "details",
    "",
    node("summary", t("On device") + " · " + t("Rating")),
  );
  box.append(node("small", t("Rated games") + " " + data.games));
  if (data.elo)
    box.append(
      ratingPlot(
        data.history.length ? data.history : [data.elo],
        "Elo" + (data.provisional ? " · " + t("Provisional") : ""),
      ),
    );
  const p = data.puzzles;
  if (p) {
    box.append(
      node("h4", t("Puzzles")),
      node(
        "small",
        [
          t("Solved") + " " + p.solved,
          t("Failed") + " " + p.failed,
          t("Streak") + " " + p.streak,
        ].join(" · "),
      ),
    );
    if (p.solved + p.failed)
      box.append(
        ratingPlot(p.history.length ? p.history : [p.elo], t("Rating")),
      );
  }
  return box;
}

function paged(items, render) {
  const box = node("div");
  function show(start) {
    box.replaceChildren(render(items.slice(start, start + 20)));
    if (items.length > 20) {
      const nav = row();
      if (start) nav.append(button("Back", () => show(start - 20)));
      nav.append(
        node(
          "small",
          start +
            1 +
            "–" +
            Math.min(start + 20, items.length) +
            " / " +
            items.length,
        ),
      );
      if (start + 20 < items.length)
        nav.append(button("Next", () => show(start + 20)));
      box.append(nav);
    }
  }
  show(0);
  return box;
}

function standings(label, groups) {
  return paged([...groups], (rows) => {
    const table = node("table");
    table.append(
      wrap(
        "tr",
        "",
        ...[t(label), "+", "=", "−", "*"].map((c) => node("th", c)),
      ),
    );
    for (const [name, counts] of rows)
      table.append(
        wrap("tr", "", ...[name, ...counts].map((c) => node("td", c))),
      );
    return table;
  });
}

function playerStats(players, device) {
  const displayName = (name) =>
    ["Player", "Guest"].includes(name) ? t(name) : name;
  const box = node("div", "", "stats");
  if (device) box.append(deviceProgress(device));
  if (!players.size) {
    box.append(node("p", t("No games")));
    return box;
  }
  const who = node("select");
  for (const name of players.keys())
    who.add(new Option(displayName(name), name));
  if (players.has("Player")) who.value = "Player";
  const report = node("div");
  let filter = "All";
  who.onchange = refresh;
  box.append(
    row(
      wrap("label", "", t("Player"), who),
      choose(
        "Assistance",
        ["All", "Unassisted", "Assisted", "Unknown"].map((key) => [key, key]),
        filter,
        (v) => {
          filter = v;
          refresh();
        },
      ),
    ),
    report,
  );
  const others = node("details");
  box.append(others);
  function refresh() {
    const scores = [];
    for (const [name, records] of players) {
      const included =
        filter === "All" ? records : records.filter((r) => r.aids === filter);
      if (included.length)
        scores.push([displayName(name), scorecard(included)]);
    }
    others.replaceChildren(
      node("summary", t("Players")),
      standings("Players", scores),
    );
    others.hidden = !scores.length;
    const { games, undated, annotated, errors, history } = summarize(
      players.get(who.value),
      filter,
    );
    report.replaceChildren();
    if (!games.length) return report.append(node("p", t("No games")));
    const sides = totals(games, (r) => t(r.side));
    sides.set(t("All"), scorecard(games));
    const section = (key, content) =>
      wrap("details", "", node("summary", t(key)), content);
    report.append(
      node("small", t("Wins / draws / losses") + " · * " + t("Unfinished")),
      standings("Side", sides),
      node(
        "small",
        t("Games") +
          " " +
          games.length +
          " · " +
          t("Unknown date") +
          " " +
          undated,
      ),
    );
    if (history.length) {
      const recent = history.slice(-64);
      const range =
        recent.length > 1
          ? recent[0].date + " → " + recent.at(-1).date
          : recent[0].date;
      report.append(
        ratingPlot(
          recent.map((g) => g.rating),
          "Elo · " + range,
        ),
      );
    }
    const average = annotated
      ? (errors / annotated).toLocaleString(locale, {
          maximumFractionDigits: 2,
        })
      : "—";
    report.append(
      node(
        "p",
        t("Marked errors per game") +
          " " +
          average +
          " · " +
          t("Annotated games") +
          " " +
          annotated,
      ),
      section(
        "Assistance",
        standings(
          "Assistance",
          totals(games, (r) => t(r.aids)),
        ),
      ),
      section(
        "Opponent",
        standings(
          "Opponent",
          totals(
            games,
            (r) =>
              (r.engine ? t("Engine") + " · " : "") + displayName(r.opponent),
          ),
        ),
      ),
      section(
        "Opening",
        standings(
          "Opening",
          totals(games, (r) => r.opening),
        ),
      ),
      section(
        "Replay",
        paged(games, (rows) =>
          wrap(
            "div",
            "game-log",
            ...rows.map((g) => {
              const link = button("Replay", () => {
                $("modal").close();
                startReview(gameText(g.item), g.firstError ?? g.firstTime ?? 0);
              });
              link.replaceChildren(
                node(
                  "strong",
                  [
                    g.date || "?",
                    displayName(g.opponent),
                    g.item.h.Result || "*",
                  ].join(" · "),
                ),
                node(
                  "small",
                  [
                    t(g.side),
                    t(g.aids),
                    t("Mistakes") + " " + (g.errors ?? "—"),
                    ...(g.firstTime ? [t("Clock")] : []),
                  ].join(" · "),
                ),
              );
              return link;
            }),
          ),
        ),
      ),
    );
  }
  refresh();
  return box;
}

async function games(mode) {
  const training = mode === "Train";
  const folder = training ? "games" : gameFolder;
  const search = input(training ? "Search by player" : "Search"),
    cards = node("div", "", "grid"),
    progress = node("p", "…", "muted");
  const names = [],
    results = [];
  const selected = new Set();
  const notes = stored("notes"),
    headers = stored("headers"),
    exercises = new Set();
  let read = 0,
    shown = 24,
    busy = false;
  const current = () => tab === mode && page.contains(cards);
  const filtered = () =>
    results.filter((item) =>
      (training ? item.player.toLocaleLowerCase() : item.key).includes(
        search.value.toLocaleLowerCase(),
      ),
    );
  function addExercise(item) {
    if (exercises.size >= 512 || exercises.has(item.key)) return;
    exercises.add(item.key);
    results.push(item);
  }
  const trainer = training
    ? trainingTools(filter, async () => {
        if (busy) return;
        await load(true);
        if (current()) return filtered();
      })
    : null;
  if (training)
    mergeReviews(stored("practiceReviews"), []).forEach(addExercise);
  async function stats() {
    const players = new Map();
    const matches = filtered();
    busy = true;
    try {
      for (const [i, item] of matches.entries()) {
        if (i && i % 25 === 0) {
          progress.textContent = i + " / " + matches.length;
          await new Promise((resolve) => setTimeout(resolve, 0));
          if (!current()) return;
        }
        addRecord(players, item);
      }
      const device = folder === "games" ? await act("progress") : null;
      if (current() && !state.online && !state.guest)
        modal(title("Results"), playerStats(players, device));
    } finally {
      busy = false;
      if (current()) filter();
    }
  }
  function edit(item) {
    const fields = tags.map((key) => [key, input(key, item.h[key] || "")]);
    modal(
      title("Edit"),
      node("small", t("This browser")),
      ...fields.map(([key, field]) => wrap("label", "", t(key), field)),
      button(
        "Save",
        () => {
          headers[item.id] = Object.fromEntries(
            fields.map(([k, f]) => [k, f.value]),
          );
          save("headers", headers);
          item.edits = headers[item.id];
          Object.assign(item.h, item.edits);
          index(item);
          $("modal").close();
          filter();
        },
        "",
      ),
    );
  }
  function index(item) {
    item.key = [item.name, ...Object.values(item.h), notes[item.id]]
      .join(" ")
      .toLocaleLowerCase();
  }
  function makeCard(item) {
    if (trainer) return trainer.card(item);
    const { name, h, id } = item;
    const tree =
      folder === "repertoires"
        ? [button("Edit repertoire", () => editStudy(name, item.part))]
        : [];
    if (item.unknown)
      return row(
        button(name, () => download(name, item.raw)),
        ...tree,
      );
    const details = [h.Date, h.Result, h.ECO, h.Opening, h.TimeControl]
      .filter(Boolean)
      .join(" · ");
    const card = wrap(
      "article",
      "",
      node("small", name),
      node(
        "h3",
        h.ChapterName ||
          (folder === "repertoires" && h.Event && h.Event !== "?"
            ? h.Event
            : h.White + " – " + h.Black),
      ),
      node("p", details),
    );
    const tag = input("Tags", notes[id] || "");
    tag.onchange = () => {
      notes[id] = tag.value;
      save("notes", notes);
      index(item);
    };
    const check = input("Select");
    check.type = "checkbox";
    check.checked = selected.has(id);
    check.onchange = () => {
      if (check.checked) selected.add(id);
      else selected.delete(id);
    };
    card.append(
      row(
        check,
        button("Replay", () => startReview(gameText(item)), ""),
        button("PGN", () => download(name, gameText(item))),
        ...tree,
        button("Edit", () => edit(item)),
        button("★", () => {
          tag.value = tag.value.includes("★")
            ? tag.value.replace("★", "")
            : "★ " + tag.value;
          tag.onchange();
        }),
      ),
      tag,
    );
    return card;
  }
  function filter() {
    const items = filtered();
    cards.replaceChildren(...items.slice(0, shown).map(makeCard));
    trainer?.update(items, busy);
    progress.textContent = training
      ? read < names.length
        ? read + " / " + names.length
        : ""
      : names.length
        ? read + " / " + names.length + " · " + items.length + " " + t("Games")
        : t("No games");
    const capped = training && exercises.size >= 512;
    if (capped) progress.textContent = t("Exercise limit reached");
    else if (training && !items.length && read === names.length)
      progress.textContent = t(
        results.length
          ? "No exercises"
          : "Import a game with tutor notes or add turning points from a replay.",
      );
    more.hidden = shown >= items.length && (read >= names.length || capped);
    more.disabled = busy;
  }
  async function load(all = false) {
    if (busy) return;
    busy = true;
    trainer?.update(filtered(), true);
    more.disabled = true;
    try {
      while (
        read < names.length &&
        (!training || exercises.size < 512) &&
        current() &&
        (all || filtered().length < shown)
      ) {
        const name = names[read];
        const text = await api("file", name, { "X-Collection": folder });
        read++;
        if (!current()) return;
        for (const [part, raw] of text
          .trim()
          .split(/\r?\n\s*\r?\n(?=\[|\uFEFF\[)/)
          .entries()) {
          if (training && exercises.size >= 512) break;
          const game = new Chess();
          try {
            game.loadPgn(parserText(raw));
          } catch {
            if (!training)
              results.push({
                name,
                raw,
                edits: {},
                h: {},
                key: name.toLocaleLowerCase(),
                part,
                unknown: true,
              });
            continue;
          }
          const id = noteId(folder, name, part),
            edits = headers[id] || {};
          const item = {
            id,
            raw,
            name,
            edits,
            part,
            h: { ...game.getHeaders(), ...edits },
          };
          if (!training) {
            index(item);
            results.push(item);
          } else {
            for (const exercise of tutorExercises(game, item.h)) {
              addExercise(exercise);
              if (exercises.size >= 512) break;
            }
          }
        }
        progress.textContent = read + " / " + names.length;
      }
    } finally {
      busy = false;
      if (current()) filter();
    }
  }
  const more = button("Next", async () => {
    shown += 24;
    filter();
    await load();
  });
  const plain = input("Main line");
  plain.type = "checkbox";
  search.oninput = () => {
    shown = 24;
    filter();
    run(() => load());
  };
  const exportGames = async () => {
    if (busy) return notice("Try again");
    if (!selected.size) await load(true);
    if (!current()) return;
    const items = selected.size
      ? results.filter((item) => selected.has(item.id))
      : filtered();
    if (items.length)
      download(
        "FemtoChess.pgn",
        items.map((item) => gameText(item, plain.checked)).join("\n\n"),
      );
  };
  page.append(
    row(
      ...(training
        ? []
        : [
            choose(
              "Collection",
              [
                ["games", "Games"],
                ["repertoires", "Repertoire"],
              ],
              folder,
              (v) => {
                gameFolder = v;
                return navigate("Games");
              },
            ),
          ]),
      search,
      button("Import", importer, ""),
      ...(!training ? [button("Lichess", lichessImporter)] : []),
      ...(!training && folder === "repertoires"
        ? [button("New repertoire", () => editStudy())]
        : []),
      ...(training
        ? []
        : [
            ...(folder === "games"
              ? [
                  button("Personal opening explorer", () =>
                    temporary(new Chess().fen(), true),
                  ),
                ]
              : []),
            button("Download", exportGames),
            button("Backup", backups),
            wrap("label", "row", plain, t("Main line")),
            button("Results", async () => {
              if (busy) return notice("Try again");
              await load(true);
              if (current()) await stats();
            }),
          ]),
    ),
    ...(trainer ? [trainer.controls] : []),
    progress,
    cards,
    more,
  );
  more.hidden = true;
  names.push(...(await listFiles(folder, current)));
  if (!current()) return;
  await load();
}
async function vintage() {
  const p = await api("settings");
  const search = input("Search"),
    list = node("div", "", "grid");
  const subset = choose(
    "Vintage",
    [
      ["installed", "Installed"],
      ["favorites", "Favourites"],
      ["all", "All"],
    ],
    "installed",
    () => render(),
  );
  let machines = [];
  function render() {
    const mode = subset.lastChild.value;
    const found = machines.filter(
      (m) =>
        (mode === "all" ||
          (mode === "installed" ? m.installed : p.favorites.includes(m.id))) &&
        Object.values(m)
          .join(" ")
          .toLowerCase()
          .includes(search.value.toLowerCase()),
    );
    list.replaceChildren(
      ...found.map((m) => {
        const star = button(
          p.favorites.includes(m.id) ? "★" : "☆",
          async () => {
            await act("favorite", m.index);
            p.favorites = (await api("settings")).favorites;
            render();
          },
        );
        const link = node("a", m.name);
        link.href =
          "https://jromang.github.io/femtochess/vintage/?lang=" +
          locale +
          "#" +
          encodeURIComponent(m.id);
        link.target = "_blank";
        link.rel = "noreferrer";
        const controls = row(star);
        if (m.installed) controls.append(button("Play", () => setup(m.id), ""));
        return wrap(
          "article",
          "",
          node(
            "small",
            [m.maker, m.year, m.elo ? m.elo + " Elo" : ""]
              .filter(Boolean)
              .join(" · "),
          ),
          wrap("h3", "", link),
          node("p", m.author),
          controls,
        );
      }),
    );
  }
  search.oninput = render;
  page.append(
    row(
      search,
      subset,
      button("Import", romImporter, ""),
      button("Random", () => {
        const list = machines.filter((m) => m.installed);
        if (list.length)
          return setup(list[Math.floor(Math.random() * list.length)].id);
      }),
    ),
    list,
  );
  machines = await catalogue();
  render();
}
function updateDialog(summary) {
  const dialog = $("modal"),
    headline = node("h3"),
    detail = node("p", "…"),
    feedback = node("p"),
    content = node("div"),
    meter = node("progress");
  meter.hidden = true;
  headline.setAttribute("role", "status");
  feedback.setAttribute("role", "alert");
  feedback.hidden = true;
  modal(title("Updates"), headline, detail, meter, feedback, content);
  let page = 0,
    timer,
    last,
    pending = Promise.resolve();
  const active = () => dialog.open && sheet.contains(content);
  dialog.addEventListener("close", () => clearTimeout(timer), { once: true });

  function render(data) {
    page = data.page;
    summary.textContent = headline.textContent = data.headline;
    detail.textContent = data.enabled ? data.text : t("Unavailable");
    detail.className = data.problem ? "update-error" : "";
    meter.hidden = data.progress == null;
    if (!meter.hidden) {
      meter.value = data.progress;
      meter.setAttribute("aria-label", data.headline);
    }
    // Leave controls and keyboard focus alone while only the byte count changes.
    const key = JSON.stringify([
      data.revision,
      page,
      data.enabled,
      data.choose,
      data.open,
      data.check,
      data.download,
      data.cancel,
    ]);
    if (key === last) return;
    last = key;
    content.replaceChildren();
    const change = (op, value, selected) =>
      queue(async () => {
        await act(op, value, { revision: data.revision, selected });
        if (op === "updates") {
          feedback.textContent = t("On device");
          feedback.hidden = false;
        }
      });
    if (data.rows.length) {
      const list = node("div", "", "update-list");
      for (const item of data.rows) {
        const name = wrap(
          "span",
          "",
          node("strong", item.label),
          node("small", item.value),
        );
        if (item.offer == null) list.append(name);
        else {
          const box = node("input");
          box.type = "checkbox";
          box.checked = item.selected;
          box.disabled = !data.choose;
          box.onchange = () => change("updateChoice", item.offer, box.checked);
          list.append(wrap("label", "", box, name));
        }
      }
      content.append(list);
    }
    if (data.pages > 1) {
      const turn = (step) =>
        queue(() => {
          page += step;
        });
      const back = button("Back", () => turn(-1)),
        next = button("Next", () => turn(1));
      back.disabled = page === 0;
      next.disabled = page + 1 === data.pages;
      content.append(row(back, page + 1 + " / " + data.pages, next));
    }
    if (data.ready && data.open)
      content.append(node("p", t("Confirm the restart on the device.")));
    const controls = row();
    if (data.download)
      controls.append(
        button(
          data.download,
          () => {
            if (confirm(data.headline + "\n" + data.download + " ?"))
              change("downloadUpdate");
          },
          "",
        ),
      );
    if (data.cancel)
      controls.append(button(data.cancel, () => change("cancelUpdate")));
    if (data.check)
      controls.append(
        button(data.check, () => change("check"), data.download ? "quiet" : ""),
      );
    if (data.open)
      controls.append(
        button(
          "Open on device",
          () => change("updates"),
          data.ready ? "" : "quiet",
        ),
      );
    content.append(controls);
  }

  // Serialise taps with polling. A lost response only triggers a read, never a second write.
  function queue(action) {
    clearTimeout(timer);
    if (action) content.inert = true;
    pending = pending.then(async () => {
      clearTimeout(timer);
      if (!active()) return;
      let delay = 2500;
      if (action) {
        last = undefined;
        feedback.hidden = true;
        try {
          await action();
        } catch {
          feedback.textContent = t(
            "Check the current selection and try again.",
          );
          feedback.hidden = false;
        }
      }
      if (!active()) return;
      try {
        const data = await act("updateStatus", page, { lang: locale });
        if (!active()) return;
        render(data);
        content.inert = false;
        if (data.progress != null || data.checking) delay = 750;
      } catch {
        detail.textContent = t("Offline");
        content.inert = true;
      }
      if (active()) timer = setTimeout(() => queue(), delay);
    });
  }
  queue();
}

async function preferences() {
  const p = await api("settings");
  if (tab !== "Settings") return;
  const field = (label, op, list, selected) =>
    choose(label, indexed(list), selected, async (v) => {
      await act(op, +v);
      notice("Changes saved");
    });
  const shortcut = (text, op) =>
    button(text, async () => {
      await act(op);
      notice("On device");
    });
  const action = (text, op) =>
    button(text, async () => {
      await act(op);
      await navigate("Settings");
    });
  const group = (name, ...kids) =>
    wrap("article", "", node("h3", t(name)), ...kids);
  const audio = group("Sound");
  if (p.audio)
    audio.append(
      field(
        "Sound",
        "sound",
        ["Off", "Essential", "All"],
        ["Off", "Essential", "All"].indexOf(p.sound),
      ),
      field("Voice", "voice", ["Off", ...p.voices], p.voice),
      field("Voice", "speak", ["Opponent", "All"], p.talk === "Both" ? 1 : 0),
      button("▶", () => act("sample")),
    );
  const report = {
    version: p.version,
    card: p.card,
    free: p.free,
    audio: p.audio,
    connected: state.connected,
    engines: p.engines,
  };
  const general = group(
    "On device",
    choose(
      "Language",
      languages.map((l, i) => [
        l,
        ["English", "Français", "Deutsch", "Italiano", "Español", "Nederlands"][
          i
        ],
      ]),
      p.language,
      (v) => act("language", v),
    ),
    choose(
      "Time zone",
      p.zones.map((z) => [z, z]),
      p.zone,
      (v) => act("zone", v),
    ),
    row(
      action("◷ " + (p.display[0] || "—"), "rest"),
      action("☾ " + (p.display[1] || "—"), "screen"),
    ),
  );
  const game = group(
    "Play",
    field(
      "Tutor",
      "tutor",
      ["Off", "Mistakes", "Players"],
      ["off", "mistakes", "players"].indexOf(p.tutor),
    ),
    row(
      action("Maia · " + (p.humanTime ? "◷" : "⚡"), "time"),
      action("Vintage · " + p.speed, "speed"),
    ),
  );
  if (p.books.length) game.append(field("Book", "book", p.books, p.book));
  const updateSummary = node("p", p.updates);
  const system = group(
    "FemtoChess " + p.version,
    node("p", p.network),
    updateSummary,
    row(
      ...(p.wifi ? [shortcut("Wi-Fi", "wifi")] : []),
      ...(p.lichess ? [shortcut("Lichess", "lichess")] : []),
      ...(p.uci ? [shortcut("UCI", "computers")] : []),
      button("Backup", backups),
      button("Updates", () => updateDialog(updateSummary)),
    ),
  );
  const info = group(
    "Diagnostics",
    node("p", state.connected ? t("Connected") : t("Board disconnected")),
    node(
      "p",
      "SD · " +
        (p.free == null ? "—" : (p.free / 1073741824).toFixed(2) + " GiB"),
    ),
    node("small", state.actual || "—"),
    ...(p.lights ? [button("LED · 3 s", () => act("lights"))] : []),
    row(
      button("Download", () =>
        download(
          "diagnostics.json",
          JSON.stringify(report, null, 2),
          "application/json",
        ),
      ),
    ),
  );
  page.append(
    wrap(
      "div",
      "grid",
      general,
      game,
      ...(p.audio ? [audio] : []),
      system,
      info,
    ),
  );
}
if (hash.has("pair")) run(() => pair(hash.get("pair")));
else if (hash.has("watch")) connect(hash.get("watch"));
else if (token) connect(token);
else login();

async function romImporter() {
  const { scanFiles } = await import("./roms.js");
  const { sha256 } = await import("./hash.min.js");
  const digest = async (bytes) =>
    Array.from(sha256(bytes), (b) => b.toString(16).padStart(2, "0")).join("");
  const file = input("ROM / ZIP");
  file.type = "file";
  file.multiple = true;
  const folder = input("ROM");
  folder.type = "file";
  folder.webkitdirectory = true;
  const url = input("https://… · ipfs://…");
  const link = node("a", "HTTPS · IPFS · WebTorrent ↗");
  link.href = "https://jromang.github.io/femtochess/#rom-link";
  link.target = "_blank";
  link.rel = "noreferrer";
  const progress = node("p"),
    results = node("div");
  const controller = new AbortController();
  $("modal").addEventListener("close", () => controller.abort(), {
    once: true,
  });
  async function scan() {
    progress.textContent = "…";
    const { roms } = await (await fetch("/roms.json")).json();
    const files = [...file.files, ...folder.files];
    if (url.value) {
      const { downloadSource, sourceKind } = await import("./sources.js");
      let source = url.value.trim();
      if (sourceKind(source) === "ipfs") {
        const path = source.replace(/^(ipfs:\/\/|\/ipfs\/)/i, "");
        if (
          !/^(Qm[1-9A-HJ-NP-Za-km-z]{44}|b[a-z2-7]{20,})(\/[^?#\\]*)?$/.test(
            path,
          ) ||
          path.includes("..")
        )
          throw Error("IPFS");
        if (!confirm(t("Share this CID and path with gateway.pinata.cloud?")))
          return;
        source = "https://gateway.pinata.cloud/ipfs/" + path;
      }
      if (new URL(source).protocol !== "https:") throw Error("HTTPS");
      const blob = await downloadSource(source, {
        signal: controller.signal,
        onProgress: (i) =>
          (progress.textContent = Math.floor(i / 1024) + " KiB"),
      });
      files.push(new File([blob], "download.zip"));
    }
    const found = await scanFiles(
      files,
      roms,
      (i, total) => (progress.textContent = i + " / " + total),
      digest,
    );
    const chips = new Map(found.map((f) => [f.rom.sha256, f.bytes]));
    const sets = new Set(
      roms.filter((r) => chips.has(r.sha256)).map((r) => r.set),
    );
    results.replaceChildren();
    progress.textContent = chips.size + " ROMs";
    const installed = new Set(
      (await catalogue()).filter((m) => m.installed).map((m) => m.archive),
    );
    const installs = [];
    for (const name of sets) {
      const members = roms.filter((r) => r.set === name);
      const parts = members.map((r) => chips.get(r.sha256)).filter(Boolean);
      const label = row(
        node(
          "span",
          members[0].name + " · " + parts.length + "/" + members.length,
        ),
      );
      if (installed.has(name)) label.append(node("small", t("Installed")));
      else if (parts.length === members.length) {
        const install = async () => {
          await api("rom", new Blob(parts), { "X-Name": name });
          collection = null;
          control.disabled = true;
          control.textContent = "✓";
        };
        const control = button("Import", install);
        label.append(control);
        installs.push({ install, control });
      }
      results.append(label);
    }
    if (installs.length > 1)
      results.prepend(
        button("All", async () => {
          for (const [i, item] of installs.entries()) {
            if (controller.signal.aborted) break;
            progress.textContent = i + 1 + " / " + installs.length;
            if (!item.control.disabled) await item.install();
          }
        }),
      );
  }
  modal(
    title("Vintage"),
    file,
    folder,
    url,
    row(button("Search", scan, ""), link),
    node(
      "p",
      t(
        "For CID verification or WebTorrent, use the HTTPS installer and import its ROM ZIP here.",
      ),
    ),
    progress,
    results,
  );
  $("modal").addEventListener(
    "close",
    () => {
      if (tab === "Vintage" && !collection) run(() => navigate("Vintage"));
    },
    { once: true },
  );
}
