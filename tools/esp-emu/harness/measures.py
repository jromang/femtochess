"""What the firmware's log, its sound and its card say after a run."""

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


def pitch(path: pathlib.Path) -> str | None:
    """The pitch of the first 0.5 s heard, from its rising zero crossings."""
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
    hz = (len(rises) - 1) * rate / (rises[-1] - rises[0])
    return f"{hz:.1f} Hz over {len(samples) / rate:.2f} s"


STEP = re.compile(r"bring-up (\d+)/19 ([^:]+): (.*)")


def logged_at(log: str, index: int) -> int | None:
    """The emulated time (ms since the boot) of the firmware's log line holding `index`."""
    start = log.rfind("\n", 0, index) + 1
    m = re.match(r"[IWE] \((\d+)\)", log[start:])
    return int(m.group(1)) if m else None


HEAP = re.compile(
    r"\((\d+)\) femtochess::tasks: ([^:\n]+): (internal RAM|PSRAM) (\d+) KB free "
    r"\(lowest (\d+) KB, largest block (\d+) KB\)"
)


def heap_marks(log: str) -> list[tuple[str, str | None]]:
    """The heap's reports: for the internal RAM and the PSRAM, the lowest free since the boot,
    the smallest largest block, and the last report."""
    marks = []
    for kind in ("PSRAM", "internal RAM"):
        reports = [
            (int(t), when, int(free), int(lowest), int(largest))
            for t, when, k, free, lowest, largest in HEAP.findall(log)
            if k == kind
        ]
        if not reports:
            marks.append((f"heap: {kind}", None))
            continue
        lowest = min(reports, key=lambda r: r[3])
        block = min(reports, key=lambda r: r[4])
        last = reports[-1]
        marks.append(
            (
                f"heap: {kind}",
                f'lowest free since the boot {lowest[3]} KB (by "{lowest[1]}", '
                f'{lowest[0] / 1000:.0f} s); smallest largest block {block[4]} KB ("{block[1]}", '
                f'{block[0] / 1000:.0f} s); last report "{last[1]}" at {last[0] / 1000:.0f} s: '
                f"{last[2]} KB free, largest block {last[4]} KB",
            )
        )
    return marks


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


def read_games(out: pathlib.Path) -> str | None:
    """The PGN files the firmware wrote to the card."""
    env = dict(os.environ, MTOOLS_SKIP_CHECK="1")
    listing = subprocess.run(
        ["mdir", "-b", "-i", str(out / "card.img"), "::/games"],
        capture_output=True,
        text=True,
        env=env,
        check=False,
    )
    files = [f for f in listing.stdout.split() if f.lower().endswith(".pgn")]
    if not files:
        return None
    (out / "games").mkdir(exist_ok=True)
    saved = []
    for f in files:
        subprocess.run(
            ["mcopy", "-o", "-i", str(out / "card.img"), f, str(out / "games")],
            env=env,
            check=False,
        )
        text = (out / "games" / pathlib.PurePosixPath(f).name).read_text(errors="replace")
        moves = " ".join(line for line in text.splitlines() if line and not line.startswith("["))
        saved.append(f"{pathlib.PurePosixPath(f).name}: {moves[:160]}")
    return " | ".join(saved)
