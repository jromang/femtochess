"""The command line, and the game's and the tutor's run."""

import argparse
import os
import pathlib
import queue
import shutil
import subprocess
import sys
import time

from harness.builds import BOARD, HERE, ROOT, build, configure_board, emu_tools
from harness.game import Game
from harness.game_checks import summary
from harness.network import ethernet
from harness.processes import PASSWORD, SSID, Process, free_port, say
from harness.release import release_main
from harness.tutor import TutorGame
from harness.updates import update_main


def main(notes: str | None) -> None:
    ap = argparse.ArgumentParser(description=notes, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--out", type=pathlib.Path, default=ROOT / "target/esp-emu/run")
    ap.add_argument(
        "--seconds",
        type=int,
        help="the emulators' wall-clock limit (default 3600 for the tutor, 900 for the game)",
    )
    ap.add_argument(
        "--scenario",
        choices=("tutor", "game", "ethernet", "update", "release"),
        default="tutor",
        help="the tutor's run (Maia and Gaia together), a plain game, Ethernet, the board's "
        "updates, rescue and power cut, or a real release installed (the module's "
        "notes)",
    )
    ap.add_argument(
        "--release", help="the release's folder, as tools/release.sh leaves it (--scenario release)"
    )
    ap.add_argument(
        "--no-int8",
        action="store_true",
        help="Maia's f32 file only on the card, quantized by the firmware while it reads it",
    )
    ap.add_argument("--esp-emu", default=os.environ.get("ESP_EMU") or shutil.which("esp-emu"))
    ap.add_argument("--emu-tools", help="the esp-emulator repository's tools/ (default: cloned)")
    ap.add_argument("--no-radio", action="store_true", help="the P4 alone, without the C6 module")
    vintage = ap.add_mutually_exclusive_group()
    vintage.add_argument(
        "--vintage68k",
        "--vintage",
        "--feagv10",
        type=pathlib.Path,
        metavar="SET.ZIP",
        help="run the game with a local vintage ROM",
    )
    ap.add_argument(
        "--na3", action="store_true", help="start the vintage game with 1.Na3 to exercise search"
    )
    vintage.add_argument(
        "--genius",
        type=pathlib.Path,
        metavar="GEN32.ZIP",
        help="run the game with the user's Genius 68030 ROM",
    )
    ap.add_argument("--pie-check", action="store_true", help="with the pie-check feature")
    ap.add_argument(
        "--assets-zstd",
        action="store_true",
        help="use Zstandard for the firmware resources (default DEFLATE)",
    )
    ap.add_argument(
        "--test-sound",
        action="store_true",
        help="with the test-sound feature (an A, 440 Hz, at the boot), its pitch measured",
    )
    ap.add_argument("--no-build", action="store_true", help="what was built last")
    ap.add_argument("--emu-log", help="the emulators' RUST_LOG (their own log files), e.g. debug")
    ap.add_argument(
        "--wifi-auth",
        default="wpa2-wpa3",
        help="the emulator's access point: wpa2-wpa3 (default), wpa2-psk, wpa3-sae",
    )
    args = ap.parse_args()
    if args.assets_zstd and args.scenario not in ("game", "tutor"):
        ap.error("--assets-zstd needs --scenario game or tutor")
    if args.na3 and not args.vintage68k:
        ap.error("--na3 needs --vintage")
    if args.vintage68k and (args.scenario != "game" or not args.vintage68k.is_file()):
        ap.error("--vintage needs --scenario game and a local set ZIP")
    if args.genius and (args.scenario != "game" or not args.genius.is_file()):
        ap.error("--genius needs --scenario game and a local gen32.zip")
    if args.seconds is None:
        args.seconds = {
            "tutor": 3600,
            "game": 900,
            "ethernet": 240,
            "update": 10800,
            "release": 5400,
        }[args.scenario]
    if not args.esp_emu:
        sys.exit("no esp-emu: --esp-emu PATH, $ESP_EMU, or tools/esp-emu/install-esp-emu.sh")
    out = args.out.resolve()
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    if args.scenario == "update":
        update_main(args, out)
        return
    if args.scenario == "release":
        release_main(args, out)
        return
    radio = not args.no_radio
    image, elf = build(args, out)
    if args.scenario == "ethernet":
        ethernet(args, out, image, elf)
        return
    tools = emu_tools(args)
    card = [sys.executable, str(HERE / "make-card.py"), str(out / "card.img")]
    card += ["--vintage68k", str(args.vintage68k)] if args.vintage68k else []
    card += ["--genius", str(args.genius)] if args.genius else []
    card += ["--tutor"] if args.scenario == "tutor" else []
    card += ["--no-int8"] if args.no_int8 else []
    subprocess.run(card, check=True, stdout=subprocess.DEVNULL)
    configure_board(out)
    emu = ["nice", "-n", "19", args.esp_emu, "--config", "settings.json", "--log-color", "never"]
    ports = {name: free_port() for name in ("frames", "control", "eboard", "ble")}
    lines = queue.Queue()
    procs = []
    env = dict(os.environ, RUST_LOG=args.emu_log) if args.emu_log else None
    ble_result = None
    try:
        if radio:
            c6 = BOARD / "target/esp-emu/c6"
            # The phone looks for the board once told: after Wi-Fi's checks and the game (a phone on
            # the Pegasus emulation takes the board over; and under esp-emu a phone scanning or
            # connected keeps the module's Wi-Fi from working).
            ble = Process(
                "ble",
                [
                    "uv",
                    "run",
                    "-q",
                    "--locked",
                    "--script",
                    str(HERE / "pegasus_central.py"),
                    str(ports["ble"]),
                    "--go",
                    "--wait",
                    str(args.seconds // 3),
                ],
                out,
                stdin=True,
                lines=lines,
            )
            procs.append(ble)
            time.sleep(3)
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
                        "--ble-hci",
                        f"tcp:127.0.0.1:{ports['ble']}",
                        "--timeout",
                        f"{args.seconds}s",
                        "--log-file",
                        "c6-emu.log",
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
                "--net",
                "user,net=10.0.3.0/24",
                "--elf",
                str(elf),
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
                "--uart1-tcp",
                f"127.0.0.1:{ports['eboard']}",
                "--i2s-wav",
                "sound.wav",
                *radio_args,
                "--timeout",
                f"{args.seconds}s",
                "--log-file",
                "p4-emu.log",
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
                "frames",
                [
                    sys.executable,
                    "-I",
                    str(HERE / "frames.py"),
                    str(ports["frames"]),
                    str(out / "frames"),
                    "--emu-tools",
                    str(tools),
                    "--max",
                    "4000" if args.scenario == "tutor" else "400",
                ],
                out,
            )
        )
        eboard = Process(
            "eboard",
            [str(ROOT / "target/debug/femtochess-eboard"), f"127.0.0.1:{ports['eboard']}"],
            out,
            stdin=True,
        )
        procs.append(eboard)
        if args.scenario == "tutor":
            game = TutorGame(p4, eboard, ports["control"], radio)
        else:
            game = Game(p4, eboard, ports["control"], radio, args.na3)
        deadline = time.monotonic() + args.seconds
        network_done = not radio
        ble_done = not radio
        ble_told = False
        settle = None
        while time.monotonic() < deadline:
            try:
                name, text = lines.get(timeout=1)
            except queue.Empty:
                name, text = None, None
            except KeyboardInterrupt:
                say("interrupted")
                break
            if text is not None and name == "p4":
                game.line(text)
                if "emu: mDNS" in text or "emu: no network address" in text:
                    network_done = True
            game.tick()
            if text is not None and name == "ble" and "pegasus-central: board dump" in text:
                ble_result = "board dump received"
            if text is not None and name == "ble" and ("done" in text or "FAILED" in text):
                ble_done = True
                say(text)
            if name == "p4" and text is None:
                break
            if radio and game.done and network_done and not ble_told:
                ble_told = True
                ble.send("go\n")
                game.note("the phone told to look for the board")
            if game.done and network_done and ble_done:
                settle = settle or time.monotonic() + 15
                if time.monotonic() > settle:
                    break
    finally:
        # The emulators first: the frames' device and the e-board end when their sockets close.
        emulators = [p for p in procs if p.name in ("p4", "c6")]
        for proc in emulators + [p for p in reversed(procs) if p not in emulators]:
            proc.stop(
                wait=60 if proc.name == "frames" else 15,
                interrupt=proc in emulators or proc.name == "ble",
            )
    summary(
        out,
        game,
        radio,
        ble_result,
        args.test_sound,
        args.scenario,
        not args.no_int8,
        args.genius,
        args.vintage68k,
        args.assets_zstd,
    )
