import { command } from "./api.js";
import { button, checkbox, node, notice, wrap } from "./dom.js";
import { locale, t } from "./locale.js";
import { store } from "./store.js";

/** @import { State } from "./api-types.d.ts" */
/** @import { MessageId } from "./locale.js" */

// A permission for this paired tab only. Don't silence the device on a lost connection.
let enabled = false;
let volume = 0.8;
let generation = 0;
/** @type {HTMLInputElement | undefined} */
let control;
/** @type {HTMLInputElement | undefined} */
let exclusive;
/** The board keeps speaking until a local sample has actually finished.
 * @type {"board" | "checking" | "phone"} */
let output = "board";
/** @type {number | undefined} */
let renewAt;
let sending = false;

function refresh() {
  if (!exclusive) return;
  exclusive.checked = output !== "board";
  exclusive.disabled = !enabled || volume === 0;
}

function release() {
  const taken = output === "phone";
  output = "board";
  renewAt = undefined;
  refresh();
  // When the link is already gone the board falls back on its own timer.
  if (taken && !sending && store.state) {
    command("returnSpeech").catch((error) => console.warn(error));
  }
}

/** Renew only on fresh positions. A suspended tab cannot silence the board indefinitely.
 * @param {State} state */
async function renew(state) {
  if (output !== "phone" || sending || (renewAt !== undefined && performance.now() < renewAt))
    return;
  if (document.hidden || state.guest || state.online || state.invited !== undefined)
    return release();
  sending = true;
  const { id, ply, fen } = state;
  try {
    await command("takeSpeech", { id, ply, fen });
    renewAt = performance.now() + 2000;
    if (output !== "phone") await command("returnSpeech", { id, ply, fen });
  } catch (error) {
    console.warn(error);
    output = "board";
    refresh();
    notice(t("speech-handover-failed"));
  } finally {
    sending = false;
  }
}

document.addEventListener("visibilitychange", () => {
  if (document.hidden && output !== "board") silence();
});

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
  release();
}

/** @param {string} text @param {()=>void} [finished] */
function say(text, finished) {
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
  message.onend = () => {
    if (current === generation) finished?.();
  };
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
  if (output === "phone") renew(state);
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
  const handover = checkbox(t("speech-handover"));
  exclusive = handover;
  refresh();
  handover.onchange = () => {
    if (!handover.checked) return release();
    output = "checking";
    say(phrase("Nf3"), () => {
      if (output !== "checking" || !store.state) return;
      output = "phone";
      renew(store.state);
    });
  };
  toggle.checked = enabled;
  toggle.onchange = () => {
    if (!toggle.checked) return silence();
    enabled = true;
    preview();
    refresh();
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
    if (volume === 0) release();
    refresh();
  };
  return wrap(
    "article",
    "",
    node("h3", t("speech-phone")),
    wrap("label", "", toggle, t("speech-enable")),
    wrap("label", "", handover, t("speech-handover")),
    wrap("label", "", t("speech-volume"), slider),
    button(t("speech-preview"), preview),
    node("small", t("speech-local")),
  );
}
