"""Observe a DOS chess program in an isolated QEMU PC for driver development."""

import argparse
import re
import shutil
import subprocess
import tempfile
import zipfile
from pathlib import Path


def startup(config: bytes) -> bytes:
    """Translate the collection's DOSBox startup section for the FreeDOS guest."""
    _, separator, body = config.partition(b"[autoexec]")
    if not separator:
        raise ValueError("Missing DOSBox startup section")
    commands = [s.strip() for s in body.splitlines() if s.strip()]
    if commands[:2] != [b"mount c .", b"c:"]:
        raise ValueError("Expected the archive to be the root of C")
    lines = [b"@echo off", b"path c:\\freedos\\bin"]
    for line in commands[2:]:
        if line.lower() == b"pause >nul":
            continue
        if not re.fullmatch(rb"[A-Za-z0-9._ =/-]+", line):
            raise ValueError("Unexpected DOSBox command")
        lines.append(line)
    if len(lines) == 2:
        raise ValueError("Missing DOS program")
    return b"\r\n".join(lines) + b"\r\n"


def prepare(directory: Path, image: Path, archive: Path) -> None:
    disk = directory / "disk.img"
    if image.stat().st_size != 32 * 1024 * 1024:
        raise ValueError("Expected the FreeDOS 1.4 LiteUSB raw image")
    shutil.copyfile(image, disk)
    # Read the start of the FAT partition from the first MBR entry.
    with disk.open("rb") as source:
        mbr = source.read(512)
    offset = int.from_bytes(mbr[454:458], "little") * 512
    if mbr[510:] != b"\x55\xaa" or not 0 < offset < disk.stat().st_size:
        raise ValueError("Invalid FreeDOS partition")

    def put(command: str, *args: str, data: bytes = b"") -> None:
        subprocess.run(
            [command, "-i", f"disk.img@@{offset}", *args],
            input=data,
            cwd=directory,
            check=True,
            timeout=10,
        )

    with zipfile.ZipFile(archive) as game:
        files = game.infolist()
        if len(files) > 512 or sum(f.file_size for f in files) > 16 * 1024 * 1024:
            raise ValueError("Archive exceeds the reference PC's file budget")
        bat = startup(game.read(".jsdos/dosbox.conf"))
        folders = set()
        for item in files:
            path = item.filename
            if item.is_dir() or path.startswith(".jsdos/"):
                continue
            parts = path.split("/")
            if not all(re.fullmatch(r"[a-zA-Z0-9_+()~-][a-zA-Z0-9._+ ()~-]*", p) for p in parts):
                raise ValueError(f"Invalid DOS file name {path!r}")
            for i in range(1, len(parts)):
                folder = "/".join(parts[:i])
                if folder not in folders:
                    put("mmd", "::" + folder)
                    folders.add(folder)
            put("mcopy", "-o", "-", "::" + path, data=game.read(item))
        put("mcopy", "-o", "-", "::FDAUTO.BAT", data=bat)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", type=Path, help="FD14LITE.img")
    parser.add_argument("archive", type=Path, help="Original program ZIP")
    parser.add_argument("--headless", action="store_true", help="Use QEMU's monitor on stdin")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        directory = Path(work)
        prepare(directory, args.image, args.archive)
        # No host drives, networking, serial ports or shared folders.
        subprocess.run(
            [
                "qemu-system-i386",
                "-accel",
                "tcg",
                "-cpu",
                "pentium",
                "-m",
                "16",
                "-nic",
                "none",
                "-serial",
                "none",
                "-parallel",
                "none",
                *(["-display", "none", "-monitor", "stdio"] if args.headless else []),
                "-drive",
                "file=disk.img,format=raw,if=ide",
                "-boot",
                "c",
                "-no-reboot",
            ],
            cwd=directory,
            check=True,
        )


if __name__ == "__main__":
    main()
