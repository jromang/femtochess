"""The game's scenario, against Maia or a vintage machine, and the short one."""

import math
import re

from harness.processes import Process
from harness.user import Player

# The touch panel's coordinates of the screens' buttons (the window's pixel plus one,
# `parts/cst3530`): Home's Play card, then New game's Start.
PLAY = (241, 125)
START = (241, 433)
# The game: the player's moves, then a takeback of the second, then another.
FIRST, SECOND, AFTER_TAKEBACK = "e2e4", "d2d4", "g1f3"
# With `--na3`.
NA3 = "b1a3"
DRAW_BY_KINGS = "8/8/8/3kK3/8/8/8/8"


class Opening(Player):
    """The user until a game started from the screen is on it: the network from Improv, a tap on
    Play then on Start, the first move on the e-board."""

    # The whole run's limit (`--seconds`) is the only one: a vintage machine may think for long.
    step_wait = math.inf
    first = FIRST

    def line(self, text: str) -> None:
        if ": the application started in" in text:
            if self.radio:
                self.join()
        elif ": the first screen drawn in" in text:
            # Play, then Start on New game 2 s later (emulated time); the first move 1.5 s after.
            self.tap(PLAY, "Play")
            self.tap(START, "Start", after_ms=2000)
            self.later(3500, "the first move", lambda: self.board(f"move {self.first}"))
        else:
            self.play(text)

    def play(self, text: str) -> None:
        """A line of the game."""
        raise NotImplementedError


class ShortGame(Opening):
    """The user of the short scenario: one move, and the engine's answer to it."""

    def play(self, text: str) -> None:
        if m := re.search(r"game: the engine plays (\S+) ", text):
            self.note(f"the engine answers {m.group(1)}")
            self.done = True


class Game(Opening):
    """The user of a whole game."""

    port: Process | None = None

    def __init__(
        self, p4: Process, eboard: Process, ctrl: int, radio: bool, na3: bool = False
    ) -> None:
        super().__init__(p4, eboard, ctrl, radio)
        self.first = NA3 if na3 else FIRST
        self.engine_moves = 0
        self.took_back = False

    def play(self, text: str) -> None:
        if self.port and self.step == "unplugged" and "board lost:" in text:
            self.port.send("plug\n")
            self.to("reconnecting")
        elif self.step == "reconnecting" and "game: the board's link back" in text:
            self.to("resumed")
            self.port = None
            self.board(f"move {SECOND}")
        if m := re.search(r"game: the engine plays (\S+) \((\w+)\)", text):
            self.engine_moves += 1
            if self.engine_moves == 2 and not self.took_back:
                # The player takes their second move back instead of playing the engine's.
                self.took_back = True
                self.board("back")
            else:
                self.board(f"move {m.group(2)}")
        elif "on the board, by the engine" in text:
            if self.engine_moves == 1:
                if self.port:
                    self.to("unplugged")
                    self.port.send("unplug\n")
                else:
                    self.board(f"move {SECOND}")
            elif self.engine_moves >= 3:
                self.board(f"setup {DRAW_BY_KINGS}")
        elif "move(s) taken back" in text:
            self.board(f"move {AFTER_TAKEBACK}")
        elif "game: over" in text:
            self.done = True
