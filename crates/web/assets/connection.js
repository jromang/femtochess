import { api } from "./api.js";
import { $, button, run } from "./dom.js";
import { Denied, Refusal } from "./errors.js";
import { t } from "./locale.js";
import { navigate, titles, views } from "./router.js";
import { hooks, store } from "./store.js";

let socket,
  retry = 0;

export function login() {
  sessionStorage.removeItem("access");
  store.token = null;
  $("pair").hidden = false;
  for (const id of ["workspace", "page", "nav"]) $(id).hidden = true;
  $("modal").close();
  document.body.classList.remove("clock");
}

export async function pair(pin) {
  login();
  const result = await api("pair", pin.toLowerCase(), { "X-Femto": "pair" }).catch((cause) => {
    throw cause instanceof Denied ? new Refusal("wrong-pin", { cause }) : cause;
  });
  $("code").value = "";
  connect(result.token);
}

export function connect(key) {
  if (!/^[a-f0-9]{32}$/.test(key)) return login();
  sessionStorage.setItem("access", key);
  store.token = key;
  const stream = new WebSocket("ws://" + location.host + "/api/v1/live", store.token);
  socket = stream;
  stream.onmessage = (event) =>
    run(async () => {
      if (stream !== socket) return;
      const initial = !store.state || retry > 0;
      retry = 0;
      $("pair").hidden = true;
      $("status").className = "live";
      $("status").textContent = t("connected");
      const prev = store.state;
      store.state = JSON.parse(event.data);
      store.playedAt = performance.now();
      if (initial || store.state.online !== prev.online || store.state.guest !== prev.guest) {
        store.revision = null;
        $("nav").hidden = false;
        $("nav").replaceChildren(
          ...(store.state.guest || store.state.online
            ? ["Play"]
            : ["Play", "Games", "Analyse", "Train", "Vintage", "Settings"]
          ).map((name) => button(t(titles[name]), () => navigate(name), "nav")),
        );
        $("modal").close();
        await navigate("Play");
      }
      if (store.tab === "Play") await views.Play();
      else if (store.tab === "Analyse" || store.tab === "Practice") hooks.refreshGuide?.();
    });
  stream.onclose = () => {
    if (stream !== socket) return;
    if (store.tab === "Practice") {
      hooks.refreshGuide = null;
      $("workspace").hidden = true;
    }
    hooks.exitReview?.();
    hooks.exitTrial?.(false);
    $("status").textContent = t("offline");
    $("status").className = "";
    if (++retry <= 4) setTimeout(() => connect(key), 1500);
    else {
      store.state = null;
      retry = 0;
      login();
    }
  };
}
