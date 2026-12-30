"""The shared simulator with a temporary card for Chromium scenarios."""

import json
import os
import subprocess
from collections.abc import Generator
from contextlib import contextmanager
from dataclasses import dataclass
from functools import cache
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import IO, Any


@cache
def binary() -> str:
    """The device that serves the pages: `crates/app/examples/web_fixture.rs`."""
    if path := os.environ.get("WEB_FIXTURE_BINARY"):
        return path
    built = subprocess.check_output(
        [
            "cargo",
            "build",
            "-p",
            "femtochess-app",
            "--example",
            "web_fixture",
            "--message-format=json-render-diagnostics",
        ],
        text=True,
    )
    for line in built.splitlines():
        obj = json.loads(line)
        if obj.get("executable") and obj["target"]["name"] == "web_fixture":
            return obj["executable"]
    raise RuntimeError("Missing the web_fixture example")


@dataclass(frozen=True)
class WebDevice:
    address: str
    board: IO[str] | None
    card: Path


@contextmanager
def fixture(scenario: str | None = None) -> Generator[Any]:
    """The address of a device in this scenario, with its board's input in "practice"."""
    with device(scenario) as host:
        if scenario == "speech":
            yield host.address, host.board, host.card / "voices"
        elif host.board is not None:
            yield host.address, host.board
        else:
            yield host.address


@contextmanager
def device(scenario: str | None = None) -> Generator[WebDevice]:
    """Keep the simulator and its temporary card alive for the same interval."""
    practice = scenario in ("practice", "broadcast", "speech", "direct")
    with TemporaryDirectory() as temp:
        card = Path(temp) / "card"
        proc = subprocess.Popen(
            [binary(), str(card), *([scenario] if scenario else [])],
            stdout=subprocess.PIPE,
            stdin=subprocess.PIPE if practice else None,
            text=True,
        )
        try:
            for line in proc.stdout or ():
                if line.startswith("WEB_FIXTURE "):
                    yield WebDevice(line.split()[1], proc.stdin, card)
                    return
            raise RuntimeError("The device did not start")
        finally:
            if proc.poll() is None:
                proc.terminate()
            proc.wait()
