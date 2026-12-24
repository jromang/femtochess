// Lend your voice (#104): the page shows the lines of the recording guides one after the other,
// records them, and makes the ZIP the reader sends by the forum. Nothing leaves the browser: the
// recordings are kept in its database until then, so the reader can stop and carry on.
import { Listener, RATE, flac, joined, noise, verdict } from "./audio.js";
import { LISTS, archives, said, script } from "./session.js";
import { NAMES, TEXTS } from "./texts.js";

const FORUM = "https://femtochess.discourse.group/";
const GUIDES = "https://github.com/jromang/femtochess/blob/main/tools/voice-commands/guides/";
const ROOM = 20; // the seconds of silence recorded
const page = document.getElementById("page");
const LINES = await (await fetch(new URL("lines.json", import.meta.url))).json();

let language = chosenLanguage();
let session = null; // the reader's answers, once they agreed
let kept = 0; // the lines recorded, from the first
let reviewed = 0; // the parts heard again and approved
let floor = -60; // the room's noise, from the try
let byHand = false; // the Next button is shown: the end of a line may not be heard
let running = null; // the line being recorded

const t = () => TEXTS[language];
const fill = (text, values) => text.replace(/\{(\w+)\}/g, (_, key) => values[key]);
const lines = () => script(LINES[session.language], session.list);

function chosenLanguage() {
  const asked = [new URLSearchParams(location.search).get("lang"), ...navigator.languages];
  return asked.map((l) => l?.slice(0, 2).toLowerCase()).find((l) => l in TEXTS) ?? "en";
}

/** An element: its class, its attributes and listeners, its children. */
function el(tag, attributes = {}, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) {
    if (name.startsWith("on")) node.addEventListener(name.slice(2), value);
    else if (value === true) node.setAttribute(name, "");
    else if (value !== false && value != null) node.setAttribute(name, value);
  }
  node.append(...children.flat().filter((child) => child != null && child !== false));
  return node;
}

const button = (text, onclick, style) => el("button", { type: "button", class: style, onclick }, text);

function show(...children) {
  document.documentElement.lang = language;
  document.title = LINES[language].title;
  page.replaceChildren(...children.flat().filter(Boolean));
  scrollTo(0, 0);
}

// The recordings, in the browser's database.

const database = new Promise((resolve, reject) => {
  const open = indexedDB.open("femtochess-voice", 1);
  open.onupgradeneeded = () => open.result.createObjectStore("kept");
  open.onsuccess = () => resolve(open.result);
  open.onerror = () => reject(open.error);
});

async function store(mode, ask) {
  const transaction = (await database).transaction("kept", mode);
  const request = ask(transaction.objectStore("kept"));
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve(request.result);
    transaction.onerror = transaction.onabort = () => reject(transaction.error);
  });
}
const read = (key) => store("readonly", (s) => s.get(key));
const write = (key, value) => store("readwrite", (s) => s.put(value, key));

async function keepSession() {
  await write("session", { session, kept, reviewed, floor, byHand });
}

async function eraseAll() {
  await store("readwrite", (s) => s.clear());
  session = null;
  kept = 0;
  reviewed = 0;
  closeMicrophone();
  start();
}

/** The button that erases, tapped twice. */
function eraser() {
  const erase = button(t().erase, () => {
    if (erase.dataset.sure) return eraseAll();
    erase.dataset.sure = "1";
    erase.textContent = t().eraseSure;
  }, "quiet coral");
  return erase;
}

// The microphone.

let microphone = null;

async function openMicrophone() {
  if (microphone) return microphone;
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: {
      channelCount: 1,
      // The voice as it is: what a phone does for calls would teach the model another sound.
      echoCancellation: false,
      noiseSuppression: false,
      autoGainControl: false,
    },
  });
  const context = new AudioContext();
  await context.resume();
  await context.audioWorklet.addModule(new URL("worklet.js", import.meta.url));
  const tap = new AudioWorkletNode(context, "tap");
  const mute = new GainNode(context, { gain: 0 });
  context.createMediaStreamSource(stream).connect(tap).connect(mute).connect(context.destination);
  microphone = { stream, context, tap, rate: context.sampleRate };
  const track = stream.getAudioTracks()[0];
  // Unplugged, or taken by a call.
  track.addEventListener("ended", () => running && pause());
  const { deviceId, groupId, ...settings } = track.getSettings();
  microphone.settings = settings;
  // The screen stays on: nobody touches it between two lines.
  microphone.awake = await navigator.wakeLock?.request("screen").catch(() => null);
  return microphone;
}

function closeMicrophone() {
  if (!microphone) return;
  microphone.tap.port.onmessage = null;
  microphone.stream.getTracks().forEach((track) => track.stop());
  microphone.context.close();
  microphone.awake?.release();
  microphone = null;
}

/** The samples at the rate they are kept at. */
async function resampled(samples, rate) {
  if (rate === RATE) return samples;
  const length = Math.ceil((samples.length * RATE) / rate);
  const context = new OfflineAudioContext(1, length, RATE);
  const buffer = context.createBuffer(1, samples.length, rate);
  buffer.copyToChannel(samples, 0);
  const source = new AudioBufferSourceNode(context, { buffer });
  source.connect(context.destination);
  source.start();
  return (await context.startRendering()).getChannelData(0);
}

let playing = null;
function play(bytes) {
  playing?.pause();
  playing = new Audio(URL.createObjectURL(new Blob([bytes], { type: "audio/flac" })));
  return playing.play();
}

let output = null;
/** Where the recordings are heard again, one after the other. */
function speaker() {
  output ??= new AudioContext();
  output.resume();
  return output;
}

/** Plays a recording to its end; `started` is given what stops it. */
async function hear(bytes, started) {
  const context = speaker();
  const buffer = await context.decodeAudioData(bytes.slice().buffer);
  const source = new AudioBufferSourceNode(context, { buffer });
  source.connect(context.destination);
  await new Promise((resolve) => {
    source.onended = resolve;
    started(() => source.stop());
    source.start();
  });
}

/** The sound's level, as bars. */
function meter() {
  const bars = Array.from({ length: 17 }, () => el("span"));
  const node = el("div", { class: "meter", "aria-hidden": "true" }, bars);
  return {
    node,
    set(level) {
      const height = Math.max(0, Math.min(1, (level + 60) / 45));
      bars.forEach((bar, i) => {
        const shape = 1 - Math.abs(i - 8) / 10;
        bar.style.height = `${6 + 60 * height * shape * (0.6 + 0.4 * Math.random())}px`;
      });
    },
  };
}

// The screens.

/** A screen's title, with the way back. */
const heading = (title, back) => el("div", { class: "row" },
  el("button", { type: "button", class: "back", "aria-label": t().back, onclick: back }, "‹"),
  el("h2", { class: "wide" }, title));

function start() {
  const said = ([title, detail]) => el("div", {}, el("b", {}, title), el("div", { class: "muted" }, detail));
  const pick = (code) => {
    language = code;
    start();
  };
  const able = window.AudioWorkletNode && navigator.mediaDevices?.getUserMedia && window.OfflineAudioContext;
  show(
    el("b", { class: "muted" }, "FemtoChess"),
    el("h1", {}, LINES[language].title),
    el("p", { class: "lead" }, LINES[language].intro),
    !session && el("div", { class: "grid", style: "grid-template-columns: repeat(3, 1fr)" },
      Object.entries(NAMES).map(([code, name]) =>
        el("button", { type: "button", class: "option", lang: code, "aria-pressed": String(code === language), onclick: () => pick(code) }, name))),
    el("div", { class: "stack rule" }, said(t().minutes), said(t().quiet), said(t().stays)),
    el("div", { class: "room" }),
    !able && el("p", { class: "coral" }, t().unsupported),
    able && (session
      ? button(fill(t().carryOn, { n: Math.min(kept + 1, lines().length) }), () => (kept < lines().length ? tryMicrophone() : part()), "main")
      : button(t().begin, you, "main")),
    session && eraser(),
    el("p", { class: "center" }, el("a", { href: `${GUIDES}${language}.md` }, t().guide)),
  );
}

/** A choice among options: its label, and `picked` called with the option's place. */
function choice(label, options, chosen, picked) {
  const buttons = options.map((option, i) =>
    el("button", { type: "button", class: "option", "aria-pressed": String(i === chosen), onclick: () => {
      buttons.forEach((b, j) => b.setAttribute("aria-pressed", String(i === j)));
      picked(i);
    } }, option));
  return el("div", { class: "stack near", role: "group", "aria-label": label },
    el("span", { class: "muted" }, label),
    el("div", { class: "grid", style: `grid-template-columns: repeat(${options.length}, 1fr)` }, buttons));
}

function you() {
  const answers = { native: null, age: null, gender: 2 };
  const text = (label, length) => {
    const input = el("input", { type: "text", maxlength: length, autocomplete: "off" });
    return [input, el("label", { class: "stack near" }, el("span", { class: "muted" }, label), input)];
  };
  const [nickname, nicknameField] = text(t().nickname, 24);
  const [region, regionField] = text(t().region, 60);
  const agree = el("input", { type: "checkbox" });
  const agreeText = el("span", {}, t().agree);
  const publish = el("input", { type: "checkbox" });
  const missing = el("p", { class: "coral", role: "alert" });
  const accept = async () => {
    if (!nickname.value.trim() || answers.native === null || answers.age === null || !agree.checked) {
      missing.textContent = t().missing;
      return;
    }
    session = {
      version: 1,
      language,
      list: LISTS[crypto.getRandomValues(new Uint8Array(1))[0] % LISTS.length],
      nickname: nickname.value.trim(),
      region: region.value.trim(),
      native: answers.native === 0,
      age: ["0-12", "13-17", "18-59", "60+"][answers.age],
      gender: ["woman", "man", null][answers.gender],
      parentAgreed: answers.age < 2,
      publish: publish.checked,
      date: new Date().toISOString().slice(0, 10),
      browser: navigator.userAgent,
    };
    kept = 0;
    reviewed = 0;
    // Without it, the browser may clear the recordings when it needs room.
    navigator.storage?.persist?.();
    await keepSession();
    tryMicrophone();
  };
  show(
    heading(t().you, start),
    nicknameField,
    regionField,
    choice(t().native, [t().yes, t().no], null, (i) => (answers.native = i)),
    choice(t().age, t().ages, null, (i) => {
      answers.age = i;
      // Under 18, a parent agrees: not what was ticked for oneself.
      const wanted = i < 2 ? t().parent : t().agree;
      if (agreeText.textContent !== wanted) {
        agreeText.textContent = wanted;
        agree.checked = false;
      }
    }),
    choice(t().gender, t().genders, 2, (i) => (answers.gender = i)),
    el("div", { class: "stack rule" },
      el("label", { class: "tick" }, agree, agreeText),
      el("label", { class: "tick" }, publish, el("span", {}, t().publish, " ", el("span", { class: "muted" }, t().optional))),
      el("details", {}, el("summary", {}, t().full), LINES[language].agreement.map((p) => el("p", { class: "muted" }, p)))),
    el("div", { class: "room" }),
    missing,
    button(t().accept, accept, "main"),
  );
}

/** Whether the microphone could be opened; the page says why not. */
async function allowed(where) {
  try {
    await openMicrophone();
    return true;
  } catch {
    closeMicrophone();
    where.textContent = t().denied;
    where.className = "coral";
    return false;
  }
}

function tryMicrophone() {
  const news = el("p", { class: "muted", role: "status" });
  const level = meter();
  const after = el("div", { class: "stack" });
  const attempt = button(t().tryMic, async () => {
    speaker(); // opened by a touch, or the browser keeps it silent
    if (!(await allowed(news))) return;
    attempt.disabled = true;
    news.className = "muted";
    news.textContent = t().hearing;
    after.replaceChildren();
    const { rate, tap } = microphone;
    const blocks = [];
    let seconds = 0;
    tap.port.onmessage = async ({ data }) => {
      blocks.push(data);
      const power = data.reduce((sum, x) => sum + x * x, 0) / data.length;
      level.set(10 * Math.log10(power + 1e-12));
      seconds += data.length / rate;
      if (seconds < 4) return;
      tap.port.onmessage = null;
      const all = joined(blocks);
      // The quiet moments around the words give the room's noise.
      const levels = [];
      const size = Math.round(rate / 20);
      for (let at = 0; at + size <= all.length; at += size) levels.push(noise(all.subarray(at, at + size), rate));
      levels.sort((a, b) => a - b);
      floor = levels[Math.floor(levels.length * 0.2)];
      const voice = levels[Math.floor(levels.length * 0.95)];
      const peak = all.reduce((most, x) => Math.max(most, Math.abs(x)), 0);
      const found = verdict({ floor, voice, peak });
      byHand = found === "noisy";
      news.textContent = t()[found];
      news.className = found === "good" ? "green" : "coral";
      const sound = flac(await resampled(all, rate));
      attempt.disabled = false;
      attempt.textContent = t().tryAgain;
      after.replaceChildren(
        button(t().playBack, () => play(sound)),
        button(t().clear, async () => {
          playing?.pause();
          await keepSession();
          part();
        }, "main"),
      );
    };
  });
  show(
    heading(t().mic, () => {
      closeMicrophone();
      start();
    }),
    el("h1", {}, t().table),
    el("p", { class: "lead" }, t().distance),
    el("div", { class: "card stack center" },
      el("span", { class: "muted" }, t().say),
      el("b", { style: "font-size: 28px" }, t().hello),
      level.node,
      news),
    attempt,
    el("div", { class: "room" }),
    after,
  );
}

function progress(at = kept) {
  const all = lines();
  const { part: n } = all[Math.min(at, all.length - 1)];
  return el("div", { class: "stack near" },
    el("div", { class: "row muted" },
      el("span", { class: "wide" }, LINES[session.language].parts[n]),
      el("span", { class: "count" }, `${Math.min(at + 1, all.length)}/${all.length}`)),
    el("div", { class: "bar" }, el("div", { style: `width: ${(100 * kept) / all.length}%` })));
}

/** The next thing to do: hear a part again once it is read; else a part begins, what it is and
 * a button when the reader is ready; else its next line. */
function part() {
  const all = lines();
  const before = all[kept - 1]?.part ?? -1;
  if (before >= reviewed && all[kept]?.part !== before) {
    // The silence has nothing to hear.
    if (all[kept - 1].kind !== "silence") return review(before);
    reviewed = before + 1;
  }
  if (kept >= all.length) return done();
  if (kept && all[kept].part === all[kept - 1].part) return record();
  const { part: n } = all[kept];
  show(
    progress(),
    el("div", { class: "stack room center" },
      el("h1", {}, LINES[session.language].parts[n]),
      el("p", { class: "lead" }, t().hints[n])),
    button(t().go, () => record(), "main"),
  );
}

/** Records the next line; or, `index` given, one already read, then goes on with `then`. */
async function record(index = kept, then = null) {
  const all = lines();
  const line = all[index];
  const status = el("b", { class: "coral", role: "status" }, t().listening);
  const level = meter();
  const next = button(t().next, () => running?.finish(), "main");
  next.hidden = !(byHand || line.kind === "talk") || line.kind === "silence";
  const words = said(line.text, LINES[session.language].digits);
  show(
    progress(index),
    el("div", { class: "stack room center" },
      index > 0 && all[index - 1].part === line.part && line.kind === "line" && el("span", { class: "muted" }, all[index - 1].text),
      line.kind === "talk" ? el("p", { class: "talk" }, line.text)
        : el("div", { class: "line" }, line.kind === "silence" ? t().quietNow : line.text),
      line.kind === "line" && words && el("span", { class: "muted lead" }, words),
      level.node,
      status),
    line.kind !== "silence" && el("p", { class: "muted center" }, t().byItself),
    next,
    el("div", { class: "grid", style: "grid-template-columns: 1fr 1fr" },
      index > 0 && !then ? button(t().redo, () => redo(index - 1)) : el("span"),
      button(t().pause, pause)),
  );
  const turn = (record.turn = (record.turn ?? 0) + 1);
  if (!(await allowed(status)) || record.turn !== turn) return;

  const { rate, tap } = microphone;
  const listener = new Listener({ rate, floor, silence: { line: 1, talk: 4, silence: Infinity }[line.kind] });
  const mine = { finish: null };
  mine.finish = async () => {
    // Not on a second touch meant for the line before.
    if (running !== mine || listener.seconds < 1) return;
    running = null;
    tap.port.onmessage = null;
    const sound = line.kind === "silence" ? joined(listener.chunks) : listener.phrase();
    const samples = await resampled(sound, rate);
    session.microphone = microphone.settings;
    // The room as it is now, not only as it was during the try.
    if (line.kind !== "silence") floor = listener.room;
    const problem = line.kind === "line" ? listener.problem((words || line.text).length) : null;
    await write(index, { flac: flac(samples), seconds: samples.length / RATE, problem });
    if (!then) kept = index + 1;
    await keepSession();
    if (then) then();
    else part();
  };
  running = mine;
  tap.port.onmessage = ({ data }) => {
    const over = listener.push(data);
    level.set(listener.last);
    if (line.kind === "silence") {
      status.textContent = fill(t().seconds, { n: Math.max(0, Math.ceil(ROOM - listener.seconds)) });
      if (listener.seconds >= ROOM) mine.finish();
    } else if (over) {
      mine.finish();
    } else if (listener.seconds > (line.kind === "talk" ? 90 : 12)) {
      // Its end is not heard: the reader says it.
      next.hidden = false;
    }
  };
}

function halt() {
  running = null;
  record.turn = (record.turn ?? 0) + 1;
  stopHearing?.();
  if (microphone) microphone.tap.port.onmessage = null;
}

let stopHearing = null; // while a part is heard again

/** On an iPhone, what is played is faint as long as the microphone is open. */
const HUSHED = /iP(hone|ad|od)/.test(navigator.userAgent) || (/Mac/.test(navigator.userAgent) && navigator.maxTouchPoints > 1);

/** A part read is heard again, `only` some of its lines or all; a touch on a line reads it again.
 * Then the reader approves it. */
async function review(n, only = null) {
  halt();
  if (HUSHED) closeMicrophone();
  const all = lines();
  const indexes = all.flatMap((line, i) => (line.part === n && i < kept ? [i] : []));
  const sounds = new Map();
  for (const i of indexes) sounds.set(i, await read(i));
  const bad = indexes.filter((i) => sounds.get(i).problem);
  let stopped = false;
  let stop = () => {};
  stopHearing = () => {
    stopped = true;
    stopHearing = null;
    stop();
  };
  /** Reads lines again, one after the other, then hears them. */
  const again = (list) => {
    stopHearing?.();
    const next = ([first, ...rest]) => record(first, rest.length ? () => next(rest) : () => review(n, list));
    next(list);
  };
  const approve = async () => {
    stopHearing?.();
    reviewed = n + 1;
    await keepSession();
    part();
  };
  const rows = new Map(indexes.map((i) => {
    const { problem } = sounds.get(i);
    const mark = el("span", { class: "mark" }, problem ? "!" : "");
    const row = el("button", { type: "button", class: problem ? "heard bad" : "heard", onclick: () => again([i]) },
      mark, el("span", { class: "wide" }, all[i].text), problem && el("span", { class: "why" }, t()[problem]));
    return [i, { row, mark, problem }];
  }));
  const title = el("h1", {}, LINES[session.language].parts[n]);
  const text = el("p", { class: "muted", role: "status" }, t().reviewing);
  const feet = el("div", { class: "stack" });
  const pair = (...buttons) => el("div", { class: "grid", style: "grid-template-columns: 1fr 1fr" }, buttons);
  const list = el("div", { class: "list" }, [...rows.values()].map(({ row }) => row));
  const asked = () => {
    text.textContent = t().asked;
    rows.get(bad[0])?.row.scrollIntoView({ block: "center", behavior: "smooth" });
    const heard = button(t().hearAgain, () => review(n));
    feet.replaceChildren(...(bad.length
      ? [button(fill(t().redoBad, { n: bad.length }), () => again(bad), "main"), pair(heard, button(t().allGood, approve))]
      : [pair(heard, button(t().allGood, approve, "main"))]));
  };
  feet.replaceChildren(pair(button(t().stop, () => stopHearing?.()), button(t().allGood, approve, "main")));
  show(el("div", { class: "stack near" }, title, text), list, feet);
  for (const i of only ?? indexes) {
    if (stopped) break;
    const { row, mark, problem } = rows.get(i);
    row.classList.add("now");
    mark.textContent = "▶";
    row.scrollIntoView({ block: "center", behavior: "smooth" });
    await hear(sounds.get(i).flac, (end) => {
      stop = end;
      if (stopped) end();
    }).catch(() => {});
    row.classList.remove("now");
    mark.textContent = problem ? "!" : "✓";
    if (!stopped) await new Promise((resolve) => setTimeout(resolve, 150));
  }
  stopHearing = null;
  // The screen may be another one by now.
  if (list.isConnected) asked();
}

/** Back to the line before: its new recording takes the place of the old one. */
function redo(index) {
  halt();
  kept = index;
  reviewed = Math.min(reviewed, lines()[index].part);
  record();
}

function recordings(count) {
  const all = lines();
  const from = Math.max(0, kept - count);
  return el("div", { class: "stack rule" }, all.slice(from, kept).map((line, i) =>
    el("div", { class: "row" },
      el("span", { class: "wide" }, line.text.slice(0, 40) || t().quietNow),
      button(t().listen, async () => play((await read(from + i)).flac), "quiet"))).reverse());
}

function pause() {
  halt();
  closeMicrophone();
  show(
    progress(),
    el("div", { class: "stack room" },
      el("h1", {}, t().paused),
      el("p", { class: "lead" }, fill(t().pausedText, { n: kept })),
      kept > 0 && recordings(3)),
    kept > 0 && button(t().redo, () => redo(kept - 1)),
    button(t().resume, part, "main"),
    eraser(),
  );
}

/** The agreement as the reader gave it. */
function agreement() {
  const [use, withdraw] = LINES[session.language].agreement;
  const texts = TEXTS[session.language];
  return [
    session.parentAgreed ? texts.parent : use,
    ...(session.parentAgreed ? [use] : []),
    withdraw,
    `${texts.publish} → ${session.publish ? texts.yes : texts.no}`,
    `${session.nickname}, ${session.date}`,
  ].join("\n\n") + "\n";
}

async function done() {
  halt();
  closeMicrophone();
  const all = lines();
  const sounds = [];
  for (let i = 0; i < all.length; i++) sounds.push((await read(i)).flac);
  const files = archives({ session, lines: all, sounds, agreement: agreement() });
  const size = (bytes) => new Intl.NumberFormat(session.language, { style: "unit", unit: "megabyte", maximumFractionDigits: 1 }).format(bytes.length / 1e6);
  show(
    el("h1", {}, fill(t().thanks, { name: session.nickname })),
    el("p", { class: "lead" }, fill(t().ready, { n: all.length })),
    files.map(({ name, bytes }) => el("div", { class: "card stack" },
      el("div", { class: "stack near" }, el("b", { class: "count" }, name), el("span", { class: "muted" }, `${size(bytes)} · ${t().inside}`)),
      button(t().save, () => {
        const link = el("a", { href: URL.createObjectURL(new Blob([bytes], { type: "application/zip" })), download: name });
        document.body.append(link);
        link.click();
        link.remove();
      }, "main"))),
    el("ol", { class: "stack rule" }, t().steps.map(([title, detail]) =>
      el("li", {}, el("b", {}, title), el("div", { class: "muted" }, detail)))),
    el("a", { class: "button", href: FORUM, target: "_blank", rel: "noopener" }, t().forum),
    el("div", { class: "room" }),
    recordings(5),
    eraser(),
  );
}

// Another application in front: the microphone stops, what was read stays.
document.addEventListener("visibilitychange", () => document.hidden && running && pause());

const before = await read("session").catch(() => null);
if (before) {
  ({ session, kept, reviewed, floor, byHand } = before);
  language = session.language;
  // Begun before the parts were heard again: those already read are not.
  reviewed ??= lines()[kept]?.part ?? 6;
}
start();
