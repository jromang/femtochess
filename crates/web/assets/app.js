import { Chess } from "./chess.js";
import { connect, login, pair } from "./connection.js";
import { $, run } from "./dom.js";
import { locale, ready, t } from "./locale.js";
import { views } from "./router.js";
import { hooks, store } from "./store.js";
import { games } from "./views/games.js";
import { live } from "./views/play.js";
import { explore } from "./views/position.js";
import { preferences } from "./views/settings.js";
import { vintage } from "./views/vintage.js";

document.documentElement.lang = locale;

const hash = new URLSearchParams(location.hash.slice(1));

history.replaceState(null, "", location.pathname);

await ready;

$("connect").textContent = t("connect");

$("close").textContent = t("close");

$("instructions").textContent = t("enter-pin");

$("pair").onsubmit = (e) => {
  e.preventDefault();
  run(() => pair($("code").value));
};

window.addEventListener("beforeunload", (event) => {
  if (hooks.leaveEditor?.dirty()) event.preventDefault();
});

Object.assign(views, {
  Play: live,
  Games: () => games("Games"),
  Analyse: (game = new Chess(store.state.fen)) => explore(game),
  Train: () => games("Train"),
  Vintage: vintage,
  Settings: preferences,
});

if (hash.has("pair")) run(() => pair(hash.get("pair")));
else if (hash.has("watch")) connect(hash.get("watch"));
else if (store.token) connect(store.token);
else login();
