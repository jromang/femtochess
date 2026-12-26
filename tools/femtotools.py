"""What several tools need: the repository's root, and files fetched at a pinned revision and
checked by their SHA-256. Standard library only, and git and curl: CI runs some of these tools with
the system's Python, on Linux, Windows and macOS.

A script reaches it from its own folder with:

    sys.path.append(str(Path(__file__).resolve().parents[1]))
    from femtotools import ROOT
"""

import hashlib
import json
import shutil
import subprocess
import sys
import tomllib
from collections.abc import Iterable
from pathlib import Path
from typing import NotRequired, TypedDict

ROOT = Path(__file__).resolve().parents[1]
SD_PACK = ROOT / "tools/installer/sd-pack.json"
MACHINES = ROOT / "catalogue/machines.toml"
CACHE = Path.home() / ".cache/femtochess"


class PackFile(TypedDict):
    """A file of tools/installer/sd-pack.json: from `url`, or its `parts` joined."""

    path: str
    size: int
    sha256: str
    url: NotRequired[str]
    join: NotRequired[str]
    parts: NotRequired[list[str]]


class Machine(TypedDict):
    """A vintage program. `name` is without its year; `archive` is None for a program in the
    firmware, which needs no ROM; `modules` are the cartridges it takes."""

    set: str
    family: str
    maker: str
    author: str
    year: int
    name: str
    elo: int | None
    archive: str | None
    modules: list[str]


class WrongFile(Exception):
    """A file that is not the one its hash names."""


def pack_files() -> dict[str, list[PackFile]]:
    """The SD pack's files, by the id of their item."""
    pack = json.loads(SD_PACK.read_text(encoding="utf-8"))
    return {item["id"]: item["files"] for item in pack["items"]}


def machines(manifest: str) -> list[Machine]:
    """The machines of catalogue/machines.toml, in the player's order."""
    source = tomllib.loads(manifest)
    return [
        {
            "set": machine["set"],
            "family": machine.get("family", machine["set"]),
            "maker": machine.get("maker", ""),
            "author": machine.get("author", ""),
            "year": machine["year"],
            "name": machine["name"],
            "elo": machine.get("elo"),
            "archive": None if machine.get("built_in") else machine.get("archive", machine["set"]),
            "modules": source["sockets"][machine["socket"]] if "socket" in machine else [],
        }
        for machine in source["machine"]
    ]


def sha256(path: Path) -> str:
    with open(path, "rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def verify(path: Path, expected: str) -> None:
    got = sha256(path)
    if got != expected:
        raise WrongFile(f"{path}: SHA-256 {got}, expected {expected}")


def curl(url: str, target: Path) -> None:
    """Downloads `url`, over HTTPS even after a redirection. A transfer that stalls for a minute
    fails, however long the whole takes. A server that is busy (GitHub's, now and then) is asked
    again for a minute."""
    command = ["curl", "--silent", "--show-error", "--fail", "--location", "--retry", "6"]
    command += ["--connect-timeout", "30", "--speed-limit", "1", "--speed-time", "60"]
    command += ["--proto", "=https", "--output", str(target), url]
    subprocess.run(command, check=True)


def beside(target: Path) -> Path:
    """Where `target` is made, before it gets its name."""
    target.parent.mkdir(parents=True, exist_ok=True)
    return target.with_name(target.name + ".part")


def download(url: str, target: Path, expected: str) -> Path:
    """Downloads `url` to `target`, which only appears if it has the SHA-256 `expected`."""
    part = beside(target)
    try:
        curl(url, part)
        verify(part, expected)
        part.replace(target)
    finally:
        part.unlink(missing_ok=True)
    return target


def join_tables(parts: Iterable[Path], target: Path) -> None:
    """Joins the tables of the openings' names under one header, as the web installer does
    (`joinTsv` of tools/installer/installer.js)."""
    with open(target, "wb") as out:
        out.write(b"eco\tname\tpgn\n")
        for part in parts:
            out.write(part.read_bytes().partition(b"\n")[2])


def fetch(entry: PackFile, folder: Path, others: Iterable[Path] = ()) -> Path:
    """The file of `entry`, with its SHA-256: from `folder` or one of the `others`, laid out as the
    card is, else downloaded into `folder`."""
    target = folder / entry["path"]
    for found in (target, *(other / entry["path"] for other in others)):
        if found.is_file() and sha256(found) == entry["sha256"]:
            return found
    if "url" in entry:
        print(f"downloading {entry['url']}", file=sys.stderr, flush=True)
        return download(entry["url"], target, entry["sha256"])
    if entry.get("join") != "tsv" or "parts" not in entry:
        raise ValueError(f"{entry['path']}: neither a URL nor parts to join")
    whole = beside(target)
    parts = [whole.with_name(f"{whole.name}{n}") for n in range(len(entry["parts"]))]
    try:
        for url, part in zip(entry["parts"], parts, strict=True):
            print(f"downloading {url}", file=sys.stderr, flush=True)
            curl(url, part)
        join_tables(parts, whole)
        verify(whole, entry["sha256"])
        whole.replace(target)
    finally:
        for made in (whole, *parts):
            made.unlink(missing_ok=True)
    return target


def checkout(url: str, commit: str, folder: Path, only: str | None = None) -> Path:
    """The tree of `commit`, or its folder `only`, in `folder`, cloned once. The full commit is
    also the hash: git checks what it receives against it."""
    if folder.is_dir():
        return folder
    part = beside(folder)
    shutil.rmtree(part, ignore_errors=True)
    subprocess.run(["git", "init", "--quiet", str(part)], check=True)
    git = ["git", "-C", str(part)]
    subprocess.run([*git, "remote", "add", "origin", url], check=True)
    if only:
        subprocess.run([*git, "sparse-checkout", "set", only], check=True)
    fetching = ["fetch", "--quiet", "--depth", "1", "--filter=blob:none", "origin", commit]
    subprocess.run([*git, *fetching], check=True)
    subprocess.run(
        [*git, "-c", "advice.detachedHead=false", "checkout", "--quiet", commit], check=True
    )
    part.rename(folder)
    return folder
