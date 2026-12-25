"""What a run leaves besides the firmware's log: its sound, its frames, its card."""

import array
import os
import pathlib
import re
import shutil
import subprocess
import wave


def heard(sound: pathlib.Path, out: pathlib.Path) -> float:
    """The recorded I2S's non-silent stretches (20 ms blocks), as 16-bit mono: their seconds."""
    if not sound.exists() or sound.stat().st_size < 100:
        return 0.0
    kept = array.array("h")
    with wave.open(str(sound)) as w:
        rate, channels, width = w.getframerate(), w.getnchannels(), w.getsampwidth()
        if width not in (2, 4):
            return 0.0
        while frames := w.readframes(rate // 50):
            samples = array.array("i" if width == 4 else "h", frames)[0::channels]
            if width == 4:
                samples = array.array("h", (s >> 16 for s in samples))
            if max(map(abs, samples), default=0) > 64:
                kept.extend(samples)
    with wave.open(str(out), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(kept.tobytes())
    return len(kept) / rate


def pitch(path: pathlib.Path) -> float | None:
    """The pitch (Hz) of the first 0.5 s heard, from its rising zero crossings."""
    if not path.exists():
        return None
    with wave.open(str(path)) as w:
        rate = w.getframerate()
        samples = array.array("h", w.readframes(rate // 2))
    if len(samples) < rate // 4:
        return None
    rises = [i for i in range(1, len(samples)) if samples[i - 1] < 0 <= samples[i]]
    if len(rises) < 2:
        return None
    return (len(rises) - 1) * rate / (rises[-1] - rises[0])


def frame_after(out: pathlib.Path, ms: int | None, name: str) -> str | None:
    """The first frame drawn after the log line at `ms` of emulated time (the screen is drawn in
    the same tick), copied as `tutor-frames/NAME.png`."""
    if ms is None:
        return None
    for frame in sorted((out / "frames").glob("frame-*ms.png")):
        m = re.search(r"-(\d+)ms\.png$", frame.name)
        if m and int(m.group(1)) > ms:
            (out / "tutor-frames").mkdir(exist_ok=True)
            shutil.copy(frame, out / "tutor-frames" / f"{name}.png")
            return f"tutor-frames/{name}.png ({frame.name})"
    return None


def frame_count(out: pathlib.Path) -> str | None:
    """How many frames the screen showed."""
    frames = len(list((out / "frames").glob("*.png")))
    return f"{frames} PNG" if frames else None


def card_file(out: pathlib.Path, path: str, folder: str = "card-files") -> bytes | None:
    """The card's file `path`, copied into `folder`: its bytes, if the card has it."""
    target = out / folder / path
    target.parent.mkdir(parents=True, exist_ok=True)
    copied = subprocess.run(
        ["mcopy", "-o", "-i", str(out / "card.img"), f"::/{path}", str(target)],
        env=dict(os.environ, MTOOLS_SKIP_CHECK="1"),
        capture_output=True,
        check=False,
    )
    return target.read_bytes() if copied.returncode == 0 else None


def read_games(out: pathlib.Path) -> str | None:
    """The PGN files the firmware wrote to the card."""
    listing = subprocess.run(
        ["mdir", "-b", "-i", str(out / "card.img"), "::/games"],
        capture_output=True,
        text=True,
        env=dict(os.environ, MTOOLS_SKIP_CHECK="1"),
        check=False,
    )
    saved = []
    for path in listing.stdout.split():
        if not path.lower().endswith(".pgn"):
            continue
        name = pathlib.PurePosixPath(path).name
        text = (card_file(out, f"games/{name}", ".") or b"").decode(errors="replace")
        moves = " ".join(line for line in text.splitlines() if line and not line.startswith("["))
        saved.append(f"{name}: {moves[:160]}")
    return " | ".join(saved) or None
