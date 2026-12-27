import { button, checkbox, node, notice, wrap } from "./dom.js";
import { locale, t } from "./locale.js";

/** @import { State } from "./api-types.d.ts" */
/** @import { MessageId } from "./locale.js" */

// A permission for this paired tab only. Don't silence the device on a lost connection.
let enabled = false;
let volume = 0.8;
let generation = 0;
/** @type {HTMLInputElement | undefined} */
let control;

/** @type {Record<string, MessageId>} */
const pieces = {
  K: "piece-king",
  Q: "piece-queen",
  R: "piece-rook",
  B: "piece-bishop",
  N: "piece-knight",
};

/** Only speak the parts of a SAN move. No arbitrary text from a game or the network.
 * @param {string} san */
function phrase(san) {
  const match =
    /^(?:(O-O(?:-O)?)|([KQRBN]?)([a-h]?[1-8]?)(x?)([a-h])([1-8])(?:=([QRBN]))?)([+#]?)$/.exec(san);
  if (!match) return "";
  const [, castle, role, from, capture, file, rank, promotion, suffix] = match;
  const words = castle
    ? [t(castle === "O-O" ? "say-short" : "say-long")]
    : [
        role && t(pieces[role]),
        ...from,
        capture && t("say-takes"),
        file,
        rank,
        promotion && t(pieces[promotion]),
      ];
  if (suffix) words.push(t(suffix === "#" ? "say-mate" : "say-check"));
  return words.filter(Boolean).join(" ");
}

export function silence() {
  generation++;
  if (control) control.checked = false;
  if (enabled) window.speechSynthesis?.cancel();
  enabled = false;
}

/** @param {string} text */
function say(text) {
  if (!text) return;
  const synth = window.speechSynthesis;
  const voice = synth
    ?.getVoices()
    .find((v) => v.localService && v.lang.toLowerCase().split(/[-_]/)[0] === locale);
  if (!voice || !window.SpeechSynthesisUtterance) {
    silence();
    notice(t("speech-unavailable"));
    return;
  }
  const current = generation;
  const message = new window.SpeechSynthesisUtterance(text);
  message.voice = voice;
  message.lang = voice.lang;
  message.volume = volume;
  message.onerror = () => {
    if (generation !== current) return;
    silence();
    notice(t("speech-failed"));
  };
  try {
    synth.speak(message);
  } catch (error) {
    console.warn(error);
    silence();
    notice(t("speech-failed"));
  }
}

/** A pending engine move becomes the last move when the pieces catch up.
 * Reconnecting gives a new baseline, never a backlog.
 * @param {State | null} previous
 * @param {State} state
 */
export function announce(previous, state) {
  if (!enabled) return;
  if (state.guest || state.online) return silence();
  if (!previous || previous.id !== state.id || state.ply < previous.ply) return;
  const words = [];
  if (state.ply === previous.ply + 1 && state.last && previous.pending !== state.last)
    words.push(phrase(state.last));
  if (state.pending && (previous.pending !== state.pending || previous.ply !== state.ply))
    words.push(phrase(state.pending));
  say(words.filter(Boolean).join(". "));
}

export function phoneAudio() {
  // Start loading the local list before the user taps Preview.
  window.speechSynthesis?.getVoices();
  const toggle = checkbox(t("speech-enable"));
  control = toggle;
  toggle.checked = enabled;
  toggle.onchange = () => {
    if (!toggle.checked) return silence();
    enabled = true;
    preview();
  };
  function preview() {
    say(phrase("Nf3"));
    toggle.checked = enabled;
  }
  const slider = node("input");
  slider.type = "range";
  slider.min = "0";
  slider.max = "100";
  slider.value = String(volume * 100);
  slider.oninput = () => {
    volume = slider.valueAsNumber / 100;
  };
  return wrap(
    "article",
    "",
    node("h3", t("speech-phone")),
    wrap("label", "", toggle, t("speech-enable")),
    wrap("label", "", t("speech-volume"), slider),
    button(t("speech-preview"), preview),
    node("small", t("speech-local")),
  );
}
