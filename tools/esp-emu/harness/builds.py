"""What a run needs built: the firmware and its image, the parts, the e-board, the C6's firmware."""

import argparse
import os
import pathlib
import shutil
import subprocess
import time
import tomllib

from femtotools import ROOT, checkout

from harness.processes import say

HERE = ROOT / "tools/esp-emu"
BOARD = ROOT / "boards/corep4x"
RELEASE = BOARD / "target/riscv32imafc-esp-espidf/release"
# The C6's firmware (`build-c6.sh`).
C6 = BOARD / "target/esp-emu/c6"
PARTS = HERE / "parts/target/wasm32-unknown-unknown/release"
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


def build_parts() -> None:
    say("building the parts")
    nice_cargo(
        ["build", "--locked", "--release", "--target", "wasm32-unknown-unknown"], HERE / "parts"
    )


def build_c6() -> None:
    """The C6's firmware, after the board's (for its managed components)."""
    subprocess.run(["nice", "-n", "19", str(HERE / "build-c6.sh")], check=True)


def build_release_tool() -> None:
    say("building the release tool")
    nice_cargo(["build", "--locked", "-p", "femtochess-release-tool"], ROOT)


def build_version(folder: pathlib.Path, name: str, version: str, panic: str | None = None) -> None:
    """The firmware of the updates' runs (`emu` and `pie-check`: the station's DHCP needs the
    check's hold at the boot, "What esp-emu lacks for us") that says it is `version` and, if asked,
    fails at every start: `NAME.elf` in `folder`, with its bootloader."""
    given = ("FEMTOCHESS_EMU_VERSION", "FEMTOCHESS_EMU_PANIC")
    env = {k: v for k, v in os.environ.items() if k not in given}
    env["FEMTOCHESS_EMU_VERSION"] = version
    if panic:
        env["FEMTOCHESS_EMU_PANIC"] = panic
    say(f"building {name} ({version}{', failing at every start' if panic else ''})")
    nice_cargo(["build", "--release", "--features", "emu,pie-check"], BOARD, env=env)
    folder.mkdir(parents=True, exist_ok=True)
    shutil.copy(RELEASE / "femtochess", folder / f"{name}.elf")
    shutil.copy(RELEASE / "bootloader.bin", folder / "bootloader.bin")


def save_image(elf: pathlib.Path, image: pathlib.Path, *options: str) -> None:
    """The application's image, as the factory partition holds it (`espflash save-image`)."""
    save = ["espflash", "save-image", "--chip", "esp32p4", "--flash-size", "16mb", *options]
    subprocess.run(
        [*save, str(elf), str(image)],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def save_merged_image(elf: pathlib.Path, image: pathlib.Path, bootloader: pathlib.Path) -> None:
    """The whole flash's image, with the bootloader and the partition table."""
    table = ["--partition-table", str(BOARD / "partitions.csv")]
    offset = ["--partition-table-offset", "0x9000"]
    save_image(elf, image, "--merge", "--bootloader", str(bootloader), *table, *offset)


def copy_parts(out: pathlib.Path) -> None:
    for wasm in PARTS.glob("*.wasm"):
        shutil.copy(wasm, out / wasm.name)


def features(args: argparse.Namespace) -> str:
    """The firmware's features for the run asked."""
    return ",".join(
        ["emu"]
        + (["emu-ethernet"] if args.scenario == "ethernet" and not args.no_radio else [])
        + (["pie-check"] if args.pie_check else [])
        + (["test-sound"] if args.test_sound else [])
    )


def build(args: argparse.Namespace, out: pathlib.Path) -> tuple[pathlib.Path, pathlib.Path]:
    """The firmware (emu, and pie-check if asked), its merged image, the parts, the e-board, the
    C6's firmware."""
    if not args.no_build:
        say(f"building the firmware with {features(args)}")
        nice_cargo(["build", "--release", "--features", features(args)], BOARD)
        build_parts()
        if args.scenario != "ethernet":
            say("building the e-board")
            nice_cargo(["build", "-p", "femtochess-tools", "--bin", "femtochess-eboard"], ROOT)
        if not args.no_radio:
            build_c6()
    image, elf = out / "p4.bin", out / "p4.elf"
    shutil.copy(RELEASE / "femtochess", elf)
    save_merged_image(elf, image, RELEASE / "bootloader.bin")
    copy_parts(out)
    return image, elf


def emu_tools(args: argparse.Namespace) -> pathlib.Path:
    """Espressif's tools/ folder (cosim_tcp), cloned at the release into the cache."""
    if args.emu_tools:
        return pathlib.Path(args.emu_tools)
    # The co-simulation client must speak the same protocol as the virtual parts.
    lock = tomllib.loads((HERE / "parts/Cargo.lock").read_text())
    source = next(p["source"] for p in lock["package"] if p["name"] == "esp-part")
    tag, commit = source.split("?tag=", 1)[1].split("#")
    repo = CACHE / f"esp-emulator-{tag}"
    checkout("https://github.com/espressif/esp-emulator", commit, repo)
    return repo / "tools"
