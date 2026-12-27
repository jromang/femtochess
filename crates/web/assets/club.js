import { clubSocket } from "./api.js";
import { clockText, draw } from "./board.js";
import { button, input, node, notice, row, wrap } from "./dom.js";
import { locale, ready, t } from "./locale.js";
import { squares } from "./position.js";

/** @import { State } from "./api-types.d.ts" */
const limit = 8;
const controls = /** @type {HTMLElement} */ (document.querySelector("#controls"));
const grid = /** @type {HTMLElement} */ (document.querySelector("#tables"));
/** @type {Map<string, Table>} */
const tables = new Map();
let number = 0;

/** Accept only numeric local addresses, or the board's advertised local name.
 * @param {string} value */
function spectator(value) {
  let link;
  try {
    link = new URL(value);
  } catch {
    return null;
  }
  if (
    link.protocol !== "http:" ||
    link.username ||
    link.password ||
    !link.port ||
    link.search ||
    link.pathname !== "/" ||
    !/^#watch=[a-f0-9]{32}$/.test(link.hash)
  )
    return null;
  const name = link.hostname;
  const local = /^(127|10|192\.168|172\.(1[6-9]|2\d|3[01])|169\.254)\./;
  const ipv4 = /^(\d+\.){3}\d+$/;
  if (
    name !== "femtochess.local" &&
    name !== "localhost" &&
    !(ipv4.test(name) && local.test(name)) &&
    name !== "[::1]" &&
    !/^\[(f[cd][0-9a-f]{2}|fe[89ab][0-9a-f]):/.test(name)
  )
    return null;
  return { host: link.host, key: link.hash.slice(7) };
}

/** @param {State} state */
function valid(state) {
  return (
    state?.guest === true &&
    typeof state.fen === "string" &&
    state.fen.length <= 160 &&
    /^[1-8prnbqkPRNBQK/]+ /.test(state.fen) &&
    squares(state.fen).length === 64 &&
    Array.isArray(state.clock) &&
    state.clock.length === 2 &&
    state.clock.every(Number.isFinite)
  );
}

class Table {
  board = node("div", "", "mini-board");
  status = node("small", t("offline"));
  detail = node("span");
  clocks = [node("strong"), node("strong")];
  /** @type {State | undefined} */
  state;
  received = performance.now();
  /** @type {WebSocket | undefined} */
  socket;
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  retry;

  /** @param {{host:string,key:string}} source */
  constructor(source) {
    this.source = source;
    const label = `${t("club-table")} ${++number}`;
    this.board.setAttribute("aria-label", label);
    this.status.setAttribute("role", "status");
    this.card = wrap(
      "article",
      "disconnected",
      row(node("h2", label), this.status),
      row(node("span", t("black")), this.clocks[1]),
      this.board,
      row(node("span", t("white")), this.clocks[0]),
      row(
        this.detail,
        button(t("delete"), () => this.remove()),
      ),
    );
    grid.append(this.card);
  }

  open() {
    const { host, key } = this.source;
    const socket = clubSocket(host, key);
    this.socket = socket;
    this.received = performance.now();
    socket.onclose = () => {
      if (this.socket !== socket) return;
      this.socket = undefined;
      this.status.textContent = t("offline");
      this.card.classList.add("disconnected");
      for (const clock of this.clocks) clock.classList.remove("active");
      this.retry = setTimeout(() => this.open(), 5000);
    };
    socket.onmessage = (event) => {
      if (this.socket !== socket) return;
      try {
        if (typeof event.data !== "string" || event.data.length > 32768) return socket.close();
        const state = JSON.parse(event.data);
        if (!valid(state)) return socket.close();
        this.update(state);
      } catch {
        socket.close();
      }
    };
  }

  /** @param {State} state */
  update(state) {
    if (this.state?.fen !== state.fen)
      draw(state.fen, null, { target: this.board, marked: state.highlight ?? [] });
    this.state = state;
    this.received = performance.now();
    this.card.classList.remove("disconnected");
    if (this.status.textContent !== t("connected")) this.status.textContent = t("connected");
    this.detail.textContent = [state.last, state.result === "*" ? null : state.result]
      .filter(Boolean)
      .join(" · ");
    this.tick();
  }

  tick() {
    const elapsed = performance.now() - this.received;
    if (this.socket && elapsed > 6000) this.socket.close();
    if (!this.socket || !this.state || this.card.classList.contains("disconnected")) return;
    const state = this.state;
    this.clocks.forEach((clock, i) => {
      const active = state.running === i;
      const seconds = Math.max(0, Math.ceil((state.clock[i] - (active ? elapsed : 0)) / 1000));
      clock.textContent = state.timed ? clockText(seconds) : "—";
      clock.classList.toggle("active", active);
    });
  }

  remove() {
    clearTimeout(this.retry);
    const socket = this.socket;
    this.socket = undefined;
    socket?.close();
    tables.delete(this.source.host);
    this.card.remove();
    layout();
  }
}

function layout() {
  grid.dataset.count = String(tables.size);
  project.disabled = !tables.size;
}

/** @param {string} value */
function add(value) {
  const source = spectator(value);
  if (!source) return notice(t("club-invalid"));
  if (tables.has(source.host)) return notice(t("club-duplicate"));
  if (tables.size >= limit) return notice(t("club-limit"));
  const table = new Table(source);
  tables.set(source.host, table);
  table.open();
  link.value = "";
  layout();
}

const initial = location.href;
history.replaceState(null, "", location.pathname);
await ready;
document.documentElement.lang = locale;
document.title = t("club");
const link = input(t("spectator-link"));
link.autocomplete = "off";
link.type = "password";
link.onkeydown = (event) => {
  if (event.key === "Enter") add(link.value);
};
const project = button(t("club-project"), () => document.body.classList.add("projection"), "");
controls.append(
  row(node("h1", t("club")), project),
  row(
    link,
    button(t("club-add"), () => add(link.value)),
  ),
  node("small", t("club-info")),
);
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") document.body.classList.remove("projection");
});
grid.addEventListener("click", () => document.body.classList.remove("projection"));
layout();
const own = new URL(initial);
if (own.hash) add(`${own.origin}/${own.hash}`);
setInterval(() => {
  for (const table of tables.values()) table.tick();
}, 250);
addEventListener("pagehide", () => {
  for (const table of tables.values()) table.remove();
});
