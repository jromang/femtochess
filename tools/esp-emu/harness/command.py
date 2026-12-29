"""The command line."""

import argparse
import os
import pathlib
import shutil
import signal
import sys

from harness.builds import ROOT
from harness.crash_run import crash_main
from harness.network import ethernet
from harness.play import play
from harness.release import release_main
from harness.updates import update_main

# Each scenario, and the emulators' wall-clock limit unless `--seconds` says otherwise.
SECONDS = {
    "tutor": 3600,
    "game": 900,
    "short": 900,
    "crash": 900,
    "ethernet": 240,
    "update": 10800,
    "release": 5400,
}


def options(notes: str | None) -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(description=notes, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("--out", type=pathlib.Path, default=ROOT / "target/esp-emu/run")
    ap.add_argument(
        "--seconds",
        type=int,
        help="the emulators' wall-clock limit (default 3600 for the tutor, 900 for the game)",
    )
    ap.add_argument(
        "--scenario",
        choices=tuple(SECONDS),
        default="tutor",
        help="the tutor's run (Maia and Gaia together), a plain game, the short one (a start, a "
        "move, its screen), the starts after a crash, Ethernet, the board's updates, rescue and power cut, or a real "
        "release installed (the module's notes)",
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
    ap.add_argument(
        "--replug",
        action="store_true",
        help="unplug the USB board during a game and resume after reconnection",
    )
    ap.add_argument(
        "--chessnut",
        action="store_true",
        help="play the short scenario with a Chessnut Air USB HID board",
    )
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
    return ap


def arguments(notes: str | None) -> argparse.Namespace:
    """The options given, and whether they go together."""
    ap = options(notes)
    args = ap.parse_args()
    if args.replug and args.scenario != "game":
        ap.error("--replug needs --scenario game")
    if args.chessnut and args.scenario != "short":
        ap.error("--chessnut needs --scenario short")
    if args.na3 and not args.vintage68k:
        ap.error("--na3 needs --vintage")
    if args.vintage68k and (args.scenario != "game" or not args.vintage68k.is_file()):
        ap.error("--vintage needs --scenario game and a local set ZIP")
    if args.genius and (args.scenario != "game" or not args.genius.is_file()):
        ap.error("--genius needs --scenario game and a local gen32.zip")
    if args.seconds is None:
        args.seconds = SECONDS[args.scenario]
    if not args.esp_emu:
        sys.exit("no esp-emu: --esp-emu PATH, $ESP_EMU, or tools/esp-emu/install-esp-emu.sh")
    found = shutil.which(args.esp_emu)
    if not found:
        sys.exit(f"no esp-emu at {args.esp_emu}")
    # The emulators run in the run's folder.
    args.esp_emu = str(pathlib.Path(found).resolve())
    return args


def main(notes: str | None) -> int:
    """Runs the scenario asked: the command's status, 0 only when it finished and every check
    passed."""
    args = arguments(notes)
    # A run stopped (SIGTERM) stops its emulators and its server too.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit("stopped"))
    out = args.out.resolve()
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    runs = {
        "crash": crash_main,
        "ethernet": ethernet,
        "update": update_main,
        "release": release_main,
    }
    return 0 if runs.get(args.scenario, play)(args, out) else 1
