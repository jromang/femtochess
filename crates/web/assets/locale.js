/** @typedef {keyof typeof import("./locale/en.js").default} MessageId */

/** The languages of the board, by their own names. */
export const languages = {
  en: "English",
  fr: "Français",
  de: "Deutsch",
  it: "Italiano",
  es: "Español",
  nl: "Nederlands",
};

const asked = navigator.language.slice(0, 2);
/** The language of the interface: the browser's if the board speaks it. */
export const locale = Object.hasOwn(languages, asked) ? asked : "en";

/** @type {Record<MessageId, string>} */
let texts;

/**
 * Settles once `t` may be called. The page also loads this module by itself, first, so that the
 * texts are asked for before the other modules have all arrived.
 */
export const ready = import(`./locale/${locale}.js`).then((module) => {
  texts = module.default;
});

/**
 * One of the interface's own texts. The player's words, and the board's, are shown as they are.
 * @param {MessageId} id
 */
export const t = (id) => texts[id];

/**
 * The board calls its owner and a passing opponent by an English word, in the games it saves too.
 * @param {string} name
 */
export const playerName = (name) =>
  name === "Player" ? t("player") : name === "Guest" ? t("guest") : name;
