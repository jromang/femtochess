#!/usr/bin/env python3
"""Synthetic voices for the voice commands' model (#104), from Google Cloud Text-to-Speech.

    python3 synth.py KEY OUT --plan            # what every language would take of the budget
    python3 synth.py KEY OUT --try fr          # ten moves, ten voices, to listen to
    python3 synth.py KEY OUT --make fr [de …]  # the lines of these languages, with every voice

KEY is a file that holds the API key. OUT/LANGUAGE/VOICE/… gets a WAV file a line (24 kHz), and
OUT/sources.jsonl a line for each: what is said, by which voice, from which service and when, so
that a source can be taken out of the training. A file already there is not asked for again, and
nothing is asked for beyond what a month gives for nothing.

Google now and then answers a very short word ("oui", "ja", "e") with silence: it is asked again,
written otherwise, and a silent file already there is made again.

Each voice says every word and command, and its own MOVES moves drawn from all those that can be
said: the more different moves the better.
"""

import argparse
import base64
import json
import random
import re
import sys
import time
import urllib.error
import urllib.request
from array import array
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import Lock
from typing import Any

API = "https://texttospeech.googleapis.com/v1/"
LINES = Path(__file__).parent.parent / "installer/voice/lines.json"
RATE = 24_000
# What a month gives for nothing, in characters, by kind of voice, and how much of it is used at
# most. The other kinds are left out: Studio's have a price, Standard's sound like machines.
FREE = {"Chirp3-HD": 1_000_000, "Neural2": 1_000_000, "Wavenet": 4_000_000}
SHARE = 0.9
# The moves each voice says.
MOVES = 200
# Asked for at the same time; Google says when it is too many a minute, and it waits.
TOGETHER = 6
# The countries whose accents are heard: a number is so many women and as many men, of the latest
# voices; None, every voice of every kind. The latest voices are the same thirty people in every
# country: each speaks for one country only, those with a number served first.
COUNTRIES = {
    "fr": {"fr-CA": 1, "fr-FR": None},
    "en": {"en-AU": 1, "en-IN": 1, "en-GB": 6, "en-US": None},
    "de": {"de-DE": None},
    "nl": {"nl-BE": 2, "nl-NL": None},
    "es": {"es-US": 3, "es-ES": None},
    "it": {"it-IT": None},
}
# How a word is written, one try after another, until it is heard.
WAYS = ("{}", "{} !", "« {} »", "{}.", "{} !", "« {} »", "{}", "{} !")
# Under this, on 1, the loudest of a file is silence: a voice's is over 0.1.
SILENT = 0.04
RADIO = ["Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel"]


# A name, a country and a gender.
Voice = tuple[str, str, str]


def key(path: str) -> str:
    data = Path(path).read_bytes()
    encoding = "utf-16" if data[:2] in (b"\xff\xfe", b"\xfe\xff") else "utf-8-sig"
    return data.decode(encoding).strip()


def ask(secret: str, method: str, body: dict | None = None) -> dict[str, Any]:
    request = urllib.request.Request(
        API + method,
        data=json.dumps(body).encode() if body else None,
        headers={"X-Goog-Api-Key": secret, "Content-Type": "application/json"},
    )
    for wait in (2, 8, 30, 60, 60, 120, None):
        try:
            with urllib.request.urlopen(request, timeout=60) as answer:
                return json.load(answer)
        except urllib.error.HTTPError as error:
            told = json.loads(error.read() or b"{}").get("error", {})
            if error.code in (429, 500, 503) and wait:
                time.sleep(wait)
                continue
            raise RuntimeError(
                f"Google: {error.code} {told.get('status')}: {told.get('message')}"
            ) from error
        except (urllib.error.URLError, TimeoutError, ConnectionError):
            if not wait:
                raise
            time.sleep(wait)
    raise AssertionError("the last try returns or raises")


def kind(name: str) -> str | None:
    return next((k for k in FREE if k in name), None)


def priced(name: str) -> str:
    """The kind of a voice that was chosen: one of FREE's."""
    sort = kind(name)
    if sort is None:
        raise ValueError(f"{name}: a kind of voice without a price")
    return sort


def spoken(text: str, digits: list[str]) -> str:
    """ "cavalier f3" as it is said: "cavalier F trois"."""
    # A file's letter: before its digit, before a square ("knight g f3") or alone; not a word.
    text = re.sub(r"\b[a-h](?=[1-8]\b| [a-h][1-8]\b|$)", lambda m: m[0].upper(), text)
    return (
        re.sub(r"([A-H])?([1-8])", lambda m: f"{m[1] or ''} {digits[int(m[2]) - 1]}", text)
        .replace("  ", " ")
        .strip()
    )


def is_silent(wav: bytes) -> bool:
    """Whether nothing is heard in a WAV file of Google's (16 bits, one channel)."""
    at = wav.find(b"data") + 8
    samples = array("h", wav[at : at + (len(wav) - at) // 2 * 2])
    return max((abs(s) for s in samples), default=0) < SILENT * 32768


def choose(found: list[dict], language: str) -> list[Voice]:
    """The language's voices: (name, country, gender)."""
    chosen, heard = [], set()
    for country, count in COUNTRIES[language].items():
        for sort in FREE if count is None else ["Chirp3-HD"]:
            for gender in ("FEMALE", "MALE"):
                voices = sorted(
                    v["name"]
                    for v in found
                    if country in v["languageCodes"]
                    and v["ssmlGender"] == gender
                    and kind(v["name"]) == sort
                )
                random.Random(f"{country}-{sort}-{gender}").shuffle(voices)
                # "fr-FR-Chirp3-HD-Leda" and "fr-CA-Chirp3-HD-Leda" are one person.
                people = [v for v in voices if sort != "Chirp3-HD" or v.split("-")[-1] not in heard]
                people = people[:count]
                heard |= {v.split("-")[-1] for v in people if sort == "Chirp3-HD"}
                chosen += [(v, country, gender) for v in people]
    return chosen


def texts(lines: dict[str, list[str]], voice: str) -> list[str]:
    """What a voice says: every word, command and "Femto", and its own moves."""
    pieces = lines["words"][:6]
    takes = lines["words"][30]
    squares = [f + d for f in "abcdefgh" for d in "12345678"]
    squares += [f"{r} {d}" for r in RADIO for d in "12345678"]
    moves = [
        f"{piece}{' ' + takes if take else ''} {square}"
        for piece in pieces[:5]
        for take in (0, 1)
        for square in squares
    ] + squares
    chosen = random.Random(f"moves-{voice}").sample(moves, MOVES)
    return list(dict.fromkeys(lines["words"] + lines["commands"] + lines["femto"] + chosen))


def used(out: Path) -> dict[str, int]:
    """The characters asked for this month, by kind of voice."""
    month, total = time.strftime("%Y-%m"), dict.fromkeys(FREE, 0)
    path = out / "sources.jsonl"
    for line in path.read_text().splitlines() if path.exists() else []:
        source = json.loads(line)
        if source.get("date", "").startswith(month):
            total[priced(source["voice"])] += len(source["said"])
    return total


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("key")
    parser.add_argument("out", type=Path)
    what = parser.add_mutually_exclusive_group(required=True)
    what.add_argument("--plan", action="store_true")
    what.add_argument("--try", dest="trial", choices=COUNTRIES)
    what.add_argument("--make", nargs="+", choices=COUNTRIES)
    options = parser.parse_args()
    secret = key(options.key)
    everything = json.loads(LINES.read_text())
    found = ask(secret, "voices")["voices"]
    languages = list(COUNTRIES) if options.plan else options.make or [options.trial]

    todo, total = [], used(options.out)
    print("already asked for this month:", total)
    for language in languages:
        lines = everything[language]
        voices = choose(found, language)
        if options.trial:
            latest = [v for v in voices if kind(v[0]) == "Chirp3-HD"]
            voices = [v for g in ("FEMALE", "MALE") for v in latest if v[2] == g][
                :: max(1, len(latest) // 10)
            ][:10]
        asked, files = dict.fromkeys(FREE, 0), 0
        for i, voice in enumerate(voices):
            said_by = texts(lines, voice[0])
            for text in [said_by[-1 - i]] if options.trial else said_by:
                name = re.sub(r"\W+", "-", text.lower()).strip("-") + ".wav"
                path = options.out / language / voice[0] / name
                if not path.exists() or is_silent(path.read_bytes()):
                    said = spoken(text, lines["digits"])
                    todo.append((text, said, voice, path))
                    asked[priced(voice[0])] += len(said)
                    files += 1
        people = len({v[0].split("-")[-1] if kind(v[0]) == "Chirp3-HD" else v[0] for v in voices})
        women = sum(v[2] == "FEMALE" for v in voices)
        by_country = {c: sum(v[1] == c for v in voices) for c in COUNTRIES[language]}
        print(
            f"{language}: {len(voices)} voices ({people} people, {women} women) {by_country}; "
            f"{files} files; characters {asked}"
        )
        for name, count in asked.items():
            total[name] += count
    for name, count in total.items():
        print(
            f"{name}: {count:,} of {FREE[name]:,} characters for nothing ({count / FREE[name]:.0%})"
        )
        if count > SHARE * FREE[name]:
            sys.exit(f"{name}: too many for this month")
    if options.plan:
        return
    lock, done, start = Lock(), 0, time.time()

    def make(job: tuple[str, str, Voice, Path]) -> None:
        nonlocal done
        text, said, (name, country, gender), path = job
        for way in WAYS:
            answer = ask(
                secret,
                "text:synthesize",
                {
                    "input": {"text": way.format(said)},
                    "voice": {"name": name, "languageCode": country},
                    "audioConfig": {"audioEncoding": "LINEAR16", "sampleRateHertz": RATE},
                },
            )
            wav = base64.b64decode(answer["audioContent"])
            if not is_silent(wav):
                break
        else:
            print(f"still silent: {path}", flush=True)
            return
        source = {
            "file": str(path.relative_to(options.out)),
            "text": text,
            "said": said,
            "voice": name,
            "gender": gender,
            "date": time.strftime("%Y-%m-%d"),
            "source": "Google Cloud Text-to-Speech",
        }
        with lock:
            path.parent.mkdir(parents=True, exist_ok=True)
            part = path.with_suffix(".part")
            part.write_bytes(wav)
            with open(options.out / "sources.jsonl", "a") as f:
                f.write(json.dumps(source, ensure_ascii=False) + "\n")
            part.rename(path)
            done += 1
            if options.trial:
                print(f"  {said:32} {name} ({gender.lower()})")
            elif done % 250 == 0:
                rate = done / (time.time() - start)
                left = (len(todo) - done) / rate / 60
                print(f"{done}/{len(todo)}, {rate:.1f} a second, {left:.0f} min left", flush=True)

    with ThreadPoolExecutor(TOGETHER) as pool:
        try:
            for _ in pool.map(make, todo):
                pass
        except Exception as error:
            pool.shutdown(cancel_futures=True)
            sys.exit(f"stopped after {done} files: {error}")
    print(f"{done} files made")


if __name__ == "__main__":
    main()
