import { openVoice } from "./api.js";
import { Refusal } from "./errors.js";

const maxSeconds = 600;

/** Inspect the compressed stream before asking Web Audio for a full PCM buffer.
 * @param {Blob} blob @param {AbortSignal} signal */
async function duration(blob, signal) {
  const url = URL.createObjectURL(blob);
  try {
    const audio = new Audio();
    audio.preload = "metadata";
    await new Promise((resolve, reject) => {
      signal.throwIfAborted();
      signal.onabort = () => reject(signal.reason);
      audio.onloadedmetadata = resolve;
      audio.onerror = () => reject(new Refusal("speech-card-failed"));
      audio.src = url;
    });
    if (!(audio.duration > 0 && audio.duration <= maxSeconds))
      throw new Refusal("speech-card-failed");
    return audio.duration;
  } finally {
    signal.onabort = null;
    URL.revokeObjectURL(url);
  }
}

/** @param {string} pack @param {AbortSignal} signal */
async function load(pack, signal) {
  const response = await openVoice(pack, "index", signal);
  const index = await response.json().catch((cause) => {
    throw new Refusal("speech-index", { cause });
  });
  if (
    index?.version !== 1 ||
    !index.clips ||
    typeof index.clips !== "object" ||
    Array.isArray(index.clips)
  )
    throw new Refusal("speech-index");
  /** @type {Map<string, {offset:number, length:number} | null>} */
  const clips = new Map();
  for (const [key, span] of Object.entries(index.clips)) {
    if (!Array.isArray(span) || span.length !== 2 || !span.every(Number.isSafeInteger))
      throw new Refusal("speech-index");
    const [start, end] = span;
    if (start < 0 || end < start || end - start > 30000 || end > maxSeconds * 1000)
      throw new Refusal("speech-index");
    if (end > start) clips.set(key, { offset: start / 1000, length: (end - start) / 1000 });
    else clips.set(key, null);
  }
  if (!clips.size) throw new Refusal("speech-index");
  const blob = await (await openVoice(pack, "sound", signal)).blob();
  const seconds = await duration(blob, signal);
  // A full pack at the phone's output rate would take three times as much memory.
  const decoder = new OfflineAudioContext(1, 1, 16000);
  const buffer = await decoder.decodeAudioData(await blob.arrayBuffer());
  signal.throwIfAborted();
  if (buffer.numberOfChannels !== 1 || Math.abs(buffer.duration - seconds) > 1)
    throw new Refusal("speech-card-failed");
  return { clips, buffer };
}

export class Voice {
  context = new window.AudioContext();
  gain = this.context.createGain();
  stop = new AbortController();
  next = 0;
  loading = true;

  /** @param {string} pack @param {() => void} interrupted */
  constructor(pack, interrupted) {
    this.gain.connect(this.context.destination);
    const signal = this.stop.signal;
    const timeout = setTimeout(interrupted, 30000);
    // Resume in the tap handler, before the first network round trip.
    this.ready = Promise.all([load(pack, signal), this.context.resume()])
      .then(([sound]) => {
        signal.throwIfAborted();
        this.loading = false;
        this.context.onstatechange = () => {
          if (this.context.state !== "running" && !signal.aborted) interrupted();
        };
        return sound;
      })
      .finally(() => clearTimeout(timeout));
  }

  close() {
    this.stop.abort();
    this.context.close().catch((error) => console.warn(error));
  }

  /** @param {number} level */
  set volume(level) {
    this.gain.gain.value = level;
  }

  /** @param {string[]} keys @param {()=>void} [finished] */
  async play(keys, finished) {
    const { clips, buffer } = await this.ready;
    this.stop.signal.throwIfAborted();
    const ctx = this.context;
    if (ctx.state !== "running" || this.next - ctx.currentTime > 8)
      throw new Refusal("speech-failed");
    let last;
    for (const key of keys) {
      const span = clips.get(key);
      if (span === null) continue;
      if (
        !span ||
        span.offset >= buffer.duration ||
        span.offset + span.length > buffer.duration + 0.02
      )
        throw new Refusal("speech-index");
      last = ctx.createBufferSource();
      last.buffer = buffer;
      last.connect(this.gain);
      const when = Math.max(this.next, ctx.currentTime);
      last.start(when, span.offset, span.length);
      this.next = when + span.length + 0.08;
    }
    if (!last) throw new Refusal("speech-index");
    if (finished)
      last.onended = () => {
        if (ctx.state === "running") finished();
      };
  }
}
