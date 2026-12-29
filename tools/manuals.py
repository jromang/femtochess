"""Build the four-page guides, or add their release PDFs to a staged web installer."""

import argparse
import json
import os
import re
import subprocess
import tempfile
import tomllib
from pathlib import Path

from femtotools import ROOT, sha256

SOURCE = ROOT / "docs/manual"
BUILD = ROOT / "target/manuals"
LOCALES = ROOT / "crates/i18n/locales"
SCREENS = ("engine-move", "fix-the-board", "new-game")


def languages() -> list[str]:
    codes = sorted(file.stem for file in LOCALES.glob("??.ftl"))
    if not codes:
        raise ValueError(f"No languages in {LOCALES}")
    return codes


def filename(code: str) -> str:
    return f"FemtoChess-{code}.pdf"


def check_pages(name: str, info: str) -> None:
    pages = re.search(r"^Pages:\s+([0-9]+)\s*$", info, re.MULTILINE)
    if not pages or not 1 <= int(pages[1]) <= 4:
        raise ValueError(f"{name} must have one to four pages")


def check(pdf: Path) -> None:
    result = subprocess.run(
        ["pdfinfo", pdf],
        capture_output=True,
        text=True,
        check=True,
        env={**os.environ, "LC_ALL": "C"},
    )
    check_pages(pdf.name, result.stdout)


def snapshots(sim: Path, code: str, work: Path) -> None:
    card = work / "card"
    card.mkdir()
    shots = work / "shots"
    # A built-in opponent gives a real reply without any downloaded or personal data.
    subprocess.run(
        [
            sim,
            "--sd",
            card,
            "--engine",
            "turochamp",
            "--language",
            code,
            "--snapshots",
            shots,
            "--without",
            "wifi,ble,audio",
        ],
        env={
            **os.environ,
            "HOME": str(work),
            "XDG_DATA_HOME": str(work),
            "XDG_CONFIG_HOME": str(work),
        },
        check=True,
        timeout=120,
    )
    for screen in SCREENS:
        (ppm,) = shots.glob(f"??-{screen}.ppm")
        with (work / f"{screen}.png").open("wb") as target:
            subprocess.run(["pnmtopng", ppm], stdout=target, check=True)


def build(sim: Path) -> None:
    with (ROOT / "Cargo.toml").open("rb") as source:
        version = tomllib.load(source)["workspace"]["package"]["version"]
    BUILD.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=BUILD) as folder:
        work = Path(folder)
        for code in languages():
            images = work / code
            images.mkdir()
            snapshots(sim, code, images)
            pdf = work / filename(code)
            subprocess.run(
                [
                    "typst",
                    "compile",
                    "--root",
                    ROOT,
                    "--ignore-system-fonts",
                    "--font-path",
                    ROOT / "crates/ui/ui/fonts",
                    "--creation-timestamp",
                    "0",
                    "--input",
                    f"version={version}",
                    "--input",
                    f"images=/{images.relative_to(ROOT).as_posix()}",
                    SOURCE / f"{code}.typ",
                    pdf,
                ],
                check=True,
            )
            check(pdf)
        # A failed translation must not leave the site with a mixture of two builds.
        docs = BUILD / "docs"
        docs.mkdir(exist_ok=True)
        for pdf in work.glob("*.pdf"):
            pdf.replace(docs / pdf.name)


def add_to_installer(site: Path) -> None:
    # Only the installer copy changes. The device's signed update uses the pinned pack.
    pack = site / "sd-pack.json"
    data = json.loads(pack.read_text(encoding="utf-8"))
    if any(item["id"] == "manuals" for item in data["items"]):
        raise ValueError("The installer already includes manuals")
    files = []
    for code in languages():
        pdf = site / "manuals" / filename(code)
        check(pdf)
        files.append(
            {
                "path": f"docs/{pdf.name}",
                "url": f"manuals/{pdf.name}",
                "size": pdf.stat().st_size,
                "sha256": sha256(pdf),
            }
        )
    data["items"].append(
        {
            "id": "manuals",
            "title": "FemtoChess · PDF",
            "detail": " / ".join(code.upper() for code in languages()),
            "default": True,
            "installerOnly": True,
            "files": files,
        }
    )
    pack.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--sim", type=Path, help="simulator executable for a fresh build")
    mode.add_argument("--site", type=Path, help="staged installer with PDFs in manuals/")
    args = parser.parse_args()
    if args.site:
        add_to_installer(args.site)
    else:
        build(args.sim.resolve(strict=True))


if __name__ == "__main__":
    main()
