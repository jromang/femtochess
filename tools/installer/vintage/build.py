"""Build the static museum from the installer release and measured hardware runs."""
import argparse
import csv
import json
import re
import shutil
import subprocess
from collections import defaultdict
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
RESULTS = ROOT / "tools/vintage/rv32/corep4x"
MOVES = ("b1a3", "g2g4")


def benchmarks():
    """Update each opening with its median in the next applicable campaign."""
    speeds = defaultdict(dict)

    def update(name, *, prefix="p4-229-", **filters):
        trials = defaultdict(list)
        for suffix in ("", "-2", "-3"):
            path = RESULTS / f"{prefix}{name}{suffix}.csv"
            if suffix and not path.exists():
                continue
            with path.open(newline="") as stream:
                for r in csv.DictReader(stream):
                    if r["played"] not in MOVES or r.get("phase", "search") != "search":
                        continue
                    if any(r[k] not in choices for k, choices in filters.items()):
                        continue
                    guest = r.get("search_guest_us", r.get("guest_us"))
                    wall = r.get("search_wall_us", r.get("wall_us"))
                    if guest:
                        trials[r["set"], r["played"]].append(int(guest) / int(wall))
        if not trials:
            raise ValueError(f"No matching measurements in {name}")
        for (key, move), values in trials.items():
            speeds[key][move] = round(median(values), 4)

    for name in ("vintage", "jit68k", "linked-cpus", "classic", "chains"):
        update(name, prefix="")
    update("vintage", build={"armtest", "baseline"})
    update("tasc")
    update("cache", l2_kib={"128"})
    update("margin", build={"compare"})
    for name in ("z8", "u880", "korchnoi", "r40"):
        update(name, l2_kib={"128"})
    for name in ("maestro", "analyst", "sparc", "conchess", "milano", "saitek-dpp",
                 "conic", "cc1", "berlin24", "modular24", "genius66", "elite2265",
                 "ssapphire-openings", "elite2325", "elitev9", "chesscard"):
        update(name)
    update("cache", l2_kib={"256"})
    update("v11-r40", l2_kib={"256"})
    update("relative", mode={"latency"})
    return speeds


def modules(source):
    # Read the host -> cartridge match arms, including multi-line arrays.
    arms = source.split("match host {")[1].split("_ =>")[0]
    arms = re.sub("//.*", "", arms)
    options = {}
    for hosts, slots in re.findall(r'([\s|"\w]+)=>\s*\{?\s*&\[([^\]]+)\]', arms):
        for host in re.findall(r'"(\w+)"', hosts):
            options[host] = re.findall(r'"(\w+)"', slots)
    if set(re.findall(r'"(\w+)"', arms)) != set(options).union(*options.values()):
        raise ValueError("Unrecognised cartridge match arm")
    return options


def translations():
    # Keep language names and picker order in sync with the firmware.
    source = (ROOT / "crates/i18n/src/lib.rs").read_text()
    languages = dict(re.findall(r'code: "([a-z]+)",\s+name: "([^"]+)"', source))
    if "en" not in languages:
        raise ValueError("Missing default language in firmware locale list")
    locales = {lang: json.loads((HERE / "locales" / f"{lang}.json").read_text())
               for lang in languages}
    for lang, locale in locales.items():
        for section in ("messages", "history"):
            missing = locale[section].keys() ^ locales["en"][section].keys()
            if missing or not all(text.strip() for text in locale[section].values()):
                raise ValueError(f"{lang} has incomplete {section} translations: {missing}")
    return languages, locales


def catalogue(tag=None):
    def read(path):
        if tag:
            return subprocess.check_output(["git", "show", f"{tag}:{path}"], cwd=ROOT, text=True)
        return (ROOT / path).read_text()

    sources = read("crates/core/src/vintage.rs")
    pattern = (r'set: "(\w+)",\s+family: "(\w+)",\s+maker: "([^"]*)",\s+'
               r'author: "([^"]*)",\s+year: (\d+),\s+elo: (?:None|Some\((\d+)\)),')
    programs = re.findall(pattern, sources)
    expected = read("crates/core/src/preferences.rs").split("pub const VINTAGE:")[1].split("];")[0]
    if not programs or [r[0] for r in programs] != re.findall(r'"(\w+)"', expected):
        raise ValueError("Vintage profiles no longer match the game picker")
    text = read("crates/ui-model/src/text.rs").split("pub fn vintage_name")[1].split("\n}")[0]
    names = dict(re.findall(r'"(\w+)" => "([^"]+)"', text))
    names["turochamp"] = "Turochamp"
    languages, locales = translations()
    notes = {}
    for lang in languages:
        raw = read(f"crates/i18n/locales/{lang}.ftl")
        notes[lang] = dict(re.findall(r"^vintage-about-([\w-]+) = (.+)$", raw, re.M))

    shared = read("crates/retro/src/rom.rs").split("pub const SHARED_ARCHIVES:")[1].split("];")[0]
    aliases = dict(re.findall(r'\(\s*"(\w+)",\s*"(\w+)",', shared))
    options = modules(read("crates/retro/src/cartridge.rs"))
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

    speeds = benchmarks()
    profiles = []
    for key, family, maker, author, year, elo in programs:
        archive = None if key in ("microchess", "turochamp") else aliases.get(key, key)
        if archive and archive not in files:
            raise ValueError(f"Missing archive for {key}")
        about = {lang: re.sub(r", (?:from your ROM|depuis votre ROM|aus Ihrem ROM|"
                              r"uit uw ROM|con su ROM|dalla Sua ROM)$", "", entries[key])
                 for lang, entries in notes.items()}
        name = names[key].removesuffix(" " + year)
        speed = [speeds[key][m] for m in MOVES] if all(m in speeds[key] for m in MOVES) else []
        profiles.append(dict(id=key, family=family, maker=maker, author=author, year=int(year),
                             name=name, elo=int(elo) if elo else None, archive=archive,
                             modules=options.get(key, []), speed=speed, about=about))

    ids = {p["id"] for p in profiles}
    photos = json.loads((HERE / "photos.json").read_text())
    if not (set(options) | set(photos) | set(history) | {p["family"] for p in profiles}) <= ids:
        raise ValueError("Unknown machine in catalogue metadata")
    if set(files) != {p["archive"] for p in profiles if p["archive"]}.union(*options.values()):
        raise ValueError("Archive and cartridge coverage differs from installer")
    messages = {lang: locale["messages"] for lang, locale in locales.items()}
    return dict(version=tag or "main", profiles=profiles, files=files, history=history,
                photos=photos, languages=languages, messages=messages)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag", help="Use the same stable tag as the installer")
    parser.add_argument("--out", type=Path, default=ROOT / "target/site/vintage")
    args = parser.parse_args()
    data = catalogue(args.tag)
    args.out.mkdir(parents=True, exist_ok=True)
    for asset in ("index.html", "catalogue.js", "style.css"):
        shutil.copyfile(HERE / asset, args.out / asset)
    ui = {key: data.pop(key) for key in ("languages", "messages")}
    (args.out / "messages.js").write_text(
        "export default " + json.dumps(ui, ensure_ascii=False) + ";\n")
    (args.out / "catalogue.json").write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":")))
    print(f"{len(data['profiles'])} profiles, {len(data['files'])} sets, {len(data['photos'])} photos")
