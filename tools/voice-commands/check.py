# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy"]
# ///
"""Judges recordings of the voice commands (#104): the room's noise, the voice's level above it,
what is cut or clipped, line by line.

    uv run check.py RECORDING…

RECORDING is a ZIP of the web page (FLAC, 16 kHz) or a folder of the board's recorder
(`voice/001` on its card: WAV, two microphones, the first one judged, the second compared).
"""

import io
import json
import sys
import wave
import zipfile
from collections.abc import Callable, Sequence
from pathlib import Path

import numpy as np

# What reads one sound: its rate, and its samples by time and microphone.
Reader = Callable[[bytes], tuple[int, np.ndarray]]


def db(power: np.ndarray) -> np.ndarray:
    return 10 * np.log10(np.asarray(power) + 1e-12)


def read_wav(data: bytes) -> tuple[int, np.ndarray]:
    with wave.open(io.BytesIO(data)) as f:
        raw = np.frombuffer(f.readframes(f.getnframes()), np.uint8)
        width, channels, rate = f.getsampwidth(), f.getnchannels(), f.getframerate()
    # Each sample at the top of 32 bits, whatever its width.
    wide = np.zeros((raw.size // width, 4), np.uint8)
    wide[:, 4 - width :] = raw.reshape(-1, width)
    return rate, wide.view("<i4").reshape(-1, channels) / 2**31


def read_flac(data: bytes) -> tuple[int, np.ndarray]:
    """The page's FLAC files (audio.js): mono, 16 bits, fixed predictors, Rice partitions."""
    bits = np.unpackbits(np.frombuffer(data, np.uint8))
    ones = np.append(np.flatnonzero(bits), bits.size)
    powers = 1 << np.arange(40, dtype=np.int64)[::-1]
    at = 0

    def get(n: int) -> int:
        nonlocal at
        at += n
        return int(bits[at - n : at] @ powers[40 - n :]) if n else 0

    def signed(n: int) -> int:
        value = get(n)
        return value - (1 << n) if value >> (n - 1) else value

    if data[:4] != b"fLaC":
        raise ValueError("not a FLAC file")
    at = 32 + 32 + 80
    rate = get(20)
    if get(3) != 0 or get(5) != 15:
        raise ValueError("not one of the page's FLAC files")
    total = get(36)
    at += 128  # its MD5, left at zero
    out = []
    while len(out) < total:
        if get(16) != 0xFFF8:
            raise ValueError("a FLAC frame of another kind")
        get(16)
        lead = 0
        while get(1):
            lead += 1
        get(7 - lead + 8 * (lead - 1) if lead else 7)
        size = get(16) + 1
        get(8)
        order = get(8) >> 1 & 7
        x = [signed(16) for _ in range(order)]
        get(2)
        split = get(4)
        residual = []
        for part in range(1 << split):
            k = get(4)
            for _ in range((size >> split) - (0 if part else order)):
                one = int(ones[np.searchsorted(ones, at)])
                high = one - at
                at = one + 1
                value = high << k | get(k)
                residual.append(-(value + 1 >> 1) if value & 1 else value >> 1)
        for e in residual:
            a, b, c, d = ([0, 0, 0, 0] + x)[:-5:-1]
            x.append(e + (0, a, 2 * a - b, 3 * a - 3 * b + c, 4 * a - 6 * b + 4 * c - d)[order])
        out += x
        at = (at + 7 & ~7) + 16
    return rate, np.array(out)[:, None] / 2**15


def files(path: Path) -> tuple[Sequence[tuple[str, bytes, Reader]], dict]:
    """Each sound's name and bytes, and what is told of the recording."""
    if path.is_dir():
        about = json.loads((path / "about.json").read_text())
        sounds = [(f.stem, f.read_bytes(), read_wav) for f in sorted(path.glob("*.wav"))]
        return sounds, about
    with zipfile.ZipFile(path) as z:
        names = sorted(z.namelist())
        about = json.loads(z.read(next(n for n in names if n.endswith("session.json"))))
        about.pop("lines", None)
        sounds = [(Path(n).stem, z.read(n), read_flac) for n in names if n.endswith(".flac")]
        return sounds, about


def levels(samples: np.ndarray, rate: int) -> np.ndarray:
    """The level of each 20 ms, in dBFS."""
    size = rate // 50
    blocks = samples[: samples.size // size * size].reshape(-1, size)
    return db((blocks**2).mean(axis=1))


def hum(samples: np.ndarray, rate: int) -> list[tuple[int, float]]:
    """The loudest pure tones of a silence: (Hz, dBFS), those 15 dB over what surrounds them."""
    size = rate
    if samples.size < 2 * size:
        return []
    window = np.hanning(size)
    blocks = samples[: samples.size // size * size].reshape(-1, size) * window
    power = (np.abs(np.fft.rfft(blocks)) ** 2).mean(axis=0) * 2 / (window.sum() ** 2)
    around = np.array([np.median(power[max(0, i - 25) : i + 26]) for i in range(power.size)])
    tones = [i for i in np.argsort(-power)[:200] if i > 20 and power[i] > 30 * around[i]]
    kept = []
    for i in tones:
        if all(abs(i - j) > 3 for j in kept):
            kept.append(i)
    return [(int(i), float(db(power[i]))) for i in kept[:6]]


def judge(path: Path) -> None:
    sounds, about = files(path)
    print(f"\n{path}\n  {json.dumps(about, ensure_ascii=False)}")
    found, floors, seconds, second = [], [], 0, []
    silence = None
    for name, data, read in sounds:
        rate, samples = read(data)
        first = samples[:, 0]
        seconds += first.size / rate
        if name.endswith("silence"):
            silence = (rate, samples)
            continue
        by_20_ms = levels(first, rate)
        if by_20_ms.size < 10:
            found.append((name, "almost empty"))
            continue
        floor, voice = np.percentile(by_20_ms, [5, 95])
        floors.append((floor, voice))
        if samples.shape[1] > 1:
            second.append(np.percentile(levels(samples[:, 1], rate), 95) - voice)
        # The voice at the very start or end: the phrase may be cut.
        edge = floor + 0.5 * (voice - floor)
        problems = [
            text
            for text, wrong in (
                ("clipped", np.abs(first).max() > 0.985),
                ("quiet", voice < -45),
                ("noisy", voice - floor < 15),
                ("cut at the start", by_20_ms[:3].max() > edge),
                ("cut at the end", by_20_ms[-3:].max() > edge),
                (
                    "long for a line",
                    first.size > 8 * rate and not name.endswith("texte") and int(name[:3]) != 88,
                ),
            )
            if wrong
        ]
        if problems:
            found.append((name, ", ".join(problems)))
    floor, voice = np.median(np.array(floors), axis=0)
    print(
        f"  {len(sounds)} sounds, {seconds:.0f} s; voice {voice:.1f} dBFS, room {floor:.1f} dBFS: "
        f"{voice - floor:.0f} dB between them"
    )
    if second:
        print(f"  the second microphone: {np.median(second):+.1f} dB beside the first")
    if silence:
        rate, samples = silence
        each = [f"{np.median(levels(samples[:, c], rate)):.1f}" for c in range(samples.shape[1])]
        tones = ", ".join(f"{f} Hz {level:.0f}" for f, level in hum(samples[:, 0], rate))
        print(f"  the silence: {' and '.join(each)} dBFS; tones: {tones or 'none'}")
    print(f"  {len(found)} lines to look at" + "".join(f"\n    {n}: {p}" for n, p in found))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    for argument in sys.argv[1:]:
        judge(Path(argument))
