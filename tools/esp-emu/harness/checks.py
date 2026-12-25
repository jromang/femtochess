"""A run's verdict: its checks as values, the firmware's log they are read from, the summary."""

import pathlib
import re
from collections.abc import Sequence
from dataclasses import dataclass


@dataclass(frozen=True)
class Check:
    """Something the run had to show: whether it did, and what was seen."""

    name: str
    passed: bool
    detail: str = ""


def seen(name: str, detail: str | None) -> Check:
    """A check that passes on what was found, if anything was."""
    return Check(name, detail is not None, detail or "")


class Log:
    """The firmware's console, searched line by line."""

    # What a check keeps of a line.
    WIDTH = 220

    def __init__(self, text: str) -> None:
        self.text = text

    def found(self, pattern: str, after: int = 0) -> str | None:
        """The first match of `pattern`, from the index `after` on."""
        m = re.compile(pattern).search(self.text, after)
        return m.group(0)[: self.WIDTH] if m else None

    def all(self, pattern: str) -> list[str]:
        return [m.group(0)[: self.WIDTH] for m in re.finditer(pattern, self.text)]

    def index(self, pattern: str, after: int = 0) -> int | None:
        """Where the first match of `pattern` starts."""
        m = re.compile(pattern).search(self.text, after)
        return m.start() if m else None

    def time(self, pattern: str, after: int = 0) -> int | None:
        """The emulated time (ms since the boot) of the line of the first match of `pattern`."""
        index = self.index(pattern, after)
        if index is None:
            return None
        start = self.text.rfind("\n", 0, index) + 1
        m = re.match(r"[IWE] \((\d+)\)", self.text[start:])
        return int(m.group(1)) if m else None

    def says(self, name: str, pattern: str, after: int = 0) -> Check:
        """The check that the log has `pattern`."""
        return seen(name, self.found(pattern, after))

    def never(self, name: str, pattern: str) -> Check:
        """The check that the log does not have `pattern`."""
        found = self.found(pattern)
        return Check(name, found is None, found or "none")


def passed(checks: Sequence[Check]) -> bool:
    """Whether a run passes: every check, and at least one."""
    return bool(checks) and all(check.passed for check in checks)


def summary(checks: Sequence[Check], events: Sequence[str]) -> str:
    """The summary's text: a line a check, the user's events, the verdict."""
    lines = [
        f"{'ok ' if check.passed else 'NO '} {check.name}: {check.detail or '-'}"
        for check in checks
    ]
    failed = [check.name for check in checks if not check.passed]
    verdict = (
        f"FAILED: {len(failed)} of {len(checks)} checks: {'; '.join(failed)}"
        if failed
        else f"passed: {len(checks)} checks"
        if checks
        else "FAILED: nothing was checked"
    )
    return "\n".join([*lines, "", "events: " + "; ".join(events), "", verdict]) + "\n"


def conclude(out: pathlib.Path, checks: Sequence[Check], events: Sequence[str]) -> bool:
    """Writes `summary.txt` and prints it: whether the run passes."""
    text = summary(checks, events)
    (out / "summary.txt").write_text(text)
    print(text, end="", flush=True)
    return passed(checks)
