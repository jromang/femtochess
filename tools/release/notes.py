"""Writes a release's README.md from tools/release/notes.md and the changelog (tools/release.sh)."""

import argparse
import datetime
import hashlib
import re
from pathlib import Path


def table(out: Path, image: str, version: str) -> str:
    """The release's files, with their sizes and hashes."""
    what = {
        "latest.json": "the manifest of the latest release",
        "latest.json.sig": "its Ed25519 signature, 64 raw bytes",
        image: f"FemtoChess {version}'s application image for the CoreP4X",
    }
    rows = ["| File | What | Size | SHA-256 |", "|---|---|---|---|"]
    for name, meaning in what.items():
        data = (out / name).read_bytes()
        digest = hashlib.sha256(data).hexdigest()
        rows.append(f"| `{name}` | {meaning} | {len(data):,} bytes | `{digest}` |")
    return "\n".join(rows)


def changes(changelog: str, version: str) -> str:
    """The version's section: from its heading to the next one, or to the closing links."""
    heading = rf"^## \[{re.escape(version)}\] - .*?\n"
    section = re.search(heading + r"(.*?)(?=^## \[|^\[[^]]+\]: |\Z)", changelog, re.M | re.S)
    if not section or not section[1].strip():
        raise SystemExit(f"CHANGELOG.md's section for {version} is empty")
    return section[1].strip()


def public_key(path: Path) -> str:
    lines = [line.strip() for line in path.read_text().splitlines()]
    return next(line for line in lines if line and not line.startswith("#"))


def fill(template: str, values: dict[str, str]) -> str:
    for name, value in values.items():
        template = template.replace("{{" + name + "}}", value)
    if "{{" in template:
        left = template[template.index("{{") :][:40]
        raise SystemExit(f"the notes' template has a placeholder left: {left}")
    return template


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("template", type=Path)
    parser.add_argument("changelog", type=Path)
    parser.add_argument("out", type=Path, help="the release's folder")
    parser.add_argument("version")
    parser.add_argument("commit")
    parser.add_argument("image", help="the image's name in the folder")
    parser.add_argument("firmware_url")
    parser.add_argument("public_key", type=Path)
    args = parser.parse_args()
    values = {
        "changes": changes(args.changelog.read_text(), args.version),
        "version": args.version,
        "date": datetime.date.today().isoformat(),
        "commit": args.commit,
        "short": args.commit[:7],
        "image": args.image,
        "firmware_url": args.firmware_url,
        "public_key": public_key(args.public_key),
        "files": table(args.out, args.image, args.version),
    }
    (args.out / "README.md").write_text(fill(args.template.read_text(), values))


if __name__ == "__main__":
    main()
