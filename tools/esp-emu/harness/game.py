"""The game's scenario: the user at the board against Maia, or a vintage machine."""

import re
import time

from harness.processes import PASSWORD, SSID, Process, control, emulated_ms, improv_join, say

# The touch panel's coordinates of the screens' buttons (the window's pixel plus one,
# `parts/cst3530`): Home's Play card, then New game's Start.
PLAY = (241, 125)
START = (241, 433)
# The game: the player's moves, then a takeback of the second, then another.
FIRST, SECOND, AFTER_TAKEBACK = "e2e4", "d2d4", "g1f3"
DRAW_BY_KINGS = "8/8/8/3kK3/8/8/8/8"


class Game:
    """The user: Wi-Fi from Improv, a tap on Play, the game on the e-board; driven by the
    firmware's log lines."""

    def __init__(
        self, p4: Process, eboard: Process, ctrl: int, radio: bool, na3: bool = False
    ) -> None:
        self.p4, self.eboard, self.ctrl, self.radio = p4, eboard, ctrl, radio
        self.first = "b1a3" if na3 else FIRST
        self.engine_moves = 0
        # The emulated time (ms) once Start has been tapped and its game is on the screen.
        self.play_from = None
        self.moved = False
        self.polled = 0.0
        self.took_back = False
        self.done = False
        self.events = []

    def note(self, what: str) -> None:
        self.events.append(what)
        say(what)

    def board(self, command: str) -> None:
        self.eboard.send(command + "\n")

    def tap(self, x: int, y: int, after_ms: int = 0) -> None:
        when = f" after {after_ms}" if after_ms else ""
        answer = control(self.ctrl, f"part touch input tap:{x},{y}{when}")
        self.note(f"tapped the touch panel at {x},{y}{when}: {answer}")

    def line(self, text: str) -> None:
        if "emu: the e-board on UART1" in text:
            self.board("start")
        elif "femtochess: the application started" in text:
            if self.radio:
                self.p4.send(improv_join(SSID, PASSWORD))
                self.note(f"Improv: asked the board to join {SSID!r}")
        elif "femtochess: the first screen drawn" in text:
            # Play, then Start on New game 2 s later (emulated time); the first move 1.5 s after.
            self.tap(*PLAY)
            self.tap(*START, after_ms=2000)
            self.play_from = emulated_ms(self.ctrl) + 3500
        elif m := re.search(r"game: the engine plays (\S+) \((\w+)\)", text):
            self.engine_moves += 1
            if self.engine_moves == 2 and not self.took_back:
                # The player takes their second move back instead of playing the engine's.
                self.took_back = True
                self.board("back")
            else:
                self.board(f"move {m.group(2)}")
        elif "on the board, by the engine" in text:
            if self.engine_moves == 1:
                self.board(f"move {SECOND}")
            elif self.engine_moves >= 3:
                self.board(f"setup {DRAW_BY_KINGS}")
        elif "move(s) taken back" in text:
            self.board(f"move {AFTER_TAKEBACK}")
        elif "game: over" in text:
            self.done = True

    def tick(self) -> None:
        """The first move, once the game started from the screen is shown."""
        if self.play_from is None or self.moved or time.monotonic() - self.polled < 1:
            return
        self.polled = time.monotonic()
        if emulated_ms(self.ctrl) >= self.play_from:
            self.moved = True
            self.board(f"move {self.first}")
