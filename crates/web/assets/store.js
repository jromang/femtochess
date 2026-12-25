import { Refusal } from "./errors.js";

/** @import { Folder, State } from "./api-types.d.ts" */
/** @typedef {"Play" | "Games" | "Analyse" | "Train" | "Vintage" | "Settings"} View */

/** What the views share, for as long as the page is open. */
export const store = {
  /** @type {State | null} What the board last said, once it has said something. */
  state: null,
  /** @type {number | null} When it said so, on the page's own clock. */
  receivedAt: null,
  /** @type {View | "Review" | "Editor" | "Puzzles" | "Practice"} What is on screen. */
  tab: "Play",
  /** Whether Black is at the bottom. */
  reversed: false,
  /** @type {Folder} The collection that the library shows, and that an import offers. */
  folder: "games",
};

/** The board's last state: a view only opens once there is one. */
export function game() {
  if (!store.state) throw new Refusal("offline");
  return store.state;
}

/** Whether this browser may command the board: not a spectator, nor during an online game. */
export const isOwner = () => !!store.state && !store.state.online && !store.state.guest;

/**
 * What this browser keeps under a name, or an empty object. It may come from another version, or
 * have been edited: check what matters.
 * @param {string} name
 * @returns {any}
 */
export function stored(name) {
  const text = localStorage.getItem(`femto.${name}`);
  if (!text) return {};
  try {
    return JSON.parse(text) || {};
  } catch (error) {
    console.warn(`femto.${name} is not JSON, and counts as nothing`, error);
    return {};
  }
}

/**
 * @param {string} name
 * @param {unknown} value
 */
export function save(name, value) {
  localStorage.setItem(`femto.${name}`, JSON.stringify(value));
}
