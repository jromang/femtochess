import { command } from "./api.js";
import { button, checkbox, node, notice, wrap } from "./dom.js";
import { Refusal } from "./errors.js";
import { locale, t } from "./locale.js";
import { store } from "./store.js";
import { Voice } from "./voice.js";

/** @import { State, Choice } from "./api-types.d.ts" */
/** @import { MessageId } from "./locale.js" */

// A permission for this paired tab only. Don't silence the device on a lost connection.
let enabled = false;
let volume = 0.8;
let generation = 0;
/** @type {string | undefined} */
let selected;
/** @type {Voice | undefined} */
let playback;
/** @type {HTMLInputElement | undefined} */
let control;
/** @type {HTMLInputElement | undefined} */
let exclusive;
/** @type {HTMLButtonElement | undefined} */
let sample;
/** Each sample needs its own identity in case the listener cancels and retries.
 * @type {"board" | symbol | "phone"} */
let output = "board";
/** @type {number | undefined} */
let renewAt;
let sending = false;

function refresh() {
  if (!exclusive) return;
  exclusive.checked = output !== "board";
  exclusive.disabled = !enabled || volume === 0 || Boolean(playback?.loading);
  if (sample) {
    sample.disabled = Boolean(playback?.loading);
    sample.textContent = t(playback?.loading ? "speech-loading" : "speech-preview");
  }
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
  if (document.hidden && (output !== "board" || playback)) silence();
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
 * @param {string} san @param {string} [before] */
export function phrase(san, before) {
  const match =
    /^(?:(O-O(?:-O)?)|([KQRBN]?)([a-h]?[1-8]?)(x?)([a-h])([1-8])(?:=([QRBN]))?)([+#]?)$/.exec(san);
  if (!match) return null;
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
  // The SD voice has two intonations for words which may end a sentence.
  const clips = [];
  const ending = suffix ? ".mid" : ".end";
  if (castle) clips.push((castle === "O-O" ? "castle_short" : "castle_long") + ending);
  else {
    if (role) clips.push(`piece.${role}`);
    for (const c of from) clips.push((/[a-h]/.test(c) ? "file." : "rank.") + c);
    if (capture) clips.push("takes");
    const ep = !role && capture && before?.split(" ")[3] === file + rank;
    clips.push(`sq.${file}${rank}${promotion || ep ? ".mid" : ending}`);
    if (ep) clips.push(`en_passant${ending}`);
    if (promotion) clips.push(`promo.${promotion}${ending}`);
  }
  if (suffix) clips.push(suffix === "#" ? "mate" : "check");
  return { text: words.filter(Boolean).join(" "), clips };
}

export function silence() {
  generation++;
  if (control) control.checked = false;
  if (playback) playback.close();
  else if (enabled || window.speechSynthesis?.speaking) window.speechSynthesis?.cancel();
  playback = undefined;
  enabled = false;
  release();
}

/** @param {ReturnType<typeof phrase>[]} moves @param {()=>void} [finished] */
function say(moves, finished) {
  const parts = moves.filter((m) => m !== null);
  if (!parts.length) return;
  const current = generation;
  const done = () => {
    if (current === generation) finished?.();
  };
  if (selected) {
    /** @param {unknown} error */
    const fail = (error) => {
      if (current !== generation) return;
      console.warn(error);
      silence();
      notice(t(error instanceof Refusal ? error.id : "speech-card-failed"));
    };
    try {
      playback ??= new Voice(selected, () => fail(new Refusal("speech-failed")));
      playback.volume = volume;
      refresh();
      playback
        .play(
          parts.flatMap((m) => m.clips),
          done,
        )
        .then(refresh)
        .catch(fail);
    } catch (error) {
      fail(error);
    }
    return;
  }
  const text = parts.map((m) => m.text).join(". ");
  const synth = window.speechSynthesis;
  const voice = synth
    ?.getVoices()
    .find((v) => v.localService && v.lang.toLowerCase().split(/[-_]/)[0] === locale);
  if (!voice || !window.SpeechSynthesisUtterance) {
    silence();
    notice(t("speech-unavailable"));
    return;
  }
  const message = new window.SpeechSynthesisUtterance(text);
  message.voice = voice;
  message.lang = voice.lang;
  message.volume = volume;
  message.onend = done;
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
  if (state.guest || state.online || state.invited !== undefined) {
    if (enabled || playback) silence();
    return;
  }
  if (!enabled || playback?.loading) return;
  if (output === "phone") renew(state);
  if (!previous || previous.id !== state.id || state.ply < previous.ply) return;
  const words = [];
  if (state.ply === previous.ply + 1 && state.last && previous.pending !== state.last)
    words.push(phrase(state.last, previous.fen));
  if (state.pending && (previous.pending !== state.pending || previous.ply !== state.ply))
    words.push(phrase(state.pending, state.fen));
  say(words);
}

/** @param {Choice} [pack] */
export function phoneAudio(pack) {
  if (selected && selected !== pack?.id) {
    silence();
    selected = undefined;
  }
  const source = checkbox(t("speech-card"));
  source.checked = Boolean(selected);
  source.onchange = () => {
    const active = enabled;
    silence();
    selected = source.checked ? pack?.id : undefined;
    if (active) {
      enabled = true;
      preview();
      refresh();
    }
  };
  // Start loading the local list before the user taps Preview.
  window.speechSynthesis?.getVoices();
  const toggle = checkbox(t("speech-enable"));
  control = toggle;
  const handover = checkbox(t("speech-handover"));
  const play = button(t("speech-preview"), preview);
  sample = play;
  exclusive = handover;
  refresh();
  handover.onchange = () => {
    if (!handover.checked) return release();
    const checking = Symbol();
    output = checking;
    say([phrase("Nf3")], () => {
      if (output !== checking || !store.state) return;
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
    say([phrase("Nf3")]);
    toggle.checked = enabled;
  }
  const slider = node("input");
  slider.type = "range";
  slider.min = "0";
  slider.max = "100";
  slider.value = String(volume * 100);
  slider.oninput = () => {
    volume = slider.valueAsNumber / 100;
    if (playback) playback.volume = volume;
    if (volume === 0) release();
    refresh();
  };
  return wrap(
    "article",
    "phone-audio",
    node("h3", t("speech-phone")),
    ...(pack ? [wrap("label", "", source, `${t("speech-card")} · ${pack.name}`)] : []),
    wrap("label", "", toggle, t("speech-enable")),
    wrap("label", "", handover, t("speech-handover")),
    wrap("label", "", t("speech-volume"), slider),
    play,
    node("small", t("speech-local")),
  );
}
