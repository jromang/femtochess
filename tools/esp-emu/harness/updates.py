"""The updates' scenario (#58): the board installs its new firmware, the rescue, a power cut."""

import argparse
import hashlib
import json
import os
import pathlib
import queue
import shutil
import subprocess
import sys
import time
from typing import Any

from harness.builds import (
    HERE,
    ROOT,
    build_c6,
    build_parts,
    build_release_tool,
    build_version,
    configure_board,
    copy_parts,
    emu_tools,
    save_image,
    save_merged_image,
)
from harness.checks import conclude
from harness.emulators import (
    OTHER_NETWORK,
    UPDATES_NETWORK,
    emulator,
    next_line,
    releases_port_is_free,
    serve_releases,
    start_c6,
    start_frames,
    start_p4,
    stop_all,
)
from harness.processes import Process, control, free_port, say
from harness.update_checks import update_checks
from harness.update_run import (
    CARD_FILE,
    CARD_ITEM,
    RELEASES,
    SWAPPED,
    TEST_KEY,
    UPDATE_BUILDS,
    V1,
    V2,
    V3,
    VERSIONS,
    UpdateRun,
)

# The most frames kept of a session.
FRAMES = 3000


def build_update(args: argparse.Namespace, out: pathlib.Path) -> pathlib.Path:
    """The three firmwares, each one's ELF and application image as a release has it, v1's merged
    image; the parts, the release tool, the C6's firmware."""
    for v in VERSIONS:
        elf, image = out / f"{v.name}.elf", out / f"{v.name}.bin"
        if not args.no_build:
            build_version(UPDATE_BUILDS, v.name, v.number, v.panic)
        shutil.copy(UPDATE_BUILDS / elf.name, elf)
        # Saved with our bootloader, whose header gives the chip revisions it runs on (v3.0 to
        # v3.99). Saved without it, espflash takes its own bootloader's (up to v1.99): the image a
        # careless release would publish, which this chip's bootloader would not start (v2's, for
        # the install mode to refuse).
        save_image(elf, image, "--bootloader", str(UPDATE_BUILDS / "bootloader.bin"))
        if v.number == V2:
            save_image(elf, out / "v2-unbootable.bin")
    if not args.no_build:
        build_parts()
        build_release_tool()
        if not args.no_radio:
            build_c6()
    image = out / "p4.bin"
    save_merged_image(out / "v1.elf", image, UPDATE_BUILDS / "bootloader.bin")
    copy_parts(out)
    return image


def card_item(version: str, folder: pathlib.Path) -> dict[str, Any]:
    """The card's file of release `version` (its text says which), and the item that holds it."""
    path = folder / f"emu-card-{version}.txt"
    path.write_text(f"FemtoChess's card file, release {version} (esp-emu's update scenario)\n")
    data = path.read_bytes()
    return {
        "id": CARD_ITEM,
        "title": "esp-emu's card file",
        "detail": "changed by each release",
        "default": True,
        "files": [
            {
                "path": CARD_FILE,
                "url": f"{RELEASES}/{path.name}",
                "size": len(data),
                "sha256": hashlib.sha256(data).hexdigest(),
                "source": str(path),
            }
        ],
    }


def publish(
    out: pathlib.Path, version: str, image: pathlib.Path, name: str = "releases"
) -> pathlib.Path:
    """Release `version` in the releases' folder: its firmware (`image`), its card file, its
    manifest `latest.json` made by `release-tool release` and signed with the test key."""
    folder = out / name
    folder.mkdir(exist_ok=True)
    item = card_item(version, folder)
    item["files"][0].pop("source")
    pack = out / f"pack-{version}.json"
    pack.write_text(
        json.dumps({"version": 1, "comment": "esp-emu's release", "items": [item]}, indent=2) + "\n"
    )
    firmware = folder / f"femtochess-{version}.bin"
    shutil.copy(image, firmware)
    tool = str(ROOT / "target/debug/release-tool")
    staged = out / "latest.json"
    release = [tool, "release", "--pack", str(pack), "--firmware", str(firmware)]
    release += ["--board", "corep4x", "--version", version]
    release += ["--firmware-url", f"{RELEASES}/{firmware.name}", "--out", str(staged)]
    sign = [tool, "sign", "--key", str(TEST_KEY), str(staged)]
    for command in (release, sign):
        subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
    # The signature first, then the manifest: the server never pairs a manifest with another's.
    os.replace(out / "latest.json.sig", folder / "latest.json.sig")
    os.replace(staged, folder / "latest.json")
    return folder


def swap(out: pathlib.Path) -> None:
    """Release 0.1.0 in the place of the one downloaded on the card, as a stranger to whom the card
    was lent could leave it: an older one, its signature good."""
    folder = publish(out, V1, out / "v1.bin", "older")
    for name, path in (
        (f"femtochess-{V1}.bin", "femtochess.bin"),
        ("latest.json", "latest.json"),
        ("latest.json.sig", "latest.json.sig"),
    ):
        command = ["mcopy", "-o", "-i", str(out / "card.img"), str(folder / name)]
        env = dict(os.environ, MTOOLS_SKIP_CHECK="1")
        subprocess.run([*command, f"::/update/{path}"], check=True, env=env)


def update_session(
    args: argparse.Namespace,
    out: pathlib.Path,
    elfs: list[pathlib.Path],
    run: UpdateRun,
    session: int,
    deadline: float,
) -> None:
    """One power-on of the board: the C6 module's emulator, the P4's on the flash the last session
    left (`--save-state`), the frames; until `run` says the session is over. Under esp-emu the C6
    module's slave keeps running when the P4 restarts (the reset pulse on GPIO 42 does not reach
    it) and the link then fails; and a C6 reset on its control channel brings the link back but
    never DHCP: so each session needs the network in its first start only."""
    ports = {name: free_port() for name in ("frames", "control")}
    lines = queue.Queue()
    procs: list[Process] = []
    suffix = f"-s{session}"
    say(f"session {session}: the board powered on")
    try:
        if not args.no_radio:
            procs.append(start_c6(args, out, OTHER_NETWORK, suffix))
        # The preferred Ethernet route must reach the releases' server.
        options = ["--net", f"user,net={UPDATES_NETWORK}"]
        options += ["--firmware", "flash.bin", "--save-state", "--elf", *map(str, elfs)]
        options += ["--no-panic-intercept", "--sd", "card.img,cs=50"]
        options += ["--cosim-tcp", f"127.0.0.1:{ports['frames']}"]
        options += ["--control-tcp", f"127.0.0.1:{ports['control']}"]
        p4 = start_p4(args, out, lines, options, suffix)
        procs.append(p4)
        time.sleep(1)
        procs.append(start_frames(out, emu_tools(args), ports["frames"], FRAMES, suffix))
        run.begin(session, p4, ports["control"])
        while time.monotonic() < deadline and not run.done and not run.session_over:
            name, text = next_line(lines)
            if text is None and name is not None:
                break
            if text is not None:
                run.line(text)
            run.tick()
        if not run.session_over and not run.done:
            run.give_up(f"session {session} stopped at step {run.step}")
        if run.cut:
            run.read_factory("after-cut", (out / "v3.bin").stat().st_size)
            # The whole flash as the cut left it, for the board powered again (below).
            answer = control(
                ports["control"], f"read-region 0x0 0x1000000 {out / 'flash-after-cut.bin'}"
            )
            run.note(f"read the whole flash after the cut: {answer}")
    finally:
        stop_all(procs)


def make_update_card(out: pathlib.Path) -> None:
    """The card: release 0.1.0's file and record, as the web installer leaves it."""
    (out / "releases").mkdir(exist_ok=True)
    item = card_item(V1, out / "releases")
    pack = {"version": 1, "comment": "esp-emu's card, release 0.1.0", "items": [item]}
    (out / "card-pack.json").write_text(json.dumps(pack, indent=2) + "\n")
    make_card(out, out / "card-pack.json")


def make_card(out: pathlib.Path, pack: pathlib.Path) -> None:
    """The card with the files of `pack` and their record (`make-card.py --update`)."""
    command = [sys.executable, str(HERE / "make-card.py"), str(out / "card.img")]
    subprocess.run([*command, "--update", str(pack)], check=True, stdout=subprocess.DEVNULL)


def power_on_after_cut(args: argparse.Namespace, out: pathlib.Path) -> None:
    """The board powered again after the cut: the same flash in a new emulator, its console on
    UART0 for the ROM's and the bootloader's lines, 20 s."""
    say("the board powered again after the cut: its ROM and bootloader on UART0, 20 s")
    command = [*emulator(args), "--chip", "esp32p4", "--psram-size", "32M"]
    command += ["--firmware", "flash-after-cut.bin", "--console", "uart0"]
    command += ["--timeout", "20s", "--log-file", "boot-after-cut-emu.log"]
    with open(out / "boot-after-cut.log", "wb") as log:
        subprocess.run(
            command,
            cwd=out,
            stdin=subprocess.DEVNULL,
            stdout=log,
            stderr=subprocess.STDOUT,
            check=False,
        )


def join_logs(out: pathlib.Path, sessions: int) -> None:
    """The sessions' consoles, one after the other, for the checks."""
    with open(out / "p4.log", "wb") as whole:
        for session in range(1, sessions + 1):
            part = out / f"p4-s{session}.log"
            if part.exists():
                whole.write(f"=== session {session}: the board powered on ===\n".encode())
                whole.write(part.read_bytes())


def update_main(args: argparse.Namespace, out: pathlib.Path) -> bool:
    """Builds, plays the sessions and judges them: whether they pass."""
    releases_port_is_free()
    image = build_update(args, out)
    make_update_card(out)
    # Release 0.1.1 first with its image saved without our bootloader: refused before anything is
    # written (the right one is published then).
    publish(out, V2, out / "v2-unbootable.bin")
    configure_board(out)
    # The board's flash, kept from one session to the next (`--save-state`), as a board's is from
    # one power-on to the next.
    shutil.copy(image, out / "flash.bin")
    elfs = [out / f"{v.name}.elf" for v in VERSIONS]
    run = UpdateRun(out)
    deadline = time.monotonic() + args.seconds
    releases = serve_releases(out / "releases", out)
    try:
        for session in range(1, run.sessions + 1):
            if run.done:
                break
            if session == 2:
                publish(out, V2, out / "v2.bin")
                run.note("release 0.1.1 published again, its image saved with our bootloader")
            if session == 3:
                publish(out, V3, out / "v3.bin")
                run.note("release 0.1.2 published (v3, which fails at every start)")
            if session == SWAPPED:
                swap(out)
                run.note("release 0.1.0, signed, put on the card in the place of 0.1.2")
            update_session(args, out, elfs, run, session, deadline)
    finally:
        stop_all([releases])
    if run.cut and (out / "flash-after-cut.bin").exists():
        power_on_after_cut(args, out)
    join_logs(out, run.sessions)
    return conclude(out, update_checks(out, run), run.events)
