"""The programs of a run, started and stopped: the board's emulator and its C6 module's, the
screen's frames, the releases' server."""

import argparse
import os
import pathlib
import queue
import socket
import sys
import time

from harness.builds import C6, HERE
from harness.processes import PASSWORD, SSID, Process

# The networks behind the P4's Ethernet port and behind the C6's access point. The updates' test
# server is at the first's gateway, 10.0.2.1, which the board reaches before Wi-Fi connects.
UPDATES_NETWORK, OTHER_NETWORK = "10.0.2.0/24", "10.0.3.0/24"
# The C6 module's reset pin, and the socket that stands for its SDIO link.
HOSTED_SOCKET = "hosted.sock"
C6_RESET_GPIO = "42"
# The releases' server on this PC (`src/emu.rs`'s `UPDATES`).
RELEASES_PORT = 8649


def emulator(args: argparse.Namespace) -> list[str]:
    config = ["--config", "settings.json", "--log-color", "never"]
    return ["nice", "-n", "19", args.esp_emu, *config]


def environment(args: argparse.Namespace) -> dict[str, str] | None:
    return dict(os.environ, RUST_LOG=args.emu_log) if args.emu_log else None


def start_c6(
    args: argparse.Namespace,
    out: pathlib.Path,
    network: str,
    session: str = "",
    ble_port: int | None = None,
) -> Process:
    """The C6 module on ESP-Hosted's slave, its access point and its user-mode network; returns
    once its link is there for the P4's emulator."""
    (out / HOSTED_SOCKET).unlink(missing_ok=True)
    command = [*emulator(args), "--chip", "esp32c6"]
    command += [
        "--firmware",
        str(C6 / "merged_flash.bin"),
        "--elf",
        str(C6 / "network_adapter.elf"),
    ]
    command += ["--hosted", f"bridge:slave:{HOSTED_SOCKET}", "--net", f"user,net={network}"]
    command += ["--wifi-ssid", SSID, "--wifi-password", PASSWORD, "--wifi-auth", args.wifi_auth]
    command += ["--ble-hci", f"tcp:127.0.0.1:{ble_port}"] if ble_port else []
    command += ["--timeout", f"{args.seconds}s", "--log-file", f"c6-emu{session}.log"]
    c6 = Process(f"c6{session}", command, out, cwd=out, env=environment(args))
    for _ in range(100):
        if (out / HOSTED_SOCKET).exists():
            break
        time.sleep(0.1)
    return c6


def start_p4(
    args: argparse.Namespace,
    out: pathlib.Path,
    lines: queue.Queue,
    options: list[str],
    session: str = "",
) -> Process:
    """The board: the P4 with its PSRAM and its virtual parts, its console on `lines`."""
    command = [*emulator(args), "--chip", "esp32p4", "--psram-size", "32M"]
    command += ["--console", "usb-jtag", "--cosim-board", "board.json", *options]
    if not args.no_radio:
        command += ["--hosted", f"bridge:host:{HOSTED_SOCKET}"]
        command += ["--hosted-reset-gpio", C6_RESET_GPIO]
    command += ["--timeout", f"{args.seconds}s", "--log-file", f"p4-emu{session}.log"]
    env = environment(args)
    return Process(f"p4{session}", command, out, cwd=out, stdin=True, lines=lines, env=env)


def start_frames(
    out: pathlib.Path, tools: pathlib.Path, port: int, most: int, session: str = ""
) -> Process:
    """The screen's frames, from the co-simulation socket into `frames/`."""
    command = [sys.executable, "-I", str(HERE / "frames.py"), str(port)]
    command += [str(out / f"frames{session}"), "--emu-tools", str(tools), "--max", str(most)]
    return Process(f"frames{session}", command, out)


def stop_all(procs: list[Process]) -> None:
    """The emulators first: the frames' device and the e-board end when their sockets close."""
    emulators = [p for p in procs if p.name.startswith(("p4", "c6"))]
    for proc in emulators + [p for p in reversed(procs) if p not in emulators]:
        proc.stop(
            wait=60 if proc.name.startswith("frames") else 30,
            interrupt=proc in emulators or proc.name in ("ble", "releases"),
        )


def releases_port_is_free() -> None:
    """Stops the command before anything is built when the port is taken."""
    with socket.socket() as probe:
        # As http.server binds: a port left in TIME_WAIT is free.
        probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        try:
            probe.bind(("127.0.0.1", RELEASES_PORT))
        except OSError as e:
            sys.exit(f"port {RELEASES_PORT}, the releases' server's, is taken: {e}")


def serve_releases(folder: pathlib.Path, out: pathlib.Path) -> Process:
    server = [sys.executable, "-I", "-m", "http.server", str(RELEASES_PORT)]
    address = ["--bind", "127.0.0.1", "--directory", str(folder)]
    return Process("releases", [*server, *address], out)


def next_line(lines: queue.Queue) -> tuple[str | None, str | None]:
    """A process's name and its next line, waited for a second; a line of None is its end."""
    try:
        return lines.get(timeout=1)
    except queue.Empty:
        return None, None
