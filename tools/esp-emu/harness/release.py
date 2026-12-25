"""A real release's scenario (#58): the release `tools/release.sh` made, signed by the release key,
installed by a 0.1.0 board before it is published."""

import argparse
import hashlib
import json
import os
import pathlib
import shutil
import signal
import socket
import subprocess
import sys
import time
from typing import Any

from harness.builds import BOARD, HERE, RELEASE, ROOT, configure_board, emu_tools, nice_cargo
from harness.processes import Process, say
from harness.release_checks import release_summary
from harness.release_run import RELEASE_BUILDS, RELEASE_FROM, RELEASE_ITEMS, ReleaseRun
from harness.update_run import (
    RELEASES_PORT,
)
from harness.updates import update_session


def build_release_board(args: argparse.Namespace, out: pathlib.Path) -> pathlib.Path:
    """v1 (`emu` and `pie-check`, 0.1.0), its merged image; the parts, the release tool, the C6's
    firmware."""
    RELEASE_BUILDS.mkdir(parents=True, exist_ok=True)
    env = {k: v for k, v in os.environ.items() if k != "FEMTOCHESS_EMU_PANIC"}
    env["FEMTOCHESS_EMU_VERSION"] = RELEASE_FROM
    if not args.no_build:
        say(f"building v1 ({RELEASE_FROM}, emu and pie-check)")
        nice_cargo(["build", "--release", "--features", "emu,pie-check"], BOARD, env=env)
        shutil.copy(RELEASE / "femtochess", RELEASE_BUILDS / "v1.elf")
        shutil.copy(RELEASE / "bootloader.bin", RELEASE_BUILDS / "bootloader.bin")
        say("building the parts, the release tool")
        nice_cargo(["build", "--release", "--target", "wasm32-unknown-unknown"], HERE / "parts")
        nice_cargo(["build", "--locked", "-p", "femtochess-release-tool"], ROOT)
        if not args.no_radio:
            subprocess.run(["nice", "-n", "19", str(HERE / "build-c6.sh")], check=True)
    shutil.copy(RELEASE_BUILDS / "v1.elf", out / "v1.elf")
    image = out / "p4.bin"
    subprocess.run(
        [
            "espflash",
            "save-image",
            "--chip",
            "esp32p4",
            "--flash-size",
            "16mb",
            "--merge",
            "--bootloader",
            str(RELEASE_BUILDS / "bootloader.bin"),
            "--partition-table",
            str(BOARD / "partitions.csv"),
            "--partition-table-offset",
            "0x9000",
            str(out / "v1.elf"),
            str(image),
        ],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    for wasm in (HERE / "parts/target/wasm32-unknown-unknown/release").glob("*.wasm"):
        shutil.copy(wasm, out / wasm.name)
    return image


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
    pack.write_text(
        json.dumps(
            {"version": 1, "comment": f"esp-emu's card, release {RELEASE_FROM}", "items": items},
            indent=2,
        )
        + "\n"
    )
    subprocess.run(
        [sys.executable, str(HERE / "make-card.py"), str(out / "card.img"), "--update", str(pack)],
        check=True,
        stdout=subprocess.DEVNULL,
    )


def release_main(args: argparse.Namespace, out: pathlib.Path) -> None:
    signal.signal(signal.SIGTERM, lambda *_: sys.exit("stopped"))
    if not args.release:
        sys.exit("--scenario release needs --release DIR (tools/release.sh's folder)")
    folder = pathlib.Path(args.release).resolve()
    manifest = json.loads((folder / "latest.json").read_text())
    image = folder / pathlib.Path(manifest["firmware"]["url"]).name
    if not image.exists() or not (folder / "latest.json.sig").exists():
        sys.exit(f"{folder}: no {image.name} or no latest.json.sig")
    with socket.socket() as probe:
        probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        try:
            probe.bind(("127.0.0.1", RELEASES_PORT))
        except OSError as e:
            sys.exit(f"port {RELEASES_PORT}, the releases' server's, is taken: {e}")
    radio = not args.no_radio
    build_release_board(args, out)
    # The release's signature, checked first: the emu build trusts the test key too (for a dry
    # run); the summary says which key signed it, and only the release key's is a release.
    verified = subprocess.run(
        [
            str(ROOT / "target/debug/release-tool"),
            "verify",
            "--test-key",
            str(folder / "latest.json"),
        ],
        check=True,
        capture_output=True,
        text=True,
    ).stdout.strip()
    say(verified)
    tools = emu_tools(args)
    release_card(out, manifest)
    configure_board(out)
    emu = ["nice", "-n", "19", args.esp_emu, "--config", "settings.json", "--log-color", "never"]
    shutil.copy(out / "p4.bin", out / "flash.bin")
    env = dict(os.environ, RUST_LOG=args.emu_log) if args.emu_log else None
    run = ReleaseRun(out, manifest["firmware"]["version"], image)
    releases = None
    deadline = time.monotonic() + args.seconds
    try:
        releases = Process(
            "releases",
            [
                sys.executable,
                "-I",
                "-m",
                "http.server",
                str(RELEASES_PORT),
                "--bind",
                "127.0.0.1",
                "--directory",
                str(folder),
            ],
            out,
        )
        update_session(
            args,
            out,
            emu,
            env,
            tools,
            {"v1": (out / "v1.elf", out / "p4.bin")},
            run,
            1,
            deadline,
            radio,
        )
    finally:
        if releases is not None:
            releases.stop(interrupt=True)
    shutil.copy(out / "p4-s1.log", out / "p4.log")
    release_summary(out, run, folder, manifest, verified)
