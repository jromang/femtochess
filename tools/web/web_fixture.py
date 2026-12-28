"""The shared simulator with a temporary card for Chromium scenarios."""

import json
import os
import subprocess
from collections.abc import Generator
from contextlib import contextmanager
from functools import cache
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import Any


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


@contextmanager
def fixture(scenario: str | None = None) -> Generator[Any]:
    """The address of a device in this scenario, with its board's input in "practice"."""
    practice = scenario in ("practice", "broadcast", "speech")
    with TemporaryDirectory() as temp:
        proc = subprocess.Popen(
            [binary(), str(Path(temp) / "card"), *([scenario] if scenario else [])],
            stdout=subprocess.PIPE,
            stdin=subprocess.PIPE if practice else None,
            text=True,
        )
        try:
            for line in proc.stdout or ():
                if line.startswith("WEB_FIXTURE "):
                    url = line.split()[1]
                    if scenario == "speech":
                        yield url, proc.stdin, Path(temp) / "card" / "voices"
                    else:
                        yield (url, proc.stdin) if practice else url
                    return
            raise RuntimeError("The device did not start")
        finally:
            if proc.poll() is None:
                proc.terminate()
            proc.wait()
