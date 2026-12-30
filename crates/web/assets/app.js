import { directAccess, hasToken } from "./api.js";
import { Chess } from "./chess.js";
import { connect, join, login, pair } from "./connection.js";
import { $, run } from "./dom.js";
import { Refusal } from "./errors.js";
import { locale, ready, t } from "./locale.js";
import { underway, views } from "./router.js";
import { game, isOwner, store } from "./store.js";
import { play } from "./views/play.js";

document.documentElement.lang = locale;
// The key goes out of the address at once, before anyone copies it.
const link = new URLSearchParams(location.hash.slice(1));
const invited =
  link.get("opponent") ?? (history.state?.invited ? sessionStorage.getItem("opponent") : null);
history.replaceState({ invited: Boolean(invited) }, "", location.pathname);
await ready;

$("connect").textContent = t("connect");
$("close").textContent = t("close");
$("instructions").textContent = t("enter-pin");
$("pair").onsubmit = (event) => {
  event.preventDefault();
  run(() => pair($("code").value));
};

addEventListener("beforeunload", (event) => {
  if (underway.editor?.dirty) event.preventDefault();
});

// The live game comes first: it is what a phone opens the page for. The other views' modules follow
// once it is drawn, and wait for nothing if the player is faster.
const later = {
  games: () => import("./views/games.js"),
  position: () => import("./views/position.js"),
  settings: () => import("./views/settings.js"),
  vintage: () => import("./views/vintage.js"),
};

/** The last view asked for. */
let asked = 0;

/**
 * Opens a view whose module may still have to come, unless the player has gone elsewhere since.
 * @template T
 * @param {() => Promise<T>} load
 * @param {(module: T) => unknown} show
 */
async function openView(load, show) {
  const mine = ++asked;
  const { tab } = store;
  const module = await load().catch((cause) => {
    throw new Refusal("board-unreachable", { cause });
  });
  if (mine === asked && tab === store.tab && isOwner()) return show(module);
}

let fetched = false;
async function fetchOthers() {
  if (fetched) return;
  fetched = true;
  try {
    for (const load of Object.values(later)) await load();
  } catch (error) {
    // Asked for again by the view that needs it.
    console.warn(error);
  }
}

Object.assign(views, {
  Play: async () => {
    asked++;
    await play();
    if (isOwner()) fetchOthers();
  },
  Games: () => openView(later.games, (module) => module.games("Games")),
  Analyse: (position = new Chess(game().fen)) =>
    openView(later.position, (module) => module.editPosition(position)),
  Train: () => openView(later.games, (module) => module.games("Train")),
  Vintage: () => openView(later.vintage, (module) => module.vintage()),
  Settings: () => openView(later.settings, (module) => module.preferences()),
});

const pin = link.get("pair");
const key = link.get("watch") ?? hasToken();
if (invited !== null) run(() => join(invited));
else if (pin !== null) run(() => pair(pin));
else if (key) connect(key);
else
  run(async () => {
    const access = await directAccess().catch((error) => {
      login();
      throw error;
    });
    // A bookmark can obtain a fresh key on each load, even after a simulator restart.
    if (access) connect(access.token, false);
    else login();
  });
