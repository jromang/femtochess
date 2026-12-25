import { $, page, panel, title } from "./dom.js";
import { t } from "./locale.js";
import { hooks, store } from "./store.js";

// Each view's function, which app.js registers: the views open one another through it.
export const views = {};

export const titles = {
  Play: "play",
  Games: "games",
  Analyse: "analyse",
  Train: "train",
  Vintage: "vintage",
  Settings: "settings",
};

export async function navigate(name) {
  if (hooks.leaveEditor && !hooks.leaveEditor.exit(store.state.online || store.state.guest)) return;
  if (hooks.exitReview) {
    const stopping = hooks.exitReview();
    if (!store.state.online && !store.state.guest) await stopping;
  }
  if (hooks.exitTrial) await hooks.exitTrial(!store.state.online && !store.state.guest);
  if (store.state.online || store.state.guest) name = "Play";
  store.tab = name;
  hooks.refreshGuide = null;
  store.revision = null;
  for (const b of $("nav").children)
    b.classList.toggle("active", b.textContent === t(titles[name]));
  $("workspace").hidden = !["Play", "Analyse"].includes(name);
  page.hidden = !$("workspace").hidden;
  page.replaceChildren(title(t(titles[name])));
  panel.replaceChildren();
  $("topSide").hidden = $("bottomSide").hidden = name !== "Play";
  return views[name]();
}
