import { $, page, panel, title } from "./dom.js";
import { t } from "./locale.js";
import { game, isOwner, store } from "./store.js";

/** @import { Chess } from "./chess.js" */
/** @import { MessageId } from "./locale.js" */
/** @import { View } from "./store.js" */

/** @type {Record<View, MessageId>} */
export const titles = {
  Play: "play",
  Games: "games",
  Analyse: "analyse",
  Train: "train",
  Vintage: "vintage",
  Settings: "settings",
};

/**
 * What draws each view. `app.js` registers them: the views open one another through this table,
 * and none has to import the others.
 * @type {Record<Exclude<View, "Analyse">, () => unknown> & { Analyse: (game?: Chess) => unknown }}
 */
export const views = {
  Play: () => {},
  Games: () => {},
  Analyse: () => {},
  Train: () => {},
  Vintage: () => {},
  Settings: () => {},
};

/**
 * What the view on screen has under way. Each part ends itself, and then empties its place.
 * @type {{
 *   refresh: (() => unknown) | null,
 *   editor: { dirty: boolean, exit: (force: boolean) => boolean } | null,
 *   stopAnalysis: (() => Promise<unknown> | undefined) | null,
 *   endExploration: ((resume: boolean) => Promise<void>) | null,
 * }}
 */
export const underway = {
  /** Draws what changed, each time the board says something. */
  refresh: null,
  /** The repertoire being edited: `exit` answers whether it may be left. */
  editor: null,
  /** Stops the analysis of a replayed game. */
  stopAnalysis: null,
  /** Leaves the exploration of variations, and may resume the game it paused. */
  endExploration: null,
};

/** @param {View} name */
export function showTab(name) {
  store.tab = name;
  for (const b of $("nav").children) {
    const active = b.textContent === t(titles[name]);
    b.classList.toggle("active", active);
    if (active) b.setAttribute("aria-current", "page");
    else b.removeAttribute("aria-current");
  }
}

/** Shows the board and its panel, for a view that has no clocks. */
export function showBoard() {
  $("scoresheet").hidden = true;
  page.hidden = true;
  $("workspace").hidden = false;
  $("topSide").hidden = $("bottomSide").hidden = true;
}

/** @param {View} name */
export async function navigate(name) {
  if (underway.editor && !underway.editor.exit(!isOwner())) return;
  if (underway.stopAnalysis) {
    const stopping = underway.stopAnalysis();
    if (isOwner()) await stopping;
  }
  if (underway.endExploration) await underway.endExploration(isOwner());
  if (!isOwner()) name = "Play";
  underway.refresh = null;
  showTab(name);
  $("scoresheet").hidden = true;
  $("workspace").hidden = !["Play", "Analyse"].includes(name);
  page.hidden = !$("workspace").hidden;
  page.replaceChildren(title(t(titles[name])));
  panel.replaceChildren();
  $("topSide").hidden = $("bottomSide").hidden = name !== "Play";
  return views[name]();
}
