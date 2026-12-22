"""Fetch only the two pinned simulator networks before compiling the desktop binaries."""

import hashlib
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEST = ROOT / "sim/target/networks"


def networks():
    manifest = json.loads((ROOT / "tools/installer/sd-pack.json").read_text(encoding="utf-8"))
    items = {item["id"]: item for item in manifest["items"]}
    for name in ("gaia", "maia3-5m-int8"):
        entry, = items[name]["files"]
        yield entry


def verify(path, entry):
    if (path.stat().st_size != entry["size"]
            or hashlib.sha256(path.read_bytes()).hexdigest() != entry["sha256"]):
        raise ValueError(f"Network does not match sd-pack.json: {path.name}")


def main():
    DEST.mkdir(parents=True, exist_ok=True)
    for entry in networks():
        path = DEST / Path(entry["path"]).name
        temp = path.with_suffix(".part")
        subprocess.run(["curl", "--fail", "--location", "--retry", "3", "--max-time", "180",
                        "--proto", "=https", "--output", temp, entry["url"]], check=True)
        verify(temp, entry)
        temp.replace(path)


if __name__ == "__main__":
    main()
