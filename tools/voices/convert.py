"""Turns PicoChess's voices into FemtoChess's voice packs.

    uv run convert.py --work DIR --out DIR [--voices nl-dirkjan,en-al] [--jobs 2] [--no-pico]

PicoChess (https://github.com/JohanSjoblom/picochess) says the moves with recordings of people:
talker/voices/<lang>/<voice>/<name>.ogg, a word or a message a file (Ogg Vorbis). A FemtoChess
voice pack (crates/audio/src/voice.rs) is one Ogg Opus stream holding every clip end to end,
GAP_MS apart, and a JSON index of each clip's start and end in milliseconds: <lang>-<voice>.opus
and .json, in voices/ on the card. Run by hand (it needs ffmpeg with libopus and soxr); the packs
it writes are never committed. The steps:

1. Download PicoChess at COMMIT (one tarball from GitHub) into WORK, once.
2. Read every clip with ffmpeg: mono, resampled to 24 kHz (soxr), high-passed at HIGHPASS_HZ.
3. Find the recordings voices share under one name: PicoChess copied some voices' clips into
   others (Christina's English words into Dmitri's and Maurice's folders, one speaker's tutor
   words into every voice of a language, English messages into the Spanish and French ones...).
4. Clean each clip: brought to one loudness (TARGET_DB of RMS over its loud part, its peak at most
   PEAK_DB), trimmed of its silence (below GATE_DB under its loudest 10 ms), MARGIN kept, faded.
5. Make every clip id of FemtoChess from PicoChess's clips (RECIPES): a square is its file's clip
   then its rank's, JOIN_MS apart, as one word; a promotion is `promote` then the piece; ends follow
   PicoChess's talker ("material", then "draw"); ids PicoChess has no clip for take a substitute or
   are empty (they say nothing). Each clip gets LEAD_PAD_MS and TAIL_PAD_MS of silence, so that the
   words of a sentence are WORD_MS apart.
6. Keep every other clip of the voice as `pico.<name>` (its PicoChess name, lower case), for later
   use: the device's messages, the tutor's phrases and words (`t_*`); but not the voice's comments
   (COMMENTS: the jokes, poems and remarks PicoChess's talker picks at random), nor, in a voice of
   another language, a recording an English voice has too (PicoChess's English stand-ins), unless
   it is a sound (SOUNDS). Same sounds share one range of the stream.
7. Write the pack: the clips end to end, GAP_MS apart, encoded by libopus at 24 kbit/s (voip) as
   rookstudio's packs are, and the index: our format (version 1), plus the voice's name, its gender
   (from the median pitch of its own words and comments, or where the pitch is unclear from the
   spacing of its formants; GENDERS where that is wrong), the clips whose recording another pack
   has too (`shared`: perhaps another speaker), and its source. `checked` is true: people recorded
   the words in their language, and PicoChess has said them for years.
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import wave
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

sys.path.append(str(Path(__file__).resolve().parents[1]))
from femtotools import checkout

PICOCHESS = "https://github.com/JohanSjoblom/picochess"
COMMIT = "827653a1cfe2187cfa7cb3dd8682ade2a56ef792"
VOICES_PATH = "talker/voices"

RATE = 24_000  # the packs' rate, as the player decodes them
HIGHPASS_HZ = 70  # rumble and hum below the voice
GAP_MS = 120  # silence between two clips of a pack (the decoder's pre-roll is 80 ms)
TARGET_DB = -18.0  # loudness: RMS of a clip's loud part, in dBFS (rookstudio's packs: -17 to -19)
ACTIVE_DB = 20.0  # its loud part: the 10 ms frames within this of its loudest
PEAK_DB = -1.0  # no clip peaks above this
GATE_DB = 40.0  # silence: below this under the loudest 10 ms (or near the noise)
LEAD_MARGIN_MS = 20  # kept before a word's sound (soft consonants)
TAIL_MARGIN_MS = 40  # kept after it (its decay)
FADE_MS = 8  # fade in and out of each cut
JOIN_MS = 30  # a square's file to its rank: one word
WORD_MS = 160  # one word to the next of a sentence
SENTENCE_MS = 400  # one sentence to the next ("Insufficient material. Draw.")
LEAD_PAD_MS = 20  # silence a clip starts with
TAIL_PAD_MS = WORD_MS - LEAD_PAD_MS - LEAD_MARGIN_MS - TAIL_MARGIN_MS  # and ends with
OPUS = ["-c:a", "libopus", "-b:a", "24k", "-application", "voip"]

# The voices made into packs: (language, PicoChess's folder) -> the name shown.
VOICES = {
    ("nl", "christina"): "Christina",
    ("nl", "dirkjan"): "Dirk-Jan",
    ("nl", "henri"): "Henri",
    ("en", "al"): "Al",
    ("en", "boris"): "Boris",
    ("en", "christina"): "Christina",
    ("en", "daniel"): "Daniel",
    ("en", "james"): "James",
    ("en", "oldman"): "Old Man",
    ("de", "christina"): "Christina",
    ("de", "gust"): "Gust",
    ("de", "janniclas"): "Jan",
    ("es", "christina"): "Christina",
    ("es", "santiago"): "Santiago",
    ("fr", "christina"): "Christina",
    ("it", "christina"): "Christina",
    ("it", "luigi"): "Luigi",
}

# The voices left out, and why.
LEFT_OUT = {
    ("en", "glados"): "imitates a fictional character",
    ("en", "hal9000"): "imitates a fictional character",
    ("en", "beeper"): "beeps, not speech",
    ("en", "dmitri_pico"): "English Christina's words with Dmitri's comments",
    ("en", "maurice_pico"): "English Christina's words with Maurice's comments",
    # Two speakers in one sentence: some of their words are another voice's recordings.
    ("en", "dmitri"): "its check, mate, promotion, en passant and ends are English Christina's",
    (
        "en",
        "maurice",
    ): "its castling kingside, promotion, en passant and ends are English Christina's",
    ("de", "young_man"): "its promotion and ends are German Christina's",
}

# The voices' comments: PicoChess's talker says one now and then, at random, after a move or an
# event (`f_<group><n>.ogg`: f_newgame, f_cmove, f_poem, f_chat...): left out of the packs.
COMMENTS = "f_"

# Clips that are sounds, not speech (a chime, a buzz), the same in every voice.
SOUNDS = {"set_pieces_sound", "picotutor_notify"}

# The voices whose gender the measure gets wrong: Jan-Niclas's voice is high (222 Hz), but he is a
# man.
GENDERS = {("de", "janniclas"): "m"}

# PicoChess's file names that are misspelt in some voices, and the name their clip is kept under
# (when the voice has no clip of that name).
MISSPELT = {"gane_result_unknown": "game_result_unknown", "altmoves_on.ogg": "altmoves_on"}

FILES = "abcdefgh"
RANKS = "12345678"
PIECES = {"K": "king", "Q": "queen", "R": "rook", "B": "bishop", "N": "knight"}


# A language and PicoChess's folder.
Voice = tuple[str, str]
# Clip names, and the milliseconds of silence between two.
Recipe = list[str | int]
# For each voice and clip name, the other voices with the same recording.
Shared = dict[Voice, dict[str, list[Voice]]]


def recipes() -> dict[str, list[Recipe]]:
    """Each clip id of FemtoChess, and how to make it: alternatives, the first a voice has all the
    clips of wins. An alternative is PicoChess's clip names, with the silence between two of them
    in milliseconds; an empty one says nothing."""
    r: dict[str, list[Recipe]] = {}
    for f in FILES:
        for k in RANKS:
            for form in ("mid", "end"):
                r[f"sq.{f}{k}.{form}"] = [[f, JOIN_MS, k]]
    for f in FILES:
        r[f"file.{f}"] = [[f]]
    for k in RANKS:
        r[f"rank.{k}"] = [[k]]
    for p, word in PIECES.items():
        r[f"piece.{p}"] = [[word]]
    r["takes"] = [["takes"]]
    for form in ("mid", "end"):
        r[f"castle_short.{form}"] = [["castlekingside"]]
        r[f"castle_long.{form}"] = [["castlequeenside"]]
        r[f"en_passant.{form}"] = [["enpassant"], ["en passant"]]
        # PicoChess says a promotion as its SAN reads, "e8 promote queen".
        for p in "QRBN":
            r[f"promo.{p}.{form}"] = [["promote", WORD_MS, PIECES[p]]]
    r["check"] = [["check"]]
    r["mate"] = [["checkmate"]]
    r["white_wins"] = [["whitewins"]]
    r["black_wins"] = [["blackwins"]]
    r["draw"] = [["draw"]]
    r["stalemate"] = [["stalemate"]]
    # As PicoChess's talker says them: the reason, then "draw".
    r["material"] = [["material", SENTENCE_MS, "draw"], ["draw"]]
    r["repetition"] = [["repetition", SENTENCE_MS, "draw"], ["draw"]]
    # PicoChess says "time lost" then who wins; a resignation, only who wins.
    for side in ("white", "black"):
        r[f"{side}_time"] = [["timelost"], []]
        r[f"{side}_resigns"] = [[]]
    # No clip of PicoChess says these.
    r["fifty"] = [["draw"]]
    r["agreed"] = [["draw"]]
    r["minute"] = [[]]
    r["seconds"] = [[]]
    return r


def all_clip_ids() -> list[str]:
    """Every clip id that crates/audio/src/voice.rs (`all_clip_ids`) can ask for."""
    ids = [f"sq.{f}{k}.{form}" for f in FILES for k in RANKS for form in ("mid", "end")]
    ids += [f"file.{f}" for f in FILES] + [f"rank.{k}" for k in RANKS]
    ids += [f"piece.{p}" for p in "KQRBN"] + ["takes"]
    ids += [
        f"{s}.{form}"
        for s in ("castle_short", "castle_long", "en_passant")
        for form in ("mid", "end")
    ]
    ids += [f"promo.{p}.{form}" for p in "QRBN" for form in ("mid", "end")]
    ids += [
        "check",
        "mate",
        "white_wins",
        "black_wins",
        "draw",
        "white_resigns",
        "black_resigns",
        "white_time",
        "black_time",
        "stalemate",
        "material",
    ]
    return ids


def download(work: str) -> str:
    """PicoChess's voices at COMMIT, in WORK/picochess-<commit>/talker/voices (downloaded once)."""
    root = checkout(PICOCHESS, COMMIT, Path(work) / f"picochess-{COMMIT[:12]}", only=VOICES_PATH)
    return str(root / VOICES_PATH)


def decode(path: str) -> np.ndarray:
    """A clip as float samples at RATE, mono, high-passed; empty if ffmpeg cannot read it."""
    out = subprocess.run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-nostdin",
            "-i",
            path,
            "-af",
            f"aresample=resampler=soxr,highpass=f={HIGHPASS_HZ}",
            "-ac",
            "1",
            "-ar",
            str(RATE),
            "-f",
            "f32le",
            "-",
        ],
        capture_output=True,
        check=False,
    ).stdout
    return np.frombuffer(out, dtype=np.float32)


def clip_names(folder: str) -> dict[str, str]:
    """A voice's clips: its PicoChess name (lower case, spelt right) -> its file."""
    names = {}
    stems = {f[:-4].strip().lower() for f in os.listdir(folder) if f.endswith(".ogg")}
    for f in sorted(os.listdir(folder)):
        if not f.endswith(".ogg"):
            continue
        name = f[:-4].strip().lower()
        if MISSPELT.get(name) not in (None, *stems):
            name = MISSPELT[name]
        # A name twice (Checkmate.ogg and checkmate.ogg): the one spelt as the talker asks.
        if name not in names or f[:-4] == name:
            names[name] = os.path.join(folder, f)
    return names


def frames_db(x: np.ndarray, frame: int = RATE // 100) -> np.ndarray:
    """The level of each 10 ms of `x`, in dBFS."""
    n = len(x) // frame
    if n == 0:
        return np.array([-200.0])
    power = np.mean(x[: n * frame].reshape(n, frame) ** 2, axis=1)
    return 10 * np.log10(power + 1e-20)


class Clip:
    """A recording, brought to TARGET_DB, and where its sound is (above the gate)."""

    def __init__(self, x: np.ndarray) -> None:
        db = frames_db(x)
        loudest = float(db.max())
        if len(x) == 0 or loudest < -90:
            self.x, self.start, self.end = np.zeros(0), 0, 0
            return
        active = db > loudest - ACTIVE_DB
        level = 10 * np.log10(np.mean(10 ** (db[active] / 10)))
        peak = 20 * np.log10(np.max(np.abs(x)) + 1e-20)
        gain = min(TARGET_DB - level, PEAK_DB - peak)
        self.x = (x * 10 ** (gain / 20)).astype(np.float32)
        # Silence: under the gate, or near the clip's own noise (if it has some quiet part).
        noise = float(np.percentile(db, 10))
        gate = max(loudest - GATE_DB, min(noise + 8, loudest - ACTIVE_DB))
        loud = np.nonzero(db > gate)[0]
        frame = RATE // 100
        self.start, self.end = int(loud[0]) * frame, min(len(x), (int(loud[-1]) + 1) * frame)

    def cut(self, lead: int, tail: int) -> np.ndarray:
        """Its sound with `lead` and `tail` samples around it, faded in and out."""
        s = self.x[max(0, self.start - lead) : self.end + tail].copy()
        fade = min(len(s) // 2, RATE * FADE_MS // 1000)
        if fade > 0:
            ramp = np.linspace(0.0, 1.0, fade)
            s[:fade] *= ramp
            s[-fade:] *= ramp[::-1]
        return s


def ms(n: int) -> int:
    return RATE * n // 1000


def assemble(parts: Recipe, clips: dict[str, Clip]) -> np.ndarray:
    """The sound of a recipe's alternative: its clips, the silence between two as it says."""
    out = [np.zeros(ms(LEAD_PAD_MS))]
    names = [p for p in parts if isinstance(p, str)]
    gaps = [p for p in parts if isinstance(p, int)]
    for i, name in enumerate(names):
        before = gaps[i - 1] if i > 0 else None
        after = gaps[i] if i < len(gaps) else None
        lead = LEAD_MARGIN_MS if before is None else min(LEAD_MARGIN_MS, before // 2)
        tail = TAIL_MARGIN_MS if after is None else min(TAIL_MARGIN_MS, after // 2)
        out.append(clips[name].cut(ms(lead), ms(tail)))
        if after is not None:
            out.append(np.zeros(ms(after - tail - min(LEAD_MARGIN_MS, after // 2))))
    out.append(np.zeros(ms(TAIL_PAD_MS)))
    return np.concatenate(out) if names else np.zeros(0)


def pitch(sounds: list[np.ndarray]) -> tuple[float, float]:
    """The median pitch of the voiced speech in `sounds` (at RATE), in Hz, and the share of its loud
    frames that are voiced: autocorrelation of 40 ms frames at 8 kHz, 60-400 Hz, the shortest lag
    near the best (no octave below)."""
    f0, frames = [], 0
    n, hop, lo, hi = 320, 80, 8000 // 400, 8000 // 60
    window = np.hanning(n)
    for x in sounds:
        y = np.convolve(x, np.ones(3) / 3, mode="same")[::3]
        if len(y) < n:
            continue
        starts = range(0, len(y) - n, hop)
        energy = np.array([np.dot(y[s : s + n], y[s : s + n]) for s in starts])
        floor = energy.max() / 10 ** (ACTIVE_DB / 10)
        for s, e in zip(starts, energy):
            if e < floor:
                continue
            frames += 1
            f = y[s : s + n] * window
            ac = np.fft.irfft(np.abs(np.fft.rfft(f, 2 * n)) ** 2)[:n]
            ac = ac / (ac[0] + 1e-20)
            seg = ac[lo : hi + 1]
            best = float(seg.max())
            if best < 0.5:
                continue
            peaks = [
                i
                for i in range(1, len(seg) - 1)
                if seg[i] >= seg[i - 1] and seg[i] >= seg[i + 1] and seg[i] > 0.85 * best
            ]
            k = peaks[0] if peaks else int(seg.argmax())
            f0.append(8000 / (lo + k))
    return (float(np.median(f0)) if f0 else 0.0), len(f0) / max(frames, 1)


def formant_spacing(sounds: list[np.ndarray]) -> float:
    """The median spacing of the first four formants in `sounds` (at RATE), in Hz: a vocal tract's
    length (about 1000 Hz for a man's 17 cm, 1300 Hz for a woman's 13 cm). LPC of 30 ms frames at
    12 kHz, formants of bandwidth under 400 Hz, spacing fitted to F_i = (2i - 1) / 2 x spacing."""
    rate, order = RATE // 2, 14
    n = rate * 30 // 1000
    window = np.hamming(n)
    weights = np.array([(2 * i + 1) / 2 for i in range(4)])
    found = []
    for x in sounds:
        y = np.asarray(x[::2], dtype=np.float64)
        y = np.append(y[:1], y[1:] - 0.97 * y[:-1])
        starts = range(0, len(y) - n, n // 2)
        energy = np.array([np.dot(y[s : s + n], y[s : s + n]) for s in starts])
        for s, e in zip(starts, energy):
            if e < energy.max() / 30:
                continue
            f = y[s : s + n] * window
            r = np.correlate(f, f, "full")[n - 1 : n + order]
            a, err = np.zeros(order + 1), r[0]
            a[0] = 1.0
            for i in range(1, order + 1):  # Levinson-Durbin
                if err <= 0:
                    break
                k = -(r[i] + np.dot(a[1:i], r[i - 1 : 0 : -1])) / err
                a[1 : i + 1] += k * np.concatenate((a[i - 1 : 0 : -1], [1.0]))
                err *= 1 - k * k
            if err <= 0:
                continue
            formants = sorted(
                np.angle(z) * rate / (2 * np.pi)
                for z in np.roots(a)
                if np.imag(z) > 0 and -np.log(abs(z)) * rate / np.pi < 400
            )
            formants = [f for f in formants if f > 200][:4]
            if len(formants) == 4:
                found.append(float(np.dot(formants, weights) / np.dot(weights, weights)))
    return float(np.median(found)) if found else 0.0


def gender(sounds: list[np.ndarray]) -> tuple[str, dict[str, float]]:
    """`m` or `f` for the voice of `sounds`, and why: its pitch when clear (under 160 Hz, over
    190 Hz, most of its speech voiced), else its formants' spacing (over 1200 Hz: a woman's)."""
    f0, voiced = pitch(sounds)
    spacing = formant_spacing(sounds)
    if voiced >= 0.3 and f0 < 160:
        g = "m"
    elif voiced >= 0.3 and f0 >= 190:
        g = "f"
    else:
        g = "f" if spacing >= 1200 else "m"
    return g, {
        "pitch_hz": round(f0),
        "voiced": round(voiced, 2),
        "formant_spacing_hz": round(spacing),
    }


def same_recording(x: np.ndarray, y: np.ndarray) -> bool:
    """`x` and `y` (at RATE) are one recording, perhaps encoded twice: their cross-correlation."""
    x, y = x[::3], y[::3]
    if len(x) == 0 or len(y) == 0:
        return False
    m = 1 << int(np.ceil(np.log2(len(x) + len(y))))
    c = np.fft.irfft(np.fft.rfft(x, m) * np.conj(np.fft.rfft(y, m)), m)
    return float(np.max(np.abs(c)) / (np.linalg.norm(x) * np.linalg.norm(y) + 1e-20)) > 0.95


def shared_recordings(root: str, voices: list[Voice], jobs: int) -> Shared:
    """For each voice and clip name (not the comments f_*), the voices that have the same recording
    under that name, or under its misspelt or right spelling: {(lang, voice): {name: [(lang, voice)...]}}.
    Kept in WORK once found."""
    cache = os.path.join(
        os.path.dirname(os.path.dirname(os.path.dirname(root))), f"shared-{COMMIT[:12]}.json"
    )
    if os.path.exists(cache):
        with open(cache, encoding="utf-8") as f:
            found = json.load(f)
        return {
            tuple(v.split("/")): {
                n: [tuple(o.split("/")) for o in others] for n, others in names.items()
            }
            for v, names in found.items()
        }
    files = {v: clip_names(os.path.join(root, *v)) for v in voices}
    todo = [
        (v, n, p) for v, names in files.items() for n, p in names.items() if not n.startswith("f_")
    ]
    print(
        f"reading {len(todo)} clips of {len(voices)} voices to find the recordings they share",
        flush=True,
    )
    with ThreadPoolExecutor(jobs) as pool:
        audio = dict(zip([(v, n) for v, n, _ in todo], pool.map(lambda t: decode(t[2]), todo)))
    shared = {v: {} for v in voices}
    spelt = {n: MISSPELT.get(n, n) for _, n, _ in todo}
    for name in sorted(set(spelt.values())):
        groups = []
        for v, n in ((v, n) for v in voices for n in sorted(spelt) if spelt[n] == name):
            x = audio.get((v, n))
            if x is None or len(x) == 0:
                continue
            for g in groups:
                if same_recording(audio[g[0]], x):
                    g.append((v, n))
                    break
            else:
                groups.append([(v, n)])
        for g in groups:
            for v, n in g:
                elsewhere = sorted({w for w, _ in g if w != v})
                if elsewhere:
                    shared[v][n] = elsewhere
    with open(cache, "w", encoding="utf-8") as f:
        json.dump(
            {
                "/".join(v): {n: ["/".join(o) for o in others] for n, others in names.items()}
                for v, names in shared.items()
            },
            f,
            indent=1,
        )
    return shared


def wav(path: str, x: np.ndarray) -> None:
    pcm = np.clip(np.round(x * 32767), -32768, 32767).astype("<i2")
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(pcm.tobytes())


def make_pack(
    root: str, voice: Voice, shared: Shared, out: str, jobs: int, keep_pico: bool = True
) -> dict:
    """Writes <out>/<lang>-<voice>.opus and .json; what it made, for the summary."""
    lang, folder = voice
    name = f"{lang}-{folder}"
    files = clip_names(os.path.join(root, lang, folder))
    keys = sorted(files)
    with ThreadPoolExecutor(jobs) as pool:
        raw = dict(zip(keys, pool.map(lambda k: decode(files[k]), keys)))
    unreadable = sorted(k for k, x in raw.items() if len(x) == 0)
    clips = {k: Clip(x) for k, x in raw.items() if len(x) > 0}
    del raw
    digest = {
        k: hashlib.sha256(np.asarray(c.x, dtype=np.float32).tobytes()).hexdigest()
        for k, c in clips.items()
    }
    others = shared.get(voice, {})
    # The same recording in another pack: perhaps another speaker's.
    in_packs = {n: [o for o in os_ if o in VOICES] for n, os_ in others.items()}
    in_packs = {n: os_ for n, os_ in in_packs.items() if os_}

    # FemtoChess's ids.
    sounds, index, made, shared_ids, used = [], {}, {}, [], set()
    placed = {}  # a sound's key -> its range

    def place(key: tuple, sound: np.ndarray) -> tuple[int, int]:
        if key not in placed:
            at = sum(len(s) for s in sounds)
            sounds.append(sound)
            sounds.append(np.zeros(ms(GAP_MS)))
            placed[key] = (round(at * 1000 / RATE), round((at + len(sound)) * 1000 / RATE))
        return placed[key]

    for cid, alternatives in recipes().items():
        for parts in alternatives:
            names = [p for p in parts if isinstance(p, str)]
            if all(n in clips for n in names):
                break
        else:
            raise SystemExit(f"{name}: no clip for {cid} ({alternatives})")
        made[cid] = parts
        used.update(names)
        if not names:
            index[cid] = [0, 0]
            continue
        key = tuple(digest[p] if isinstance(p, str) else p for p in parts)
        index[cid] = list(place(key, assemble(parts, clips)))
        if any(n in in_packs for n in names):
            shared_ids.append(cid)

    # PicoChess's other clips.
    dropped, comments_left_out = [], 0
    if keep_pico:
        for n in keys:
            if n in used or n not in clips:
                continue
            if n.startswith(COMMENTS):
                comments_left_out += 1
                continue
            if lang != "en" and n not in SOUNDS and any(o[0] == "en" for o in others.get(n, [])):
                dropped.append(n)
                continue
            pid = f"pico.{n.replace(' ', '_')}"
            index[pid] = list(place((digest[n],), assemble([n], clips)))
            if n in in_packs:
                shared_ids.append(pid)

    # The voice's gender, from its own words (those no other voice has, if there are enough) and
    # comments.
    words = [
        n
        for n in list(FILES) + list(RANKS) + list(PIECES.values()) + ["takes", "check", "draw"]
        if n in clips
    ]
    own = [n for n in words if n not in others]
    comments = [n for n in keys if n.startswith(COMMENTS) and n in clips][:40]
    heard = (own if len(own) >= 8 else words) + comments
    voice_gender, measured = gender([clips[n].x[clips[n].start : clips[n].end] for n in heard])
    voice_gender = GENDERS.get(voice, voice_gender)

    stream = np.concatenate(sounds)
    os.makedirs(out, exist_ok=True)
    opus = os.path.join(out, f"{name}.opus")
    with tempfile.TemporaryDirectory() as tmp:
        w = os.path.join(tmp, f"{name}.wav")
        wav(w, stream)
        subprocess.run(
            [
                "ffmpeg",
                "-v",
                "error",
                "-nostdin",
                "-y",
                "-i",
                w,
                "-ac",
                "1",
                *OPUS,
                "-map_metadata",
                "-1",
                opus,
            ],
            check=True,
        )
    meta = {
        "version": 1,
        "language": lang,
        "voice": folder,
        "name": VOICES[voice],
        "gender": voice_gender,
        "checked": True,
        "gap_ms": GAP_MS,
        "source": {
            "project": "PicoChess",
            "url": PICOCHESS,
            "commit": COMMIT,
            "path": f"{VOICES_PATH}/{lang}/{folder}",
        },
        "shared": sorted(shared_ids),
        "clips": index,
    }
    with open(os.path.join(out, f"{name}.json"), "w", encoding="utf-8") as f:
        json.dump(meta, f, ensure_ascii=False, indent=0, sort_keys=True)
        f.write("\n")
    missing = [cid for cid in all_clip_ids() if cid not in index]
    if missing:
        raise SystemExit(f"{name}: lacks {missing}")
    return {
        "name": name,
        "display": VOICES[voice],
        "gender": meta["gender"],
        **measured,
        "seconds": round(len(stream) / RATE, 1),
        "opus_bytes": os.path.getsize(opus),
        "json_bytes": os.path.getsize(os.path.join(out, f"{name}.json")),
        "clips": len(index),
        "pico": sum(1 for k in index if k.startswith("pico.")),
        "fallbacks": {cid: parts for cid, parts in made.items() if parts != recipes()[cid][0]},
        "shared": sorted(
            {n for parts in made.values() for n in parts if isinstance(n, str) and n in in_packs}
        ),
        "pico_shared": sum(1 for k in shared_ids if k.startswith("pico.")),
        "dropped": dropped,
        "comments_left_out": comments_left_out,
        "unreadable": unreadable,
    }


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument(
        "--work", required=True, help="a folder outside the repository for PicoChess's files"
    )
    ap.add_argument("--out", required=True, help="where the packs go")
    ap.add_argument("--voices", default="", help="only these packs (en-al,nl-dirkjan)")
    ap.add_argument("--jobs", type=int, default=2, help="ffmpeg processes at once")
    ap.add_argument(
        "--no-pico", action="store_true", help="only FemtoChess's ids, not PicoChess's other clips"
    )
    args = ap.parse_args()
    root = download(os.path.expanduser(args.work))
    every = sorted(
        (lang, v)
        for lang in os.listdir(root)
        if os.path.isdir(os.path.join(root, lang))
        for v in os.listdir(os.path.join(root, lang))
    )
    unknown = [v for v in every if v not in VOICES and v not in LEFT_OUT]
    if unknown:
        print(f"voices neither kept nor left out: {unknown}", file=sys.stderr)
    wanted = [v for v in VOICES if not args.voices or f"{v[0]}-{v[1]}" in args.voices.split(",")]
    shared = shared_recordings(root, every, args.jobs)
    summary = []
    for v in wanted:
        s = make_pack(
            root, v, shared, os.path.expanduser(args.out), args.jobs, keep_pico=not args.no_pico
        )
        print(json.dumps(s, ensure_ascii=False), flush=True)
        summary.append(s)
    for v, why in LEFT_OUT.items():
        print(f"left out {v[0]}-{v[1]}: {why}")
    with open(
        os.path.join(os.path.expanduser(args.out), "summary.json"), "w", encoding="utf-8"
    ) as f:
        json.dump(summary, f, ensure_ascii=False, indent=1)


if __name__ == "__main__":
    sys.exit(main())
