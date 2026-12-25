# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy", "soundfile"]
# ///
"""Open recordings for the voice commands' model (#104), all CC BY 4.0:

- FLEURS, people reading sentences: talk that is not for the board. "dev" to train, "test" to count
  the false alarms;
- MSWC, single words cut out of Common Voice, said by real people: only the words of the commands.

    uv run open_sounds.py OUT LANGUAGE…

The archives come from the revisions below and are checked by the hashes of open_sounds.sha256, one
at a time. Only what is of use is kept, in 16 kHz FLAC, under OUT/{talk,words}; OUT/sources.jsonl
says where each file comes from.
"""

import argparse
import io
import json
import re
import sys
import tarfile
import zlib
from collections import Counter
from collections.abc import Generator
from contextlib import contextmanager
from pathlib import Path

import numpy as np
import soundfile

sys.path.append(str(Path(__file__).resolve().parents[1]))
from femtotools import ROOT, download

LINES = ROOT / "tools/installer/voice/lines.json"
HASHES = Path(__file__).with_name("open_sounds.sha256")
RATE = 16_000
# Where the first folder of each path of HASHES is.
SOURCES = {
    "fleurs": "https://huggingface.co/datasets/google/fleurs/resolve/70bb2e84b976b7e960aa89f1c648e09c59f894dd",
    "mswc": "https://huggingface.co/datasets/MLCommons/ml_spoken_words/resolve/0bc9df68e92fd6bb54176bf7eb29e2b9e97cb218",
}
COUNTRY = {
    "fr": "fr_fr",
    "en": "en_us",
    "de": "de_de",
    "nl": "nl_nl",
    "es": "es_419",
    "it": "it_it",
}
# As many recordings of one word at most, and as many others, of any word, that are not for the board.
EACH = 1500


def archives(start: str) -> list[tuple[str, str]]:
    """The archives whose path starts so, each with its SHA-256."""
    lines = [line.split() for line in HASHES.read_text().splitlines()]
    return [(path, sha256) for sha256, path in lines if path.startswith(start)]


@contextmanager
def opened(out: Path, path: str, sha256: str) -> Generator[tarfile.TarFile]:
    """An archive, there only while it is read: hundreds of megabytes, of which little is kept."""
    source, _, name = path.partition("/")
    archive = download(f"{SOURCES[source]}/{name}", out / "archive.tar.gz", sha256)
    try:
        with tarfile.open(archive, mode="r|gz") as tar:
            yield tar
    finally:
        archive.unlink()


def read(tar: tarfile.TarFile, member: tarfile.TarInfo) -> tuple[np.ndarray, int]:
    file = tar.extractfile(member)
    if file is None:
        raise ValueError(f"{member.name}: not a file")
    return soundfile.read(io.BytesIO(file.read()))


def to_16k(sound: np.ndarray, rate: int) -> np.ndarray:
    if sound.ndim > 1:
        sound = sound[:, 0]
    if rate == RATE:
        return sound
    # In the spectrum: exact, and these files are short.
    size = round(len(sound) * RATE / rate)
    spectrum = np.fft.rfft(sound)[: size // 2 + 1]
    if len(spectrum) < size // 2 + 1:
        spectrum = np.pad(spectrum, (0, size // 2 + 1 - len(spectrum)))
    return np.fft.irfft(spectrum, size) * size / len(sound)


def keep(out: Path, path: Path, sound: np.ndarray, source: dict[str, str]) -> None:
    path = out / path
    path.parent.mkdir(parents=True, exist_ok=True)
    soundfile.write(path, np.clip(sound, -1, 1), RATE, "PCM_16")
    with open(out / "sources.jsonl", "a") as f:
        f.write(
            json.dumps({"file": str(path.relative_to(out)), **source}, ensure_ascii=False) + "\n"
        )


def talk(out: Path, language: str) -> None:
    for part in ("dev", "test"):
        folder = Path(f"talk/{language}-{part}")
        if (out / folder / "done").exists():
            continue
        seconds = 0
        [(path, sha256)] = archives(f"fleurs/data/{COUNTRY[language]}/audio/{part}.")
        with opened(out, path, sha256) as tar:
            for member in tar:
                if member.isfile() and member.name.endswith(".wav"):
                    sound, rate = read(tar, member)
                    seconds += len(sound) / rate
                    keep(
                        out,
                        folder / (Path(member.name).stem + ".flac"),
                        to_16k(sound, rate),
                        {"source": "FLEURS", "licence": "CC BY 4.0"},
                    )
        (out / folder / "done").touch()
        print(folder, f"{seconds / 3600:.1f} h", flush=True)


def wanted(language: str) -> set[str]:
    """The words of the commands, as MSWC writes them: small letters, digits in full."""
    lines = json.loads(LINES.read_text())[language]
    said = " ".join(lines["words"] + lines["commands"] + lines["digits"]).lower()
    return {w for w in re.findall(r"[^\W\d_]+", said.replace("'", " ")) if len(w) > 2}


def words(out: Path, language: str, parts: list[str]) -> None:
    want = wanted(language)
    folder = Path(f"words/{language}")
    kept = Counter(p.name for p in (out / folder).glob("*/*.flac") for p in [p.parent])
    for part in parts:
        for path, sha256 in archives(f"mswc/data/opus/{language}/{part}/"):
            name = Path(path).name
            done = out / folder / f"{part}-{name}.done"
            if done.exists():
                continue
            with opened(out, path, sha256) as tar:
                for member in tar:
                    if not member.isfile():
                        continue
                    # "…/roi/common_voice_fr_123.opus" or "roi_common_voice_fr_123.opus"
                    stem = Path(member.name).stem
                    word = (
                        Path(member.name).parent.name
                        if "common_voice" == stem[:12]
                        else stem.split("_common_voice")[0]
                    )
                    # One in a hundred of the other words teaches what is not a command.
                    other = word not in want
                    if other and hash_of(stem) % 100:
                        continue
                    group = "other" if other else word
                    if kept[group] >= EACH * (3 if other else 1):
                        continue
                    sound, rate = read(tar, member)
                    keep(
                        out,
                        folder / group / (stem + ".flac"),
                        to_16k(sound, rate),
                        {"word": word, "source": "MSWC", "licence": "CC BY 4.0"},
                    )
                    kept[group] += 1
            (out / folder).mkdir(parents=True, exist_ok=True)
            done.touch()
            print(language, part, name, sum(kept.values()), "words", flush=True)
    print(language, dict(kept.most_common()), "never:", sorted(want - set(kept)), flush=True)


def hash_of(name: str) -> int:
    return zlib.crc32(name.encode())


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("out", type=Path)
    parser.add_argument("languages", nargs="+", choices=COUNTRY)
    parser.add_argument(
        "--parts",
        nargs="+",
        choices=["dev", "test", "train"],
        default=["dev", "test"],
        help="of MSWC; train is ten times more",
    )
    options = parser.parse_args()
    options.out.mkdir(parents=True, exist_ok=True)
    for language in options.languages:
        talk(options.out, language)
        words(options.out, language, options.parts)


if __name__ == "__main__":
    main()
