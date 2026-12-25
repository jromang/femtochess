"""Prepare the simulator's offline files from the installer's pinned sources."""

import hashlib
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEST = ROOT / "sim/target/desktop"


def assets():
    manifest = json.loads((ROOT / "tools/installer/sd-pack.json").read_text(encoding="utf-8"))
    items = {item["id"]: item for item in manifest["items"]}
    for name in (
        "gaia",
        "maia3-5m-int8",
        "openings",
        "books",
        "puzzles",
        "voice-en",
        "voice-fr",
        "voice-de",
    ):
        for entry in items[name]["files"]:
            if name != "books" or entry["path"] == "books/engine/h-varied.bin":
                yield entry


def verify(path, entry):
    if (
        path.stat().st_size != entry["size"]
        or hashlib.sha256(path.read_bytes()).hexdigest() != entry["sha256"]
    ):
        raise ValueError(f"File does not match sd-pack.json: {path.name}")


def download(url):
    return subprocess.check_output(
        [
            "curl",
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--retry",
            "3",
            "--max-time",
            "180",
            "--proto",
            "=https",
            url,
        ]
    )


def main():
    for entry in assets():
        path = DEST / entry["path"]
        print("Preparing", entry["path"], flush=True)
        if entry.get("join") == "tsv":
            # Same single header as joinTsv in tools/installer/installer.js.
            data = b"eco\tname\tpgn\n" + b"".join(
                download(url).partition(b"\n")[2] for url in entry["parts"]
            )
        else:
            data = download(entry["url"])
        path.parent.mkdir(parents=True, exist_ok=True)
        temp = path.with_suffix(".part")
        temp.write_bytes(data)
        verify(temp, entry)
        temp.replace(path)


if __name__ == "__main__":
    main()
