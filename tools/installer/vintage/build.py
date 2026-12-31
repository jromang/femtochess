"""Build the static museum from the installer release and measured hardware runs."""

import argparse
import csv
import json
import re
import shutil
import subprocess
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any

import before_manifest

sys.path.append(str(Path(__file__).resolve().parents[2]))
from femtotools import MACHINES, machines

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
RESULTS = ROOT / "tools/vintage/rv32/corep4x"
MOVES = ("b1a3", "g2g4")
SURVEY = RESULTS / "survey-2026-12-23.csv"
ADDITIONS = RESULTS / "p4-364-repeat.csv"


def benchmarks(source: Path) -> dict[str, list[float]]:
    """Use a single CoreP4X run for both openings. Keep full precision for sorting."""
    trials = defaultdict(dict)
    with source.open(newline="") as stream:
        for row in csv.DictReader(stream):
            key, move = row["set"], row["played"]
            if move not in MOVES or move in trials[key]:
                raise ValueError(f"Unexpected or duplicate opening for {key}: {move}")
            if key == "turochamp":
                # No guest clock. The only comparable quantity here is elapsed time.
                trials[key][move] = int(row["go_us"]) / 1000
            else:
                trials[key][move] = int(row["search_guest_us"]) / int(row["search_wall_us"])
    for key, moves in trials.items():
        if set(moves) != set(MOVES) or min(moves.values()) <= 0:
            raise ValueError(f"Invalid or incomplete measurements for {key}")
    return {key: [moves[m] for m in MOVES] for key, moves in trials.items()}


def translations() -> tuple[dict[str, str], dict[str, dict[str, dict[str, str]]]]:
    # Keep language names and picker order in sync with the firmware.
    source = (ROOT / "crates/i18n/src/lib.rs").read_text()
    languages = dict(re.findall(r'code: "([a-z]+)",\s+name: "([^"]+)"', source))
    if "en" not in languages:
        raise ValueError("Missing default language in firmware locale list")
    locales = {
        lang: json.loads((HERE / "locales" / f"{lang}.json").read_text()) for lang in languages
    }
    for lang, locale in locales.items():
        for section in ("messages", "history"):
            missing = locale[section].keys() ^ locales["en"][section].keys()
            if missing or not all(text.strip() for text in locale[section].values()):
                raise ValueError(f"{lang} has incomplete {section} translations: {missing}")
    return languages, locales


def descriptions(raw: str) -> dict[str, str]:
    """Resolve whole-message aliases shared by several editions of a program."""
    entries = dict(re.findall(r"^vintage-about-([\w-]+) = (.+)$", raw, re.M))
    for key in entries:
        seen = {key}
        text = entries[key]
        while ref := re.fullmatch(r"\{\s*vintage-about-([\w-]+)\s*\}", text):
            target = ref[1]
            if target in seen or target not in entries:
                raise ValueError(f"Invalid vintage description reference from {key} to {target}")
            seen.add(target)
            text = entries[target]
        entries[key] = re.sub(
            r"(?:, (?:from your ROM|depuis votre ROM|aus Ihrem ROM|uit uw ROM|con su ROM|"
            r"dalla Sua ROM|from your archive|depuis votre archive|desde su archivo|"
            r"dal Suo archivio)| aus Ihrem Archiv| uit uw archief)$",
            "",
            text,
        )
    return entries


def catalogue(tag: str | None = None) -> dict[str, Any]:
    def read(path: str) -> str:
        if tag:
            command = ["git", "show", f"{tag}:{path}"]
            return subprocess.check_output(command, cwd=ROOT, text=True, encoding="utf-8")
        return (ROOT / path).read_text(encoding="utf-8")

    def released(path: str) -> bool:
        command = ["git", "cat-file", "-e", f"{tag}:{path}"]
        return (
            subprocess.run(command, cwd=ROOT, stderr=subprocess.DEVNULL, check=False).returncode
            == 0
        )

    manifest = MACHINES.relative_to(ROOT).as_posix()
    if tag and not released(manifest):
        programs = before_manifest.machines(read)
    else:
        programs = machines(read(manifest))
    languages, locales = translations()
    notes = {}
    for lang in languages:
        raw = read(f"crates/i18n/locales/{lang}.ftl")
        notes[lang] = descriptions(raw)

    files = defaultdict(list)
    for r in json.loads(read("tools/installer/roms.json"))["roms"]:
        files[r["set"]].append({k: r[k] for k in ("file", "size", "crc32", "sha256")})
    history = {}
    for line in (HERE / "history.txt").read_text().splitlines():
        if line and not line.startswith("#"):
            keys = line.split()
            story = {lang: locale["history"][keys[0]] for lang, locale in locales.items()}
            for key in keys:
                if key in history:
                    raise ValueError(f"Duplicate history for {key}")
                history[key] = story

    # Keep the original survey as the reference for machines it already covers.
    timings = benchmarks(ADDITIONS) | benchmarks(SURVEY)
    profiles = []
    for machine in programs:
        key, archive = machine["set"], machine["archive"]
        if archive and archive not in files:
            raise ValueError(f"Missing archive for {key}")
        about = {lang: entries[key] for lang, entries in notes.items()}
        profile: dict[str, Any] = dict(
            id=key,
            family=machine["family"],
            maker=machine["maker"],
            author=machine["author"],
            year=machine["year"],
            name=machine["name"],
            elo=machine["elo"],
            archive=archive,
            modules=machine["modules"],
            speed=[],
            about=about,
        )
        if key in timings:
            profile["callMs" if key == "turochamp" else "speed"] = timings[key]
        profiles.append(profile)

    ids = {p["id"] for p in profiles}
    if tag:
        # A published installer may predate machines in the development catalogue.
        history = {key: story for key, story in history.items() if key in ids}
    photos = json.loads((HERE / "photos.json").read_text())
    if tag:
        photos = {key: photo for key, photo in photos.items() if key in ids}
    if not (set(photos) | set(history) | {p["family"] for p in profiles}) <= ids:
        raise ValueError("Unknown machine in catalogue metadata")
    cartridges = {name for p in profiles for name in p["modules"]}
    if set(files) != {p["archive"] for p in profiles if p["archive"]} | cartridges:
        raise ValueError("Archive and cartridge coverage differs from installer")
    messages = {lang: locale["messages"] for lang, locale in locales.items()}
    return dict(
        version=tag or "main",
        profiles=profiles,
        files=files,
        history=history,
        photos=photos,
        languages=languages,
        messages=messages,
    )


def include_development(stable: dict[str, Any], current: dict[str, Any]) -> None:
    """Keep the installer's entries intact, including their archive fingerprints."""
    released = {p["id"] for p in stable["profiles"]}
    for profile in current["profiles"]:
        key = profile["id"]
        if key in released:
            continue
        stable["profiles"].append({**profile, "development": True})
        if key in current["history"]:
            stable["history"][key] = current["history"][key]
        if key in current["photos"]:
            stable["photos"][key] = current["photos"][key]
        archives = [profile["archive"], *profile["modules"]]
        for name in filter(None, archives):
            chips = current["files"][name]
            if stable["files"].setdefault(name, chips) != chips:
                raise ValueError(f"Development archive conflicts with release: {name}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag", help="Use the same stable tag as the installer")
    parser.add_argument("--out", type=Path, default=ROOT / "target/site/vintage")
    args = parser.parse_args()
    data = catalogue(args.tag)
    if args.tag:
        include_development(data, catalogue())
    args.out.mkdir(parents=True, exist_ok=True)
    for asset in ("index.html", "catalogue.js", "style.css"):
        shutil.copyfile(HERE / asset, args.out / asset)
    shutil.copyfile(SURVEY, args.out / "measurements.csv")
    shutil.copyfile(ADDITIONS, args.out / "additional.csv")
    ui = {key: data.pop(key) for key in ("languages", "messages")}
    (args.out / "messages.js").write_text(
        "export default " + json.dumps(ui, ensure_ascii=False) + ";\n"
    )
    (args.out / "catalogue.json").write_text(
        json.dumps(data, ensure_ascii=False, separators=(",", ":"))
    )
    print(
        f"{len(data['profiles'])} profiles, {len(data['files'])} sets, {len(data['photos'])} photos"
    )
