"""The network's scenario: Ethernet alone, or with Wi-Fi beside it."""

import argparse
import pathlib
import queue
import sys
import time

from harness.builds import BOARD, configure_board
from harness.processes import PASSWORD, SSID, Process, improv_join, say


def ethernet(
    args: argparse.Namespace, out: pathlib.Path, image: pathlib.Path, elf: pathlib.Path
) -> None:
    """Boot without a card. Distinct subnets catch station joins completed by wired DHCP."""
    configure_board(out)
    emu = [
        args.esp_emu,
        "--config",
        "settings.json",
        "--log-color",
        "never",
        "--timeout",
        f"{args.seconds}s",
    ]
    lines = queue.Queue()
    procs = []
    hosted = []
    pending = {
        "ethernet: address 10.0.3.2",
        "emu: Ethernet's address 10.0.3.2",
        "emu: HTTPS GET https://example.com/: 200",
        "clock: set from the network",
        "emu: mDNS:",
        "the first screen drawn",
    }
    try:
        if not args.no_radio:
            c6 = BOARD / "target/esp-emu/c6"
            procs.append(
                Process(
                    "c6",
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
                        "user,net=10.0.2.0/24",
                        "--wifi-ssid",
                        SSID,
                        "--wifi-password",
                        PASSWORD,
                        "--wifi-auth",
                        args.wifi_auth,
                        "--log-file",
                        "c6-emu.log",
                    ],
                    out,
                    cwd=out,
                )
            )
            for _ in range(100):
                if (out / "hosted.sock").exists():
                    break
                time.sleep(0.1)
            hosted = ["--hosted", "bridge:host:hosted.sock", "--hosted-reset-gpio", "42"]
            pending.update(["wifi: address 10.0.2.2", "emu: Ethernet failover passed"])
        p4 = Process(
            "p4",
            [
                *emu,
                "--chip",
                "esp32p4",
                "--psram-size",
                "32M",
                "--firmware",
                str(image),
                "--elf",
                str(elf),
                "--console",
                "usb-jtag",
                "--cosim-board",
                "board.json",
                "--net",
                "user,net=10.0.3.0/24",
                "--log-file",
                "p4-emu.log",
                *hosted,
            ],
            out,
            cwd=out,
            stdin=True,
            lines=lines,
        )
        procs.append(p4)
        while pending:
            _, line = lines.get()
            if line is None or "panic'ed" in line or "emu: no network address" in line:
                break
            if "emu: failover failed" in line or "emu: route source" in line:
                say(line)
                if "failed" in line:
                    break
            if hosted and "the application started" in line:
                p4.send(improv_join(SSID, PASSWORD))
            if "wifi: address 10.0.3.2" in line:
                sys.exit("Ethernet lease reported as a station address")
            for check in pending.copy():
                if check in line:
                    say(line)
                    pending.remove(check)
    finally:
        for proc in reversed(procs):
            proc.stop()
    if pending:
        sys.exit("Missing in p4.log: " + ", ".join(sorted(pending)))
