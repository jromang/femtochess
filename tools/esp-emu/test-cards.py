"""Boot a merged CoreP4X image with FAT32, exFAT and unformatted virtual SD cards.

Run after building the WASM parts as in run.py. Requires esp-emu, dosfstools
and exfatprogs. Only temporary files are passed to the filesystem tools.
"""

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1]))
from femtotools import sha256
from harness.builds import HERE, configure_board


def check(args: argparse.Namespace, kind: str) -> None:
    with tempfile.TemporaryDirectory(prefix="femtochess-sd-") as tmp:
        out = Path(tmp)
        configure_board(out)
        parts = HERE / "parts/target/wasm32-unknown-unknown/release"
        for name in ("corep4x_chips.wasm", "cst3530.wasm"):
            shutil.copy(parts / name, out)
        card = out / "card.img"
        with card.open("xb") as f:
            f.truncate(128 * 1024 * 1024)
        if kind == "blank":
            before = sha256(card)
            expected = "failed to mount card (13)"
        else:
            mkfs = ["mkfs.exfat", "-c", "128K"] if kind == "exFAT" else ["mkfs.fat", "-F", "32"]
            subprocess.run([*mkfs, card], check=True, stdout=subprocess.DEVNULL)
            expected = f"{kind} mounted at /sdcard"

        result = subprocess.run(
            [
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
                args.image,
                "--console",
                "usb-jtag",
                "--cosim-board",
                "board.json",
                "--sd",
                "card.img,cs=50",
                "--timeout",
                f"{args.seconds}s",
                "--log-file",
                "emu.log",
            ],
            cwd=out,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            errors="replace",
            check=False,
        )
        log = result.stdout
        if (
            result.returncode
            or expected not in log
            or "the application started" not in log
            or "Guru Meditation" in log
            or "panicked at" in log
        ):
            raise RuntimeError(f"{kind} boot failed\n{result.stderr}\n{log}")
        if kind == "blank":
            if sha256(card) != before:
                raise RuntimeError("The firmware modified an unformatted card")
        else:
            fsck = "fsck.exfat" if kind == "exFAT" else "fsck.fat"
            subprocess.run([fsck, "-n", card], check=True, stdout=subprocess.DEVNULL)
        print(f"{kind} passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", type=Path, help="merged 16 MiB flash image from espflash")
    parser.add_argument("--esp-emu", default=os.environ.get("ESP_EMU", "esp-emu"))
    parser.add_argument("--seconds", type=int, default=45)
    args = parser.parse_args()
    args.image = args.image.resolve(strict=True)
    with ThreadPoolExecutor(max_workers=3) as pool:
        list(pool.map(lambda kind: check(args, kind), ("FAT32", "exFAT", "blank")))
