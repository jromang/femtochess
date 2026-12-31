"""Private, disposable 86Box machines driven by emulated milliseconds."""

import contextlib
import os
import shutil
import signal
import subprocess
import tempfile
from collections.abc import Generator, Iterable
from enum import Enum
from pathlib import Path
from types import FrameType
from typing import BinaryIO

from .. import dos_reference
from . import profiles

Bounds = tuple[int, int, int, int]


class Adapter(Enum):
    VGA = "et4000ax"
    CGA = "cga"


def equipment(cmos: bytes, adapter: Adapter) -> bytes:
    """Tell the AMI BIOS which display is present on a private copy of the NVRAM."""
    if adapter is Adapter.VGA:
        return cmos
    if len(cmos) != 128 or sum(cmos[16:46]) != int.from_bytes(cmos[46:48], "big"):
        raise ValueError("Invalid AT CMOS image")
    image = bytearray(cmos)
    image[0x14] = (image[0x14] & ~0x30) | 0x20  # 80-column colour display.
    image[46:48] = sum(image[16:46]).to_bytes(2, "big")
    return bytes(image)


CPUS = {
    "386": ("i386dx", 33333333, 1, "387"),
    "486": ("i486dx", 33333333, 1, "internal"),
    "dx2": ("i486dx2", 66666666, 2, "internal"),
}
IMAGE = "f539d456b792594bc3ca59d4e0f4c23d4f1fee73370c1390b2da245400718d36"
NVR = "nvr/ami495.nvr"


def configure(work: Path, game: str, mouse: Path) -> None:
    disk = str(work / "disk.img") + "@@32256"

    def put(name: str, data: bytes) -> None:
        subprocess.run(
            ["mcopy", "-o", "-i", disk, "-", "::" + name], input=data, timeout=10, check=True
        )

    if game in {"genius3", "genius5", "hiarcs3", "hiarcs6", "hiarcs71", "sargon3"}:
        put("FDCONFIG.SYS", b"FILES=40\r\nSHELL=\\COMMAND.COM /P=\\FDAUTO.BAT\r\n")
    if game in profiles.COMMAND or game in profiles.MOUSE:
        commands = ["@echo off"]
        if game in profiles.MOUSE:
            if not 0 < mouse.stat().st_size <= 65536:
                raise ValueError("Invalid DOS mouse driver size")
            put("MOUSE.COM", mouse.read_bytes())
            commands.append("mouse")
        commands.append(profiles.COMMAND.get(game, game))
        put("FDAUTO.BAT", ("\r\n".join(commands) + "\r\n").encode())
    for name in profiles.BOOKS.get(game, []):
        subprocess.run(["mdel", "-i", disk, "::" + name], timeout=10, check=True)


class PC:
    def __init__(self, process: subprocess.Popen[bytes], pipe: BinaryIO, cpu: str) -> None:
        if process.stdin is None:
            raise RuntimeError("Missing VM input pipe")
        self.input = process.stdin
        self.output = pipe
        self.ticks = 0
        self.cpu = cpu
        self.advance(1, first=True)

    def send(self, command: str) -> None:
        self.input.write((command + "\n").encode())
        self.input.flush()

    def advance(self, ms: int, first: bool = False) -> None:
        if not first:
            self.send(f"run {ms}")
        self.ticks += ms
        family, speed, _, _ = CPUS[self.cpu]
        actual = self.output.readline(128)
        if actual != f"{self.ticks} {family} {speed} 16384\n".encode():
            raise RuntimeError(f"Unexpected clock or machine {actual!r}")

    def key(self, keys: list[int], down: bool) -> None:
        for key in keys if down else reversed(keys):
            self.send(f"key {int(down)} {key}")

    def type_keys(self, script: Iterable[int | list[int]]) -> None:
        for action in script:
            if isinstance(action, int):
                self.advance(action)
            else:
                for down in (True, False):
                    self.key(action, down)
                    self.advance(60)

    def samples(self, bounds: Bounds) -> bytes:
        self.send("board {} {} {} {}".format(*bounds))
        data = self.output.read(96 * 96 * 4)
        if len(data) != 96 * 96 * 4:
            raise RuntimeError("Short VGA read")
        return data

    def photo(self, path: Path) -> None:
        self.send("video")
        raw = self.output.read(800 * 600 * 4)
        subprocess.run(
            [
                "magick",
                "-size",
                "800x600",
                "-depth",
                "8",
                "bgra:-",
                "-alpha",
                "off",
                path.resolve(),
            ],
            input=raw,
            timeout=10,
            check=True,
        )


def timeout(signum: int, frame: FrameType | None) -> None:
    raise TimeoutError("86Box stalled")


@contextlib.contextmanager
def machine(
    lab: Path, work: Path, cpu: str, serial: bool = False, adapter: Adapter = Adapter.VGA
) -> Generator[PC, None, None]:
    family, speed, multi, fpu = CPUS[cpu]
    template = Path(__file__).with_name("pc.cfg").read_text()
    (work / "86box.cfg").write_text(
        template.format(
            adapter=adapter.value,
            family=family,
            speed=speed,
            multi=multi,
            fpu=fpu,
            mouse="msserial" if serial else "none",
        )
    )
    binary = lab / "build/src/86Box"
    read, write = os.pipe()
    env = dict(
        os.environ,
        HOME=str(work),
        QT_QPA_PLATFORM="offscreen",
        ALSOFT_DRIVERS="null",
        DOS_BENCH_FD=str(write),
    )
    previous = signal.signal(signal.SIGALRM, timeout)
    try:
        with os.fdopen(read, "rb") as pipe, os.fdopen(write, "wb") as fd:
            with subprocess.Popen(
                [str(binary), "-P", str(work)],
                cwd=work,
                env=env,
                pass_fds=(write,),
                stdin=subprocess.PIPE,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            ) as process:
                fd.close()
                signal.alarm(180)
                try:
                    yield PC(process, pipe, cpu)
                finally:
                    signal.alarm(0)
                    process.kill()
    finally:
        signal.signal(signal.SIGALRM, previous)


def initialise(lab: Path) -> None:
    # Load BIOS defaults, auto-detect the primary disk, then save and exit.
    setup = "8000 k3b 1700 k50 k50 k50 k1c k15 k1c 400 k50 k50 k50 k50 k1c 1300 k15 k1c 3000 k01 900 k50 k50 k1c 500 k15 k1c 12000"
    with tempfile.TemporaryDirectory(dir=lab) as tmp:
        work = Path(tmp)
        shutil.copyfile(lab / "FD14LITE.img", work / "disk.img")
        with machine(lab, work, "386") as pc:
            pc.type_keys([int(t[1:], 16)] if t.startswith("k") else int(t) for t in setup.split())
        nvr = work / NVR
        if nvr.stat().st_size != 128 or nvr.read_bytes()[25:36] != bytes.fromhex(
            "2f00410010ffff0841003f"
        ):
            raise ValueError("BIOS failed to configure the 65/16/63 disk")
        shutil.copyfile(nvr, lab / "cmos")


@contextlib.contextmanager
def game_pc(
    lab: Path, cpu: str, game: str, archive: Path, adapter: Adapter = Adapter.VGA
) -> Generator[PC, None, None]:
    with tempfile.TemporaryDirectory(dir=lab) as tmp:
        work = Path(tmp)
        dos_reference.prepare(work, lab / "FD14LITE.img", archive)
        (work / "nvr").mkdir()
        (work / NVR).write_bytes(equipment((lab / "cmos").read_bytes(), adapter))
        configure(work, game, lab / "MOUSE.COM")
        with machine(lab, work, cpu, game in profiles.MOUSE, adapter) as pc:
            yield pc
