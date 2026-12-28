"""The tutor's scenario: Maia and Gaia together."""

import re
import time

from harness.game import DRAW_BY_KINGS, START
from harness.processes import Process
from harness.user import Player

# The tutor's run: the screens' buttons (as PLAY and START, from the PC's drawing of the screens,
# `crates/ui/tests/screens/en/`).
HOME_SET_UP = (241, 171)  # Home: the Play card's lower part, "or set up the pieces"
SET_UP_POSITION = (241, 341)  # Set up the pieces: "Set up a position"
SETUP_START = (366, 426)  # Set up a position: Start
BAR_HINT = (54, 438)  # a game's bar: Hint, its first button
BAR_NEW_GAME = (291, 438)  # and New game, its third
GAIA = (173, 122)  # Second of the four opponent tabs.
WHITE = (57, 341)  # The scripted e3 and king moves require White.
TUTOR_TAKE_BACK = (119, 422)  # the tutor's screen: Take back (its "Undo")
# The tutor's mock-up's Ruy Lopez, White to play its fifth move.
RUY = "r1bqkb1r/1ppp1ppp/p1n2n2/4p3/B3P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 2 5"
BLUNDER, CASTLE = "a4b5", "e1g1"  # 5. Bb5?? (the bishop given to a6xb5), then 5. O-O
# Against Gaia: 1. e3, then the king out and back, legal whatever Gaia answers, out of the opening
# tree from the second move (after 1. e4 e5 2. Ke2 Nf6, 3. Ke1 is in it, its share the tree's).
GAIA_MOVES = ["e2e3", "e1e2", "e2e1"]
# How long (real seconds) the script waits for the judge's lines at depth 10 before a move.
JUDGE_WAIT = 300


class TutorGame(Player):
    """The tutor's run (the module's notes): a step at a time, driven by the firmware's log lines
    (the `game:` lines, and the tutor's: its judge's lines, its verdicts and shares, the hint),
    the taps and the board's moves scheduled in emulated time."""

    # The boot and Wi-Fi's checks end by themselves.
    patient = ("boot", "network")

    def __init__(self, p4: Process, eboard: Process, ctrl: int, radio: bool) -> None:
        super().__init__(p4, eboard, ctrl, radio)
        # When the judge last saw a position to depth 10, and when the board's position the
        # player moves from came (a position set up from the screen counts its moves from 1).
        self.judged_at = 0.0
        self.position_at = 0.0
        self.waiting = None  # the player's next move against Gaia, until the judge sees
        self.gaia_moves = list(GAIA_MOVES)
        self.maia_built = False  # the tutor's Maia is there, for the last move's share
        self.network_checked = not radio

    def line(self, text: str) -> None:
        if "emu: the e-board on UART1" in text:
            # The Ruy Lopez on the board from the start (the pieces at their start would start a
            # game at once): Home offers to set it up.
            self.board(f"setup {RUY}")
        elif ": the application started in" in text:
            if self.radio:
                self.join()
        elif ": the first screen drawn in" in text and self.step == "boot":
            # The network's checks first, then the engines' work.
            if self.network_checked:
                self.set_up()
            else:
                self.to("network")
        elif "emu: mDNS" in text or "emu: no network address" in text:
            # Over Ethernet, they may end before the first screen.
            self.network_checked = True
            if self.step == "network":
                self.set_up()
        if m := re.search(r"tutor: the judge's lines before (\d+\.+), depth (\d+)", text):
            if int(m.group(2)) >= 10 and self.judged_at < self.position_at:
                self.judged_at = time.monotonic()
                self.note(f"the judge sees the position before {m.group(1)} to depth {m.group(2)}")
        if "game: a new game" in text and self.step == "ruy":
            self.position_at = time.monotonic()
            self.to("ruy-judge")
        elif m := re.search(r"game: the engine plays (\S+) \((\w+)\)", text):
            self.engine_plays(m.group(1), m.group(2))
        elif "on the board, by the engine" in text:
            self.engine_on_board()
        elif "stops the game on the tutor's screen" in text and self.step == "blunder":
            self.note(f"the tutor's screen: {text.split('tutor: ', 1)[-1]}")
            self.later(1500, "Take back", lambda: self.tap(TUTOR_TAKE_BACK, "Take back"))
            self.to("take-back")
        elif re.search(r"game: \d+ move\(s\) taken back", text) and self.step == "take-back":
            # The board set back by hand, then 5. O-O.
            self.board("back")
            self.later(4000, "5. O-O", lambda: self.board(f"move {CASTLE}"))
            self.to("castled")
        elif (m := re.search(r"game: the hint, (\S+) \((\w+)\)", text)) and self.step == "hinting":
            self.note(f"the hint: {m.group(1)}")
            uci = m.group(2)
            self.later(3000, "the hint played", lambda: self.board(f"move {uci}"))
            self.to("after-hint")
        elif re.search(r"engine: Gaia[ ,]", text) and self.step == "to-gaia":
            self.note("Gaia the opponent")
            self.to("gaia-start")
        elif "tutor: its Maia is the one that played" in text:
            self.maia_built = True
        elif "game: a new game" in text and self.step == "gaia-start":
            self.to("gaia")
            self.waiting = self.gaia_moves.pop(0)
        elif "game: over" in text:
            self.done = True

    def set_up(self) -> None:
        """Home's "or set up the pieces", "Set up a position", Start: a game from the Ruy Lopez
        already on the board."""
        self.later(3000, "Home's set-up", lambda: self.tap(HOME_SET_UP, "Home's set-up"))
        self.later(
            5500, "Set up a position", lambda: self.tap(SET_UP_POSITION, "Set up a position")
        )
        self.later(8000, "Start", lambda: self.tap(SETUP_START, "the set-up's Start"))
        self.to("ruy")

    def engine_plays(self, san: str, uci: str) -> None:
        if self.step == "blunder":
            self.note(f"Maia answers {san}: left off the board, for the tutor's Take back")
        elif self.step in ("castled", "after-hint", "gaia"):
            self.board(f"move {uci}")

    def engine_on_board(self) -> None:
        if self.step == "castled":
            self.later(3000, "Hint", lambda: self.tap(BAR_HINT, "Hint"))
            self.to("hinting")
        elif self.step == "after-hint":
            # The pieces at the start (a new game against Maia, from the board), then New game,
            # Gaia, White and Start on the screen.
            self.board("start")
            self.position_at = time.monotonic()
            self.later(5000, "New game", lambda: self.tap(BAR_NEW_GAME, "New game"))
            self.later(7500, "Gaia", lambda: self.tap(GAIA, "Gaia"))
            self.later(10000, "White", lambda: self.tap(WHITE, "White"))
            self.later(12500, "Start", lambda: self.tap(START, "Start"))
            self.to("to-gaia")
        elif self.step == "gaia":
            if self.gaia_moves:
                self.waiting = self.gaia_moves.pop(0)
                self.since = self.position_at = time.monotonic()
            else:
                self.board(f"setup {DRAW_BY_KINGS}")
                self.to("kings")

    def wait(self, waited: float) -> None:
        seen = self.judged_at >= self.position_at
        if self.step == "ruy-judge" and (seen or waited > JUDGE_WAIT):
            if not seen:
                self.note(f"no judge's lines at depth 10 after {JUDGE_WAIT} s: Bb5 all the same")
            self.board(f"move {BLUNDER}")
            self.to("blunder")
        elif self.step == "gaia" and self.waiting:
            # The position may have been judged already, before the game (its lines kept). The
            # last move's share is the tutor's Maia's: it waits for it too (built while Gaia
            # thinks, some 11 to 38 s of emulated time).
            ready = seen and (self.maia_built or self.gaia_moves)
            if ready or waited > JUDGE_WAIT:
                if not ready:
                    self.note(
                        f"no new judge's lines at depth 10, or no tutor's Maia, after "
                        f"{JUDGE_WAIT} s: {self.waiting} all the same"
                    )
                self.board(f"move {self.waiting}")
                self.waiting = None
                self.since = time.monotonic()
