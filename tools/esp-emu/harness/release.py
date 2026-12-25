"""A real release's scenario (#58): the release `tools/release.sh` made, signed by the release key,
installed by a 0.1.0 board before it is published."""

import argparse
import hashlib
import json
import pathlib
import shutil
import subprocess
import sys
import time
from typing import Any

from harness.builds import (
    ROOT,
    build_c6,
    build_parts,
    build_release_tool,
    build_version,
    configure_board,
    copy_parts,
    save_merged_image,
)
from harness.checks import conclude
from harness.emulators import releases_port_is_free, serve_releases, stop_all
from harness.processes import say
from harness.release_checks import release_checks
from harness.release_run import RELEASE_BUILDS, RELEASE_FROM, RELEASE_ITEMS, ReleaseRun
from harness.updates import join_logs, make_card, update_session


def build_release_board(args: argparse.Namespace, out: pathlib.Path) -> None:
    """v1 (0.1.0), its merged image; the parts, the release tool, the C6's firmware."""
    if not args.no_build:
        build_version(RELEASE_BUILDS, "v1", RELEASE_FROM)
        build_parts()
        build_release_tool()
        if not args.no_radio:
            build_c6()
    shutil.copy(RELEASE_BUILDS / "v1.elf", out / "v1.elf")
    save_merged_image(out / "v1.elf", out / "p4.bin", RELEASE_BUILDS / "bootloader.bin")
    copy_parts(out)


def release_card(out: pathlib.Path, manifest: dict[str, Any]) -> None:
    """The card: RELEASE_ITEMS' files as an older release had them (other bytes, so other SHA-256),
    in a record of release 0.1.0 (`make-card.py --update`)."""
    folder = out / "card-files-before"
    folder.mkdir(exist_ok=True)
    items = []
    for item in manifest["items"]:
        if item["id"] not in RELEASE_ITEMS:
            continue
        files = []
        for f in item["files"]:
            if f["path"] not in RELEASE_ITEMS[item["id"]]:
                continue
            source = folder / pathlib.Path(f["path"]).name
            source.write_text(
                f"{f['path']}, as release {RELEASE_FROM} had it (esp-emu's release scenario)\n"
            )
            data = source.read_bytes()
            files.append(
                dict(f, size=len(data), sha256=hashlib.sha256(data).hexdigest(), source=str(source))
            )
        items.append(dict(item, files=files))
    pack = out / "card-pack.json"
    comment = f"esp-emu's card, release {RELEASE_FROM}"
    pack.write_text(json.dumps({"version": 1, "comment": comment, "items": items}, indent=2) + "\n")
    make_card(out, pack)


def verify(manifest: pathlib.Path) -> str:
    """The release's signature, checked first, and whose it is: the emu build trusts the test key
    too (for a dry run), and only the release key's is a release."""
    command = [str(ROOT / "target/debug/release-tool"), "verify", "--test-key", str(manifest)]
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout.strip()


def release_main(args: argparse.Namespace, out: pathlib.Path) -> bool:
    """Builds the board, installs the release and judges it: whether it passes."""
    if not args.release:
        sys.exit("--scenario release needs --release DIR (tools/release.sh's folder)")
    folder = pathlib.Path(args.release).resolve()
    manifest = json.loads((folder / "latest.json").read_text())
    image = folder / pathlib.Path(manifest["firmware"]["url"]).name
    if not image.exists() or not (folder / "latest.json.sig").exists():
        sys.exit(f"{folder}: no {image.name} or no latest.json.sig")
    releases_port_is_free()
    build_release_board(args, out)
    verified = verify(folder / "latest.json")
    say(verified)
    release_card(out, manifest)
    configure_board(out)
    shutil.copy(out / "p4.bin", out / "flash.bin")
    run = ReleaseRun(out, manifest["firmware"]["version"], image)
    deadline = time.monotonic() + args.seconds
    releases = serve_releases(folder, out)
    try:
        update_session(args, out, [out / "v1.elf"], run, 1, deadline)
    finally:
        stop_all([releases])
    join_logs(out, run.sessions)
    return conclude(out, release_checks(out, run, manifest, verified), run.events)
