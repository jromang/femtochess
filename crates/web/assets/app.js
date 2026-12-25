import { hasToken } from "./api.js";
import { Chess } from "./chess.js";
import { connect, login, pair } from "./connection.js";
import { $, run } from "./dom.js";
import { locale, ready, t } from "./locale.js";
import { underway, views } from "./router.js";
import { game } from "./store.js";
import { games } from "./views/games.js";
import { play } from "./views/play.js";
import { editPosition } from "./views/position.js";
import { preferences } from "./views/settings.js";
import { vintage } from "./views/vintage.js";

document.documentElement.lang = locale;
// The key goes out of the address at once, before anyone copies it.
const link = new URLSearchParams(location.hash.slice(1));
history.replaceState(null, "", location.pathname);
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

Object.assign(views, {
  Play: play,
  Games: () => games("Games"),
  Analyse: (position = new Chess(game().fen)) => editPosition(position),
  Train: () => games("Train"),
  Vintage: vintage,
  Settings: preferences,
});

const pin = link.get("pair");
const key = link.get("watch") ?? hasToken();
if (pin !== null) run(() => pair(pin));
else if (key) connect(key);
else login();
