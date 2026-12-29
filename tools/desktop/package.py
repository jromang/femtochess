"""Package the native simulator and exercise the exact files a user extracts."""

import os
import plistlib
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path
from typing import Any

from assets import assets

sys.path.append(str(Path(__file__).resolve().parents[1]))
from femtotools import ROOT, verify

DIST = ROOT / "dist"


def binary(target: str, name: str = "femtochess-sim") -> Path:
    return ROOT / "target" / target / "release" / name


def run(*args: str | Path, **kwargs: Any) -> None:
    subprocess.run(args, check=True, **kwargs)


def universal(name: str, executable: Path) -> None:
    run(
        "lipo",
        "-create",
        binary("aarch64-apple-darwin", name),
        binary("x86_64-apple-darwin", name),
        "-output",
        executable,
    )
    run("lipo", executable, "-verify_arch", "arm64", "x86_64")


def mac_archive(folder: Path, extracted: Path, archive: Path, signed: Path) -> None:
    run("codesign", "--force", "--sign", "-", signed)
    run("ditto", "-c", "-k", folder, archive)
    run("ditto", "-x", "-k", archive, extracted)
    run("codesign", "--verify", "--strict", extracted / signed.relative_to(folder))


def macos(folder: Path, extracted: Path) -> Path:
    app = folder / "FemtoChess.app"
    contents = app / "Contents"
    executable = contents / "MacOS" / "FemtoChess"
    executable.parent.mkdir(parents=True)
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"][
        "package"
    ]["version"]
    info = {
        "CFBundleIdentifier": "io.github.jromang.femtochess",
        "CFBundleName": "FemtoChess",
        "CFBundleExecutable": executable.name,
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "NSHighResolutionCapable": True,
        "NSLocalNetworkUsageDescription": "Find chess engines on your local network.",
    }
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    universal("femtochess-sim", executable)
    mac_archive(folder, extracted, DIST / "FemtoChess-macOS-universal.zip", app)
    return extracted / executable.relative_to(folder)


def windows(folder: Path, extracted: Path) -> Path:
    exe = folder / "FemtoChess.exe"
    shutil.copyfile(binary("x86_64-pc-windows-msvc").with_suffix(".exe"), exe)
    windows_archive(folder, extracted, DIST / "FemtoChess-Windows-x64.zip")
    return extracted / exe.name


def windows_archive(folder: Path, extracted: Path, archive: Path) -> None:
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as package:
        for path in folder.rglob("*"):
            if path.is_file():
                package.write(path, path.relative_to(folder))
    with zipfile.ZipFile(archive) as package:
        package.extractall(extracted)


def smoke_test(exe: Path, cwd: Path) -> None:
    # Start with an empty user profile. Check the files from the packaged
    # executable against the installer manifest, then start again with Gaia.
    home = cwd / "fresh-profile"
    home.mkdir()
    env = dict(os.environ, HOME=str(home), LOCALAPPDATA=str(home))
    base = home if sys.platform == "win32" else home / "Library/Application Support"
    card = base / "femtochess/sd"
    run(
        exe,
        "--capabilities-demo",
        "screens",
        "--without",
        "wifi,ble,audio",
        cwd=cwd,
        env=env,
        timeout=90,
    )
    for entry in assets():
        verify(card / entry["path"], entry["sha256"])
    run(
        exe,
        "--capabilities-demo",
        "gaia",
        "--engine",
        "gaia",
        "--without",
        "wifi,ble,audio",
        cwd=cwd,
        env=env,
        timeout=90,
    )
    if not (cwd / "gaia/03-settings-end.ppm").is_file():
        raise RuntimeError("Gaia startup failed")
    for name in ("00-start", "01-new-game", "02-settings", "03-settings-end"):
        image = (cwd / "screens" / (name + ".ppm")).read_bytes()
        if not image.startswith(b"P6\n480 480\n255\n") or len(image) < 480 * 480 * 3:
            raise RuntimeError(f"Invalid simulator screen: {name}")


def main() -> None:
    package = {"darwin": macos, "win32": windows}[sys.platform]
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp) / "package"
        folder.mkdir()
        shutil.copyfile(ROOT / "crates/maia3/LICENSE", folder / "AGPL.txt")
        shutil.copyfile(ROOT / "LICENSE", folder / "GPL.txt")
        for name in ("OFL.txt", "DejaVu-LICENSE.txt"):
            shutil.copyfile(ROOT / "crates/ui/ui/fonts" / name, folder / name)
        shutil.copyfile(ROOT / "THIRD_PARTY.md", folder / "THIRD_PARTY.md")
        shutil.copytree(ROOT / "LICENSES", folder / "LICENSES")
        shutil.copyfile(ROOT / "tools/desktop/README.txt", folder / "README.txt")
        exe = package(folder, Path(tmp) / "extracted")
        smoke_test(exe, Path(tmp))


if __name__ == "__main__":
    main()
