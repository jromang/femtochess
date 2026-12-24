// The voice page's plain functions, with Node: `node --test tools/installer/voice/test.mjs`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { Listener, RATE, flac, noise, verdict } from "./audio.js";
import { LISTS, archives, said, script, slug } from "./session.js";
import { NAMES, TEXTS } from "./texts.js";

const LINES = JSON.parse(readFileSync(new URL("lines.json", import.meta.url), "utf8"));

/** Seconds of a tone, or of a faint noise. */
let seed = 1;
const random = () => ((seed = (seed * 16807) % 2147483647) / 2147483647) * 2 - 1;
const sound = (seconds, level, rate = 48000) =>
  Float32Array.from({ length: Math.round(seconds * rate) }, (_, i) =>
    0.001 * random() + level * Math.sin((2 * Math.PI * 200 * i) / rate));

function hear(listener, samples) {
  for (let at = 0; at < samples.length; at += 2048) {
    if (listener.push(samples.slice(at, at + 2048))) return at / listener.rate;
  }
  return null;
}

/** What a FLAC file of ours holds: a decoder for its fixed predictors only. */
function unflac(bytes) {
  let at = 0;
  const bit = () => (bytes[at >> 3] >> (7 - (at++ & 7))) & 1;
  const get = (n) => {
    let v = 0;
    for (let i = 0; i < n; i++) v = v * 2 + bit();
    return v;
  };
  const int = (n) => ((v) => (v >= 2 ** (n - 1) ? v - 2 ** n : v))(get(n));
  assert.equal(get(32), 0x664c6143);
  get(32 + 80);
  const rate = get(20);
  get(8);
  const total = get(36);
  get(128);
  const out = [];
  while (out.length < total) {
    assert.equal(get(16), 0xfff8);
    get(16);
    let lead = 0;
    while (bit()) lead++;
    get(lead ? 7 - lead + 8 * (lead - 1) : 7);
    const size = get(16) + 1;
    get(8);
    const order = (get(8) >> 1) & 7;
    const s = [];
    for (let i = 0; i < order; i++) s.push(int(16));
    get(2);
    const split = get(4);
    for (let p = 0; p < 1 << split; p++) {
      const k = get(4);
      for (let i = p ? 0 : order; i < size >> split; i++) {
        let q = 0;
        while (!bit()) q++;
        const v = q * 2 ** k + get(k);
        const e = v % 2 ? -(v + 1) / 2 : v / 2;
        const [a = 0, b = 0, c = 0, d = 0] = s.slice(-4).reverse();
        s.push(e + [0, a, 2 * a - b, 3 * a - 3 * b + c, 4 * a - 6 * b + 4 * c - d][order]);
      }
    }
    at = (at + 7) & ~7;
    get(16);
    for (const x of s) out.push(x);
  }
  return { rate, samples: out };
}

test("a phrase is found between two silences", () => {
  const listener = new Listener({ rate: 48000 });
  const over = hear(listener, new Float32Array([...sound(2, 0), ...sound(0.8, 0.2), ...sound(0.5, 0), ...sound(0.6, 0.2), ...sound(3, 0)]));
  // The pause inside it does not end it; a second of silence does.
  assert.ok(over > 4.8 && over < 5.1, String(over));
  const seconds = listener.phrase().length / 48000;
  assert.ok(seconds > 3 && seconds < 3.3, String(seconds));
  assert.ok(Math.abs(listener.room + 65) < 2, String(listener.room));
});

test("a short word before a pause is kept", () => {
  const listener = new Listener({ rate: 48000 });
  hear(listener, new Float32Array([...sound(2, 0), ...sound(0.08, 0.2), ...sound(0.35, 0), ...sound(0.6, 0.2), ...sound(3, 0)]));
  // Both words, the pause between them and the room on each side.
  const phrase = listener.phrase();
  const first = phrase.findIndex((x) => Math.abs(x) > 0.1) / 48000;
  const last = phrase.findLastIndex((x) => Math.abs(x) > 0.1) / 48000;
  assert.ok(last - first > 1 && last - first < 1.1, `${first} to ${last}`);
});

test("what seems wrong with a phrase", () => {
  const read = (level, seconds) => {
    const listener = new Listener({ rate: 48000 });
    hear(listener, new Float32Array([...sound(1, 0), ...sound(seconds, level), ...sound(2, 0)]));
    return listener.problem("cavalier f trois".length);
  };
  assert.equal(read(0.2, 0.9), null);
  assert.equal(read(0.2, 0.3), "short");
  assert.equal(read(0.004, 0.9), "faint");
  assert.equal(read(1, 0.9), "tooLoud");
});

test("a click is not a phrase, nor is the room", () => {
  const listener = new Listener({ rate: 48000 });
  assert.equal(hear(listener, new Float32Array([...sound(1, 0), ...sound(0.03, 0.5), ...sound(4, 0)])), null);
  assert.equal(listener.heard, false);
});

test("the microphone's try", () => {
  assert.ok(Math.abs(noise(sound(1, 0), 48000) + 65) < 2);
  assert.equal(verdict({ floor: -65, voice: -25, peak: 0.3 }), "good");
  assert.equal(verdict({ floor: -65, voice: -50, peak: 0.01 }), "far");
  assert.equal(verdict({ floor: -65, voice: -5, peak: 1 }), "loud");
  assert.equal(verdict({ floor: -30, voice: -20, peak: 0.3 }), "noisy");
});

test("FLAC gives back every sample", () => {
  const extremes = Float32Array.from({ length: 5000 }, (_, i) => (i % 3 ? 1 : -1));
  for (const samples of [sound(1.3, 0.4, RATE), sound(0.5, 0, RATE), extremes, new Float32Array(9000), new Float32Array([0.5])]) {
    const file = flac(samples);
    const back = unflac(file);
    assert.equal(back.rate, RATE);
    assert.deepEqual(back.samples, Array.from(samples, (x) => Math.round(x * 32767) + 0));
  }
  const speech = sound(5, 0.1, RATE);
  assert.ok(flac(speech).length < speech.length * 1.2, "smaller than a WAV");
});

test("every language has the same lines and texts", () => {
  assert.deepEqual(Object.keys(NAMES).sort(), Object.keys(LINES).sort());
  const shape = (x) => (Array.isArray(x) ? x.map(shape) : typeof x === "object" ? Object.fromEntries(Object.entries(x).map(([k, v]) => [k, shape(v)])) : typeof x);
  const marks = (x) => (JSON.stringify(x).match(/\{\w+\}/g) ?? []).join();
  for (const code of Object.keys(NAMES)) {
    assert.deepEqual(shape(TEXTS[code]), shape(TEXTS.en), code);
    for (const key in TEXTS.en) assert.equal(marks(TEXTS[code][key]), marks(TEXTS.en[key]), `${code} ${key}`);
    for (const list of LISTS) assert.equal(script(LINES[code], list).length, 89, code);
  }
});

test("how a line is said, and its file's name", () => {
  const { digits } = LINES.fr;
  assert.equal(said("dame Charlie 5", digits), "dame Charlie cinq");
  assert.equal(said("cavalier g f3", digits), "cavalier g f trois");
  assert.equal(said("petit roque", digits), "");
  assert.equal(slug("Läufer schlägt Echo 4"), "laufer-schlagt-echo-4");
  assert.equal(slug("où est la dame ?"), "ou-est-la-dame");
});

test("the files to send", () => {
  const lines = script(LINES.fr, "B");
  const session = { language: "fr", list: "B", nickname: "Père Noël" };
  const make = (size, limit) => archives({ session, lines, sounds: lines.map(() => new Uint8Array(size)), agreement: "oui" }, limit);
  const [one, ...none] = make(1000, 1e7);
  assert.equal(one.name, "fr-pere-noel-B.zip");
  assert.equal(none.length, 0);
  const text = new TextDecoder("latin1").decode(one.bytes);
  for (const name of ["session.json", "agreement.txt", "001-roi.flac", "089-silence.flac"]) assert.ok(text.includes(`fr-pere-noel-B/${name}`), name);
  const several = make(1000, 50_000);
  assert.ok(several.length > 1 && several.every(({ bytes }) => bytes.length <= 50_000));
  assert.equal(several[1].name, "fr-pere-noel-B-2.zip");
});
