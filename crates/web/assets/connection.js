import { liveSocket, opponent, pairWith, setToken } from "./api.js";
import { $, button, run } from "./dom.js";
import { Denied } from "./errors.js";
import { playerName, t } from "./locale.js";
import { navigate, titles, underway } from "./router.js";
import { announce, silence } from "./speech.js";
import { store } from "./store.js";

/** @import { State } from "./api-types.d.ts" */
/** @import { View } from "./store.js" */

/** How many times the page comes back by itself before it asks for a PIN. */
const TRIES = 4;

/** @type {WebSocket | null} The stream followed: an older one is ignored. */
let socket = null;
let tries = 0;

/** @type {string | null} Limited to the current invitation, independent from the owner pairing. */
export let visiting = null;
let revision = 0;

/** @param {string} key */
export async function join(key) {
  if (!/^[a-f0-9]{32}$/.test(key)) return login();
  visiting = key;
  sessionStorage.setItem("opponent", key);
  const request = ++revision;
  try {
    const state = await opponent(key);
    if (request === revision) {
      if (!store.state) store.reversed = state.human === 0;
      await receive(state);
    }
  } catch (error) {
    if (error instanceof Denied && error.code === "accessEnded") {
      visiting = null;
      sessionStorage.removeItem("opponent");
      $("workspace").hidden = true;
      $("nav").hidden = true;
      $("status").textContent = t("invite-ended");
      return;
    }
    $("status").textContent = t("offline");
  }
  if (request === revision)
    setTimeout(() => {
      if (request === revision) run(() => join(key));
    }, 800);
}

/** @param {import("./api-types.d.ts").Anchor} game @param {string} notation */
export async function submitInvited(game, notation) {
  if (!visiting) return;
  const key = visiting;
  revision++;
  try {
    await receive(await opponent(key, { game, notation }));
  } finally {
    if (visiting === key) run(() => join(key));
  }
}

/** @type {View[]} */
const all = ["Play", "Games", "Analyse", "Train", "Vintage", "Settings"];

export function login() {
  silence();
  setToken(null);
  $("pair").hidden = false;
  $("workspace").hidden = $("page").hidden = $("nav").hidden = true;
  $("modal").close();
  document.body.classList.remove("clock");
}

/** @param {string} pin */
export async function pair(pin) {
  login();
  const key = await pairWith(pin);
  $("code").value = "";
  connect(key);
}

/**
 * Follows the board with this key, and comes back when the connection is lost.
 * @param {string} key
 */
export function connect(key, remember = true) {
  if (!/^[a-f0-9]{32}$/.test(key)) return login();
  setToken(key, remember);
  follow(key);
}

/** @param {string} key */
function follow(key) {
  const stream = liveSocket(key);
  socket = stream;
  stream.onmessage = (event) =>
    run(async () => {
      if (stream === socket) await receive(JSON.parse(event.data));
    });
  stream.onclose = () => {
    if (stream === socket) lose(key);
  };
}

/** @param {State} state */
async function receive(state) {
  if (state.player && store.library && state.player !== store.library) {
    // Discard pending edits, imports and practice callbacks together. They must keep the
    // old library token until this document goes away.
    sessionStorage.setItem("playerChanged", "yes");
    location.reload();
    return;
  }
  if (state.player) store.library = state.player;
  const previous = store.state;
  if (!previous || previous.theme !== state.theme) {
    document.documentElement.dataset.theme = state.theme;
    // A canvas keeps the pixels drawn with the previous palette.
    for (const canvas of document.querySelectorAll("canvas")) {
      canvas.dispatchEvent(new Event("palettechange"));
    }
  }
  const returns = !previous || tries > 0;
  announce(returns ? null : previous, state);
  tries = 0;
  $("pair").hidden = true;
  $("status").className = "live";
  $("status").textContent =
    state.playerName && state.playerName !== "Player"
      ? playerName(state.playerName)
      : t("connected");
  store.state = state;
  store.receivedAt = performance.now();
  if (
    returns ||
    state.online !== previous.online ||
    state.guest !== previous.guest ||
    (state.invited === undefined) !== (previous.invited === undefined)
  ) {
    const offered =
      state.guest || state.online || state.invited !== undefined
        ? all.slice(0, 1)
        : state.player?.startsWith("guest.")
          ? all.filter((tab) => tab !== "Games" && tab !== "Train")
          : all;
    $("nav").hidden = false;
    $("nav").replaceChildren(
      ...offered.map((name) => button(t(titles[name]), () => navigate(name), "nav")),
    );
    $("modal").close();
    const changed = sessionStorage.getItem("playerChanged");
    sessionStorage.removeItem("playerChanged");
    await navigate(changed ? "Settings" : "Play");
  }
  await underway.refresh?.();
}

/** @param {string} key */
function lose(key) {
  if (store.state?.guest && store.state.lesson) {
    delete store.state.lesson;
    underway.refresh?.();
  }
  if (store.tab === "Practice") {
    underway.refresh = null;
    $("workspace").hidden = true;
  }
  underway.stopAnalysis?.();
  underway.endExploration?.(false);
  $("status").textContent = t("offline");
  $("status").className = "";
  if (++tries <= TRIES) setTimeout(() => follow(key), 1500);
  else {
    store.state = null;
    tries = 0;
    login();
  }
}
