"""What a run needs built: the firmware and its image, the parts, the e-board, the C6's firmware."""

import argparse
import pathlib
import shutil
import subprocess
import time

from femtotools import ROOT, checkout

from harness.processes import say

HERE = ROOT / "tools/esp-emu"
BOARD = ROOT / "boards/corep4x"
RELEASE = BOARD / "target/riscv32imafc-esp-espidf/release"
EMU_VERSION = "v1.6.0"
EMU_COMMIT = "4e3f2e00b798f093b1a1fab2edeacc90db3e7384"
CACHE = pathlib.Path.home() / ".cache/femtochess/esp-emu"


def nice_cargo(args: list[str], cwd: pathlib.Path, env: dict[str, str] | None = None) -> None:
    subprocess.run(["nice", "-n", "19", "cargo", *args, "-j", "2"], cwd=cwd, check=True, env=env)


def configure_board(out: pathlib.Path) -> None:
    """Wire the CoreP4X virtual parts and disable emulator self-updates."""
    (out / "board.json").write_text(
        '{ "parts": {\n'
        f'    "chips": {{ "module": "corep4x_chips.wasm", "pins": {{ "SCL": 9, "SDA": 11, "EPOCH": {int(time.time())} }} }},\n'
        '    "touch": { "module": "cst3530.wasm", "pins": { "SCL": 9, "SDA": 11, "INT": 1 } }\n'
        "} }\n"
    )
    (out / "settings.json").write_text('{"autoupdate": false}\n')


def build(args: argparse.Namespace, out: pathlib.Path) -> tuple[pathlib.Path, pathlib.Path]:
    """The firmware (emu, and pie-check if asked), its merged image, the parts, the e-board, the
    C6's firmware."""
    features = ",".join(
        ["emu"]
        + (["emu-ethernet"] if args.scenario == "ethernet" and not args.no_radio else [])
        + (["assets-zstd"] if args.assets_zstd else [])
        + (["pie-check"] if args.pie_check else [])
        + (["test-sound"] if args.test_sound else [])
    )
    if not args.no_build:
        say(f"building the firmware with {features}")
        nice_cargo(["build", "--release", "--features", features], BOARD)
        say("building the parts")
        nice_cargo(["build", "--release", "--target", "wasm32-unknown-unknown"], HERE / "parts")
        if args.scenario != "ethernet":
            say("building the e-board")
            nice_cargo(["build", "-p", "femtochess-sim", "--bin", "femtochess-eboard"], ROOT)
        if not args.no_radio:
            subprocess.run(["nice", "-n", "19", str(HERE / "build-c6.sh")], check=True)
    image, elf = out / "p4.bin", out / "p4.elf"
    shutil.copy(RELEASE / "femtochess", elf)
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
            str(RELEASE / "bootloader.bin"),
            "--partition-table",
            str(BOARD / "partitions.csv"),
            "--partition-table-offset",
            "0x9000",
            str(elf),
            str(image),
        ],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    for wasm in (HERE / "parts/target/wasm32-unknown-unknown/release").glob("*.wasm"):
        shutil.copy(wasm, out / wasm.name)
    return image, elf


def emu_tools(args: argparse.Namespace) -> pathlib.Path:
    """Espressif's tools/ folder (cosim_tcp), cloned at the release into the cache."""
    if args.emu_tools:
        return pathlib.Path(args.emu_tools)
    repo = CACHE / f"esp-emulator-{EMU_VERSION}"
    checkout("https://github.com/espressif/esp-emulator", EMU_COMMIT, repo)
    return repo / "tools"
