"""Package the UCI host on its own and check the extracted binary without any ROMs."""

import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from threading import Timer

from package import DIST, ROOT, binary, mac_archive, universal, windows_archive

ENGINE = "femtochess-vintage"


def smoke_test(exe: Path, cwd: Path) -> None:
    with subprocess.Popen(
        [exe], cwd=cwd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8"
    ) as process:
        timer = Timer(60, process.kill)
        timer.start()
        try:
            exercise(process)
            if process.wait():
                raise RuntimeError("The UCI host did not exit cleanly")
        finally:
            timer.cancel()
            if process.poll() is None:
                process.kill()


def exercise(process: subprocess.Popen[str]) -> None:
    def send(command: str) -> None:
        assert process.stdin
        print(command, file=process.stdin, flush=True)

    def read() -> str:
        assert process.stdout
        line = process.stdout.readline()
        if not line:
            raise RuntimeError("Unexpected EOF from the UCI host")
        return line.strip()

    send("uci")
    while (line := read()) != "uciok":
        if not line.startswith(("id ", "option ")):
            raise RuntimeError(f"Unexpected UCI output {line!r}")
    for machine in ("microchess", "turochamp"):
        send(f"setoption name Machine value {machine}")
        send("ucinewgame")
        send("isready")
        if read() != "readyok":
            raise RuntimeError(f"{machine} did not become ready")
        send("position startpos moves e2e4")
        send("go wtime 30000 btime 30000")
        if not re.fullmatch(r"bestmove [a-h][78][a-h][56]", read()):
            raise RuntimeError(f"{machine} failed to answer 1.e4")
    send("quit")


def main() -> None:
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp) / "package"
        extracted = Path(tmp) / "extracted"
        folder.mkdir()
        shutil.copyfile(ROOT / "LICENSE", folder / "GPL.txt")
        shutil.copyfile(ROOT / "THIRD_PARTY.md", folder / "THIRD_PARTY.md")
        shutil.copytree(ROOT / "LICENSES", folder / "LICENSES")
        shutil.copyfile(ROOT / "crates/vintage-uci/README.md", folder / "README.md")
        if sys.platform == "darwin":
            exe = folder / ENGINE
            universal(ENGINE, exe)
            mac_archive(folder, extracted, DIST / "FemtoChess-Vintage-macOS-universal.zip", exe)
        elif sys.platform == "win32":
            exe = folder / (ENGINE + ".exe")
            shutil.copyfile(binary("x86_64-pc-windows-msvc", exe.name), exe)
            windows_archive(folder, extracted, DIST / "FemtoChess-Vintage-Windows-x64.zip")
        else:
            raise RuntimeError(f"Unsupported package platform {sys.platform}")
        smoke_test(extracted / exe.name, Path(tmp))


if __name__ == "__main__":
    main()
