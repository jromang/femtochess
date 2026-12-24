// The sound of the page, without the browser: hearing where a phrase starts and ends, and writing
// it as FLAC (lossless, half the size of a WAV). Mono, samples from -1 to 1.

/** The rate the recordings are kept at: speech recognition's. */
export const RATE = 16000;

const db = (power) => 10 * Math.log10(power + 1e-12);

/** Finds a phrase in the sound that comes. `floor` is the room's noise in dBFS; `silence`, how
 * long the reader stops before the phrase is over; times in seconds. */
export class Listener {
  constructor({ rate, floor = -60, silence = 1, before = 0.6, after = 0.6 }) {
    this.rate = rate;
    this.silence = silence;
    // A short first word ("fou"), then a pause, is not yet a voice; and the breath of a last "t"
    // or "k", too faint to be one, comes after it.
    this.before = before;
    this.after = after;
    this.levels = [];
    this.level = Math.max(-55, Math.min(-25, floor + 12));
    this.chunks = [];
    this.length = 0;
    this.from = null; // where the voice starts and was last heard, in samples
    this.to = null;
    this.loud = 0;
    this.last = -100;
    this.peak = 0;
  }

  /** Takes a block of samples; whether the phrase is over. */
  push(block) {
    this.chunks.push(block);
    let power = 0;
    let peak = 0;
    for (const x of block) {
      power += x * x;
      peak = Math.max(peak, Math.abs(x));
    }
    this.last = db(power / block.length);
    this.levels.push(this.last);
    const start = this.length;
    this.length += block.length;
    if (this.last > this.level) {
      this.loud += block.length;
      this.peak = Math.max(this.peak, peak);
      // A click is not a voice: it must last a tenth of a second.
      this.start ??= start;
      if (this.loud >= 0.1 * this.rate) {
        this.from ??= this.start;
        this.to = this.length;
      }
    } else if (this.from === null && start - (this.start ?? start) > 0.3 * this.rate) {
      this.start = undefined;
      this.loud = 0;
    }
    return this.from !== null && this.length - this.to >= this.silence * this.rate;
  }

  /** The room's noise in what was heard, in dBFS: for the next phrase. A fifth of the time is
   * quieter, so that a door or a word does not count. */
  get room() {
    const levels = [...this.levels].sort((a, b) => a - b);
    return levels[Math.floor(levels.length / 5)] ?? -100;
  }

  /** Whether a voice was heard. */
  get heard() {
    return this.from !== null;
  }

  /** What seems wrong with the phrase: "tooLoud", "faint", "short" for its `length` in letters,
   * or nothing. The fastest reader so far takes 0.036 s a letter. */
  problem(length) {
    if (this.peak >= 0.985) return "tooLoud";
    const loud = this.levels.filter((level) => level > this.level).sort((a, b) => a - b);
    if (!loud.length || loud[Math.floor(loud.length * 0.9)] < -42) return "faint";
    return this.loud / this.rate < 0.028 * length ? "short" : null;
  }

  /** The seconds listened so far. */
  get seconds() {
    return this.length / this.rate;
  }

  /** The phrase, with a little of the room on each side; everything if no voice was heard. */
  phrase() {
    const all = joined(this.chunks, this.length);
    if (!this.heard) return all;
    const samples = (seconds) => Math.round(seconds * this.rate);
    return all.slice(Math.max(0, this.from - samples(this.before)), Math.min(this.length, this.to + samples(this.after)));
  }
}

/** The blocks end to end. */
export function joined(chunks, length = chunks.reduce((n, c) => n + c.length, 0)) {
  const all = new Float32Array(length);
  let at = 0;
  for (const chunk of chunks) {
    all.set(chunk, at);
    at += chunk.length;
  }
  return all;
}

/** The noise of a room, in dBFS: the level it is under half the time. */
export function noise(samples, rate) {
  const size = Math.round(rate / 50);
  const levels = [];
  for (let at = 0; at + size <= samples.length; at += size) {
    let power = 0;
    for (let i = at; i < at + size; i++) power += samples[i] * samples[i];
    levels.push(db(power / size));
  }
  levels.sort((a, b) => a - b);
  return levels[levels.length >> 1] ?? -100;
}

/** What the microphone's try says: "good", "loud", "far" or "noisy". */
export function verdict({ floor, voice, peak }) {
  if (peak >= 0.99) return "loud";
  if (floor > -35) return "noisy";
  if (voice < -45) return "far";
  return voice - floor < 15 ? "noisy" : "good";
}

// FLAC: 16 bits, mono, blocks of 4096 samples, each with the best of its five fixed predictors
// and one Rice parameter for each 256 samples.

const BLOCK = 4096;

class Bits {
  constructor(size) {
    this.bytes = new Uint8Array(size);
    this.at = 0; // in bits
  }

  put(value, count) {
    if (this.at + count > this.bytes.length * 8) {
      const more = new Uint8Array(this.bytes.length * 2);
      more.set(this.bytes);
      this.bytes = more;
    }
    for (let i = count - 1; i >= 0; i--) {
      if (Math.floor(value / 2 ** i) & 1) this.bytes[this.at >> 3] |= 0x80 >> (this.at & 7);
      this.at++;
    }
  }

  rice(value, k) {
    const folded = value < 0 ? -2 * value - 1 : 2 * value;
    let ones = Math.floor(folded / 2 ** k);
    for (; ones >= 32; ones -= 32) this.put(0, 32);
    this.put(1, ones + 1);
    if (k) this.put(folded % 2 ** k, k);
  }

  align() {
    this.at = (this.at + 7) & ~7;
    return this.bytes.subarray(0, this.at >> 3);
  }
}

function crc(bytes, width, polynomial) {
  const top = 1 << (width - 1);
  const mask = 2 ** width - 1;
  let c = 0;
  for (const byte of bytes) {
    c ^= byte << (width - 8);
    for (let k = 0; k < 8; k++) c = (c & top ? (c << 1) ^ polynomial : c << 1) & mask;
  }
  return c;
}

const signed = (value, bits) => (value < 0 ? value + 2 ** bits : value);

/** A frame's number, as UTF-8 writes a character's. */
function numbered(bits, n) {
  if (n < 0x80) return bits.put(n, 8);
  if (n < 0x800) return bits.put(0xc080 | ((n >> 6) << 8) | (n & 63), 16);
  bits.put(0xe0 | (n >> 12), 8);
  bits.put(0x80 | ((n >> 6) & 63), 8);
  bits.put(0x80 | (n & 63), 8);
}

function frame(samples, index, rate) {
  const n = samples.length;
  const bits = new Bits(2 * n + 64);
  bits.put(0xfff8, 16);
  bits.put(0x7, 4); // the block's size, in 16 bits after the frame's number
  bits.put(0, 4); // the rate is the stream's
  bits.put(0x08, 8); // mono, 16 bits
  numbered(bits, index);
  bits.put(n - 1, 16);
  bits.put(crc(bits.bytes.subarray(0, bits.at >> 3), 8, 0x07), 8);

  // The predictor whose differences are the smallest.
  let best = null;
  let residual = Array.from(samples);
  for (let order = 0; order <= 4 && order < n; order++) {
    const sum = residual.slice(order).reduce((s, x) => s + Math.abs(x), 0);
    if (!best || sum < best.sum) best = { order, sum, residual };
    residual = residual.map((x, i) => (i > order ? x - residual[i - 1] : x));
  }
  const { order } = best;
  bits.put((8 | order) << 1, 8);
  for (let i = 0; i < order; i++) bits.put(signed(samples[i], 16), 16);
  const split = n === BLOCK ? 4 : 0;
  bits.put(0, 2);
  bits.put(split, 4);
  const size = n >> split;
  for (let part = 0; part < 1 << split; part++) {
    const from = part ? part * size : order;
    const values = best.residual.slice(from, (part + 1) * size);
    const mean = values.reduce((s, x) => s + Math.abs(x), 0) / Math.max(1, values.length);
    const k = Math.min(14, Math.max(0, Math.ceil(Math.log2(mean + 1e-9))));
    bits.put(k, 4);
    for (const x of values) bits.rice(x, k);
  }
  const body = bits.align();
  const check = crc(body, 16, 0x8005);
  const out = new Uint8Array(body.length + 2);
  out.set(body);
  out.set([check >> 8, check & 255], body.length);
  return out;
}

/** `samples` as a FLAC file. */
export function flac(samples, rate = RATE) {
  const pcm = Int16Array.from(samples, (x) => Math.round(Math.max(-1, Math.min(1, x)) * 32767));
  const head = new Bits(42);
  head.put(0x664c6143, 32); // "fLaC"
  head.put(0x80, 8); // the only block of metadata: the stream's
  head.put(34, 24);
  head.put(BLOCK, 16);
  head.put(BLOCK, 16);
  head.put(0, 24);
  head.put(0, 24);
  head.put(rate, 20);
  head.put(0, 3);
  head.put(15, 5);
  head.put(pcm.length, 36);
  const parts = [head.bytes]; // its MD5 left at zero: unknown
  for (let i = 0; i * BLOCK < pcm.length; i++) {
    parts.push(frame(pcm.subarray(i * BLOCK, (i + 1) * BLOCK), i, rate));
  }
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const part of parts) {
    out.set(part, at);
    at += part.length;
  }
  return out;
}
