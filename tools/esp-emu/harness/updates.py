"""The updates' scenario (#58): the board installs its new firmware, the rescue, a power cut."""

import argparse
import hashlib
import json
import os
import pathlib
import queue
import shutil
import signal
import socket
import subprocess
import sys
import time
from typing import Any

from harness.builds import BOARD, HERE, RELEASE, ROOT, configure_board, emu_tools, nice_cargo
from harness.processes import PASSWORD, SSID, Process, control, free_port, say
from harness.update_checks import update_summary
from harness.update_run import (
    CARD_FILE,
    CARD_ITEM,
    RELEASES,
    RELEASES_PORT,
    TEST_KEY,
    UPDATE_BUILDS,
    V1,
    V2,
    V3,
    VERSIONS,
    UpdateRun,
)


def build_update(args: argparse.Namespace, out: pathlib.Path) -> pathlib.Path:
    """The three firmwares (`emu` and `pie-check`: the station's DHCP needs the check's hold at the
    boot, "What esp-emu lacks for us"), each one's ELF and application image (`espflash save-image`,
    as a release has it), v1's merged image; the parts, the C6's firmware."""
    UPDATE_BUILDS.mkdir(parents=True, exist_ok=True)
    for name, version, fail in VERSIONS:
        env = {
            k: v
            for k, v in os.environ.items()
            if k not in ("FEMTOCHESS_EMU_VERSION", "FEMTOCHESS_EMU_PANIC")
        }
        env["FEMTOCHESS_EMU_VERSION"] = version
        if fail:
            env["FEMTOCHESS_EMU_PANIC"] = fail
        if not args.no_build:
            say(f"building {name} ({version}{', failing at every start' if fail else ''})")
            nice_cargo(["build", "--release", "--features", "emu,pie-check"], BOARD, env=env)
            shutil.copy(RELEASE / "femtochess", UPDATE_BUILDS / f"{name}.elf")
            shutil.copy(RELEASE / "bootloader.bin", UPDATE_BUILDS / "bootloader.bin")
        # The application image as the factory partition holds it: saved with our bootloader,
        # whose header gives the chip revisions it runs on (v3.0 to v3.99). Saved without it,
        # espflash takes its own bootloader's (up to v1.99): the image a careless release would
        # publish, which this chip's bootloader would not start (v2's, for the install mode to
        # refuse).
        save = ["espflash", "save-image", "--chip", "esp32p4", "--flash-size", "16mb"]
        subprocess.run(
            [
                *save,
                "--bootloader",
                str(UPDATE_BUILDS / "bootloader.bin"),
                str(UPDATE_BUILDS / f"{name}.elf"),
                str(out / f"{name}.bin"),
            ],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        if name == "v2":
            subprocess.run(
                [*save, str(UPDATE_BUILDS / f"{name}.elf"), str(out / "v2-unbootable.bin")],
                check=True,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        shutil.copy(UPDATE_BUILDS / f"{name}.elf", out / f"{name}.elf")
    if not args.no_build:
        say("building the parts, the release tool")
        nice_cargo(["build", "--release", "--target", "wasm32-unknown-unknown"], HERE / "parts")
        nice_cargo(["build", "--locked", "-p", "femtochess-release-tool"], ROOT)
        if not args.no_radio:
            subprocess.run(["nice", "-n", "19", str(HERE / "build-c6.sh")], check=True)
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
            str(UPDATE_BUILDS / "bootloader.bin"),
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


def publish(out: pathlib.Path, version: str, image: pathlib.Path) -> str:
    """Release `version` in the releases' folder: its firmware (`image`), its card file, its
    manifest `latest.json` made by `release-tool release` and signed with the test key."""
    folder = out / "releases"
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
    subprocess.run(
        [
            tool,
            "release",
            "--pack",
            str(pack),
            "--firmware",
            str(firmware),
            "--board",
            "corep4x",
            "--version",
            version,
            "--firmware-url",
            f"{RELEASES}/{firmware.name}",
            "--out",
            str(staged),
        ],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    subprocess.run(
        [tool, "sign", "--key", str(TEST_KEY), str(staged)], check=True, stdout=subprocess.DEVNULL
    )
    # The signature first, then the manifest: the server never pairs a manifest with another's.
    os.replace(out / "latest.json.sig", folder / "latest.json.sig")
    os.replace(staged, folder / "latest.json")
    return hashlib.sha256(firmware.read_bytes()).hexdigest()


def update_session(
    args: argparse.Namespace,
    out: pathlib.Path,
    emu: list[str],
    env: dict[str, str] | None,
    tools: pathlib.Path,
    images: dict[str, tuple[pathlib.Path, pathlib.Path]],
    run: UpdateRun,
    session: int,
    deadline: float,
    radio: bool,
) -> None:
    """One power-on of the board: the C6 module's emulator, the P4's on the flash the last session
    left (`--save-state`), the frames; until `run` says the session is over. Under esp-emu the C6
    module's slave keeps running when the P4 restarts (the reset pulse on GPIO 42 does not reach
    it) and the link then fails; and a C6 reset on its control channel brings the link back but
    never DHCP: so each session needs the network in its first start only."""
    ports = {name: free_port() for name in ("frames", "control")}
    lines = queue.Queue()
    procs = []
    for stale in ("hosted.sock",):
        (out / stale).unlink(missing_ok=True)
    say(f"session {session}: the board powered on")
    try:
        if radio:
            c6 = BOARD / "target/esp-emu/c6"
            procs.append(
                Process(
                    f"c6-s{session}",
                    [
                        *emu,
                        "--chip",
                        "esp32c6",
                        "--firmware",
                        str(c6 / "merged_flash.bin"),
                        "--elf",
                        str(c6 / "network_adapter.elf"),
                        "--hosted",
                        "bridge:slave:hosted.sock",
                        "--net",
                        "user,net=10.0.3.0/24",
                        "--wifi-ssid",
                        SSID,
                        "--wifi-password",
                        PASSWORD,
                        "--wifi-auth",
                        args.wifi_auth,
                        "--timeout",
                        f"{args.seconds}s",
                        "--log-file",
                        f"c6-emu-s{session}.log",
                    ],
                    out,
                    cwd=out,
                    env=env,
                )
            )
            for _ in range(100):
                if (out / "hosted.sock").exists():
                    break
                time.sleep(0.1)
        radio_args = (
            ["--hosted", "bridge:host:hosted.sock", "--hosted-reset-gpio", "42"] if radio else []
        )
        elfs = [str(elf) for elf, _ in images.values()]
        p4 = Process(
            f"p4-s{session}",
            [
                *emu,
                "--chip",
                "esp32p4",
                "--psram-size",
                "32M",
                # The preferred Ethernet route must reach UPDATES at 10.0.2.1.
                "--net",
                "user,net=10.0.2.0/24",
                "--firmware",
                "flash.bin",
                "--save-state",
                "--elf",
                *elfs,
                "--no-panic-intercept",
                "--console",
                "usb-jtag",
                "--sd",
                "card.img,cs=50",
                "--cosim-board",
                "board.json",
                "--cosim-tcp",
                f"127.0.0.1:{ports['frames']}",
                "--control-tcp",
                f"127.0.0.1:{ports['control']}",
                *radio_args,
                "--timeout",
                f"{args.seconds}s",
                "--log-file",
                f"p4-emu-s{session}.log",
            ],
            out,
            cwd=out,
            stdin=True,
            lines=lines,
            env=env,
        )
        procs.append(p4)
        time.sleep(1)
        procs.append(
            Process(
                f"frames-s{session}",
                [
                    sys.executable,
                    "-I",
                    str(HERE / "frames.py"),
                    str(ports["frames"]),
                    str(out / f"frames-s{session}"),
                    "--emu-tools",
                    str(tools),
                    "--max",
                    "3000",
                ],
                out,
            )
        )
        run.begin(session, p4, ports["control"])
        while time.monotonic() < deadline and not run.done and not run.session_over:
            try:
                name, text = lines.get(timeout=1)
            except queue.Empty:
                name, text = None, None
            if text is None and name is not None:
                break
            if text is not None:
                run.line(text)
            run.tick()
        if run.cut:
            run.read_factory("after-cut", (out / "v3.bin").stat().st_size)
            # The whole flash as the cut left it, for the board powered again (below).
            answer = control(
                ports["control"], f"read-region 0x0 0x1000000 {out / 'flash-after-cut.bin'}"
            )
            run.note(f"read the whole flash after the cut: {answer}")
    finally:
        emulators = [p for p in procs if p.name.startswith(("p4", "c6"))]
        for proc in emulators + [p for p in reversed(procs) if p not in emulators]:
            proc.stop(wait=60 if proc.name.startswith("frames") else 30, interrupt=True)


def update_main(args: argparse.Namespace, out: pathlib.Path) -> None:
    # A run stopped (SIGTERM) stops its emulators and its server too (the `finally` below).
    signal.signal(signal.SIGTERM, lambda *_: sys.exit("stopped"))
    with socket.socket() as probe:
        # As http.server binds: a port left in TIME_WAIT is free.
        probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        try:
            probe.bind(("127.0.0.1", RELEASES_PORT))
        except OSError as e:
            sys.exit(f"port {RELEASES_PORT}, the releases' server's, is taken: {e}")
    radio = not args.no_radio
    image = build_update(args, out)
    tools = emu_tools(args)
    images = {name: (out / f"{name}.elf", out / f"{name}.bin") for name, _, _ in VERSIONS}
    # The card: release 0.1.0's file and record (as the web installer leaves it); release 0.1.1
    # published (v2).
    (out / "releases").mkdir(exist_ok=True)
    item = card_item(V1, out / "releases")
    (out / "card-pack.json").write_text(
        json.dumps(
            {"version": 1, "comment": "esp-emu's card, release 0.1.0", "items": [item]}, indent=2
        )
        + "\n"
    )
    subprocess.run(
        [
            sys.executable,
            str(HERE / "make-card.py"),
            str(out / "card.img"),
            "--update",
            str(out / "card-pack.json"),
        ],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    # Release 0.1.1 first with its image saved without our bootloader: refused before anything is
    # written (UpdateRun publishes the right one then).
    publish(out, V2, out / "v2-unbootable.bin")
    configure_board(out)
    emu = ["nice", "-n", "19", args.esp_emu, "--config", "settings.json", "--log-color", "never"]
    # The board's flash, kept from one session to the next (`--save-state`), as a board's is from
    # one power-on to the next.
    shutil.copy(image, out / "flash.bin")
    env = dict(os.environ, RUST_LOG=args.emu_log) if args.emu_log else None
    run = UpdateRun(out)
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
                str(out / "releases"),
            ],
            out,
        )
        for session in range(1, 5):
            if run.done or time.monotonic() >= deadline:
                break
            if session == 2:
                publish(out, V2, out / "v2.bin")
                run.note("release 0.1.1 published again, its image saved with our bootloader")
            if session == 3:
                publish(out, V3, out / "v3.bin")
                run.note("release 0.1.2 published (v3, which fails at every start)")
            update_session(args, out, emu, env, tools, images, run, session, deadline, radio)
    finally:
        if releases is not None:
            releases.stop(interrupt=True)
    if run.cut and (out / "flash-after-cut.bin").exists():
        # The board powered again after the cut: the same flash in a new emulator, its console on
        # UART0 for the ROM's and the bootloader's lines, 20 s.
        say("the board powered again after the cut: its ROM and bootloader on UART0, 20 s")
        with open(out / "boot-after-cut.log", "wb") as log:
            subprocess.run(
                [
                    "nice",
                    "-n",
                    "19",
                    args.esp_emu,
                    "--config",
                    "settings.json",
                    "--log-color",
                    "never",
                    "--chip",
                    "esp32p4",
                    "--psram-size",
                    "32M",
                    "--firmware",
                    "flash-after-cut.bin",
                    "--console",
                    "uart0",
                    "--timeout",
                    "20s",
                    "--log-file",
                    "boot-after-cut-emu.log",
                ],
                cwd=out,
                stdin=subprocess.DEVNULL,
                stdout=log,
                stderr=subprocess.STDOUT,
                check=False,
            )
    # The sessions' consoles, one after the other, for the summary.
    with open(out / "p4.log", "wb") as whole:
        for session in range(1, 5):
            part = out / f"p4-s{session}.log"
            if part.exists():
                whole.write(f"=== session {session}: the board powered on ===\n".encode())
                whole.write(part.read_bytes())
    update_summary(out, run, image)
