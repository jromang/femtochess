"""The user, played by the script: taps on the screen, moves on the e-board, waits in emulated time,
driven by the firmware's log lines."""

import time
from collections.abc import Callable

from harness.checks import Check
from harness.processes import PASSWORD, SSID, Process, control, emulated_ms, improv_join, say

# How long (real seconds) the script waits for a step to happen before it gives up on the run.
STEP_WAIT = 900


class User:
    """What the scenarios' users share."""

    # How long (real seconds) a step may wait for the next.
    step_wait = STEP_WAIT
    # The steps that wait for something else than the firmware's next line.
    patient: tuple[str, ...] = ()

    # The emulated board: its console, its control channel's port.
    p4: Process
    ctrl: int

    def __init__(self) -> None:
        self.events: list[str] = []
        self.step = "boot"
        self.since = time.monotonic()
        # (emulated ms, what, action), in order.
        self.pending: list[tuple[int, str, Callable[[], object]]] = []
        self.polled = 0.0
        # The run's end: the scenario played whole, or why the user gave it up.
        self.done = False
        self.gave_up: str | None = None

    def line(self, text: str) -> None:
        """A line of the firmware's console."""
        raise NotImplementedError

    def note(self, what: str) -> None:
        self.events.append(what)
        say(what)

    def to(self, step: str) -> None:
        self.step = step
        self.since = time.monotonic()
        say(f"step: {step}")

    def tap(self, xy: tuple[int, int], what: str, after_ms: int = 0) -> None:
        when = f" after {after_ms}" if after_ms else ""
        answer = control(self.ctrl, f"part touch input tap:{xy[0]},{xy[1]}{when}")
        self.note(f"tapped {what} at {xy[0]},{xy[1]}{when}: {answer}")

    def later(self, ms: int, what: str, action: Callable[[], object]) -> None:
        """`action` once `ms` more of emulated time have passed."""
        self.pending.append((emulated_ms(self.ctrl) + ms, what, action))

    def join(self) -> None:
        """Wi-Fi's network, given from the USB console as the installer does."""
        self.p4.send(improv_join(SSID, PASSWORD))
        self.note(f"Improv: asked the board to join {SSID!r}")

    def give_up(self, why: str) -> None:
        self.note(f"{why}; the run gives up")
        self.gave_up = why
        self.done = True

    def tick(self) -> None:
        """Once a second: what is due in emulated time, then `wait`."""
        if self.done or time.monotonic() - self.polled < 1:
            return
        self.polled = time.monotonic()
        if self.pending:
            now = emulated_ms(self.ctrl)
            for due in [p for p in self.pending if p[0] <= now]:
                self.pending.remove(due)
                due[2]()
        self.wait(time.monotonic() - self.since)
        waited = time.monotonic() - self.since
        if not self.done and self.step not in self.patient and waited > self.step_wait:
            self.give_up(f"step {self.step}: nothing after {self.step_wait} s")

    def wait(self, waited: float) -> None:
        """What the step waits for, `waited` real seconds after it began."""

    def finished(self) -> Check:
        """The check that the scenario was played whole."""
        if self.gave_up:
            return Check("the scenario finished", False, self.gave_up)
        if not self.done:
            return Check("the scenario finished", False, f"stopped at step {self.step}")
        return Check("the scenario finished", True, "played whole")


class Player(User):
    """A user with the e-board."""

    initial_position = "start"

    def __init__(self, p4: Process, eboard: Process, ctrl: int, radio: bool) -> None:
        super().__init__()
        self.p4, self.eboard, self.ctrl, self.radio = p4, eboard, ctrl, radio
        # Have the pieces in place before the USB reader asks for its first dump.
        self.board(self.initial_position)

    def board(self, command: str) -> None:
        self.eboard.send(command + "\n")
        say(f"e-board: {command}")
