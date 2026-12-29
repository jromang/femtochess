"""What a run with an e-board has to show: the tutor's, the game's and the short one."""

import argparse
import pathlib
import re
from dataclasses import dataclass

from harness.checks import Check, Log, seen
from harness.firmware_checks import LOCAL_PAGES, bring_up, crash, heap_marks, threads
from harness.measures import frame_after, frame_count, heard, pitch, read_games
from harness.user import Player
from harness.vintage import AFTER_E4, GENIUS, MACHINES

# The test sound (`src/audio.rs`), and how far (Hz) its measured pitch may be.
TEST_SOUND, OUT_OF_TUNE = 440, 5


@dataclass(frozen=True)
class Played:
    """What was asked of the run, which says what its log has to show."""

    scenario: str
    radio: bool = False
    int8: bool = True
    pie_check: bool = False
    test_sound: bool = False
    genius: bool = False
    # The vintage machine's set, and whether it was played with 1. Na3.
    vintage: str | None = None
    na3: bool = False
    replug: bool = False
    chessnut: bool = False

    @classmethod
    def of(cls, args: argparse.Namespace) -> "Played":
        return cls(
            scenario=args.scenario,
            radio=not args.no_radio,
            int8=not args.no_int8,
            pie_check=args.pie_check,
            test_sound=args.test_sound,
            genius=args.genius is not None,
            vintage=args.vintage68k.stem if args.vintage68k else None,
            na3=args.na3,
            replug=args.replug,
            chessnut=args.chessnut,
        )


# A native CDC-ACM board as seen on the USB-A port, independent of the firmware lookup.
USB_ID = "04d8:000a"
AIR_ID = "2d80:8003"


def board_checks(log: Log, chessnut: bool) -> list[Check]:
    if chessnut:
        return [
            log.says("USB enumeration", rf"attached: address \d+, full speed, {AIR_ID}"),
            log.says("Air opened", f"Chessnut board opened: {AIR_ID}"),
            log.says("HID descriptor", r"HID output reports: \[21, 0a, 29\]"),
            log.says("the e-board on USB", r'board: connected, "Chessnut board"'),
        ]
    return [
        log.says("USB enumeration", rf"attached: address \d+, full speed, {USB_ID}"),
        log.says(
            "CDC-ACM serial port",
            rf"e-board: [^\n]*opened: {USB_ID}[^\n]*CDC-ACM: line 9600 8N1 done, "
            r"DTR on, RTS on done, read back 9600 8N1",
        ),
        log.says("the e-board on USB", r'board: connected, "FemtoChess emulated board"'),
    ]


def air_checks(device: Log) -> list[Check]:
    move = device.index("position e4")
    lights = (
        device.found(r"output 020a 0a08(?!0{16})[0-9a-f]{16}\b", move) if move is not None else None
    )
    return [
        device.says("real-time mode", r"output 0221 210100\b"),
        device.says("initial position", "position start"),
        seen("LEDs after the player's move", lights),
    ]


def start_checks(log: Log, chessnut: bool = False) -> list[Check]:
    """The firmware up, its e-board and its touch panel."""
    # A tap's interrupt may come after the tick that read the panel first: the line that it
    # works, if it ever does.
    touch = log.found(r"its interrupt works[^\n]*") or log.found(
        r"a finger found without the interrupt[^\n]*"
    )
    return [
        crash(log),
        threads(log),
        log.says("resources restored and CRC verified", r"Zstd assets: [^\n]*"),
        log.says("application started", r"the application started in [^\n]*"),
        log.says("PIE kernels installed", r"Maia's int8 kernels on the PIE installed[^\n]*"),
        log.says("Gaia's PIE kernels installed", r"Gaia's P4-B kernels on the PIE installed[^\n]*"),
        *board_checks(log, chessnut),
        log.never("USB transfers", r"e-board: [^\n]*a USB transfer failed[^\n]*"),
        seen("touch", touch),
    ]


def pie_checks(log: Log, played: Played) -> list[Check]:
    """The kernels compared with Rust's at the boot (`--pie-check`)."""
    checks = [
        log.never(
            "PIE check: no difference", r"PIE check: [^\n]*(?:DIFFERENT|FAILED|NOT as)[^\n]*"
        ),
        log.says("PIE check", r"PIE check: all equal[^\n]*"),
        log.says("PIE check: Maia passed", r"PIE check: passed: Maia[^\n]*"),
        log.says("PIE check: Gaia's kernels", r"PIE check: Gaia's kernels: all equal[^\n]*"),
        log.says(
            "PIE check: Gaia's evaluations", r"PIE check: Gaia's evaluations: all \d+ equal[^\n]*"
        ),
        log.says("PIE check: Gaia's searches", r"PIE check: Gaia's searches: [^\n]*"),
        log.says("PIE check: Gaia passed", r"PIE check: passed: Gaia[^\n]*"),
    ]
    if played.int8:
        checks.append(log.says("PIE check: Maia's passes", r"PIE check: Maia on [^\n]*equal[^\n]*"))
    return checks


def replies_check(log: Log, name: str, expected: list[str]) -> Check:
    """The engine's replies are those of its reference game."""
    replies = re.findall(r"game: the engine plays \S+ \((\w+)\)", log.text)
    detail = " ".join(replies) or "none"
    if replies != expected:
        detail += f", expected {' '.join(expected)}"
    return Check(f"{name} replies", replies == expected, detail)


def opponent_checks(log: Log, played: Played) -> list[Check]:
    """The opponent of the options: Maia, or a vintage machine with its replies and its code."""
    if played.genius:
        return [
            log.says("Genius 68030", r"vintage programs: [^\n]*gen32"),
            replies_check(log, "Genius", GENIUS),
            log.says("68k JIT", r"68k JIT: \d+ bytes at SRAM offset \d+"),
        ]
    if not played.vintage:
        checks = [log.says("Maia in int8", r"Maia's network in int8[^\n]*")]
        if not played.int8:
            checks.append(log.says("Maia quantized while read", r"Maia: no int8 file[^\n]*"))
        return checks
    name = played.vintage
    checks = [log.says(f"Vintage {name}", rf"vintage programs: [^\n]*{re.escape(name)}")]
    machine = MACHINES.get(name)
    expected = AFTER_E4.get(name)
    if machine and played.na3:
        expected = machine.after_na3
    if expected:
        checks.append(replies_check(log, name, expected))
    if machine and machine.sram_loop:
        checks.append(log.says("68k JIT", r"68k JIT: \d+ bytes at SRAM offset \d+"))
    if machine and machine.linked:
        core = machine.linked
        checks.append(log.says(f"{core} linked code", rf"{core} JIT: linked [^\n]*"))
    return checks


def short_checks(out: pathlib.Path, log: Log) -> list[Check]:
    """A move and the screen that shows it."""
    move = r"game: \S+ \(e2e4\) on the board, by the player"
    return [
        log.says("game: new game", r"game: a new game"),
        log.says("game: the player's move", move),
        log.says("game: engine's move", r"game: the engine plays [^\n]*"),
        seen("the move on the screen, its frame", frame_after(out, log.time(move), "move")),
    ]


def replug_check(log: Log) -> Check:
    """A fresh dump after enumeration must precede the next move in the same game."""
    cursor = 0
    name = "USB disconnection and game recovery"
    if error := log.found(r"usb_host_device_free_all returned [^\n]*"):
        return Check(name, False, error)
    for event in (
        "on the board, by the engine",
        "USB e-board unplugged",
        "board lost:",
        rf"attached: address \d+, full speed, {USB_ID}",
        f"USB e-board opened: {USB_ID}",
        "board: connected,",
        "board: its pieces ",
        "game: the board's link back",
        "on the board, by the player",
        "game: over,",
    ):
        index = log.index(event, cursor)
        if index is None:
            return Check(name, False, f"missing {event}")
        if cursor and "game: a new game" in log.text[cursor:index]:
            return Check(name, False, "game restarted")
        cursor = index + 1
    return Check(name, True, "link restored and play resumed")


def game_checks(log: Log) -> list[Check]:
    return [
        log.says("game: new game", r"game: a new game"),
        log.says("game: engine's move", r"game: the engine plays [^\n]*"),
        log.says("game: takeback", r"game: \d+ move\(s\) taken back"),
        log.says("game: over", r"game: over, Draw\b[^\n]*"),
    ]


def maia_kept(log: Log) -> Check:
    """Against Maia, Maia is read once and never put away for the analysing Gaia."""
    gaia_at = log.index(r"engine: Gaia, in ")
    maia_part = Log(log.text[:gaia_at])
    built = len(maia_part.all(r"Maia's network in int8"))
    away = maia_part.found(r"put away for the analysing Gaia|engine: Maia[^\n]* comes back")
    return Check(
        "Maia read once, never put away against Maia",
        built == 1 and away is None,
        f"Maia built {built} time(s), {away or 'never put away'}",
    )


def tutor_checks(out: pathlib.Path, log: Log) -> list[Check]:
    share = r"tutor: \d+\.+ [^:\n]+: [^\n]*\(from Maia\)"
    verdicts = (r"tutor: \d+\.+ \S+ \?+: [^\n]*", r"tutor: \d+\.+ [^\n]* at depth [^\n]*")
    gaia_at = log.index(r"engine: Gaia, in ")
    against_gaia = Log(log.text[gaia_at:] if gaia_at is not None else "")

    def frame(name: str, pattern: str, file: str, part: Log = log) -> Check:
        return seen(name, frame_after(out, part.time(pattern), file))

    return [
        log.says("game from the Ruy Lopez", r"game: a new game"),
        log.says("Gaia built beside Maia", r"analysis: Gaia built in [^\n]*beside Maia[^\n]*"),
        log.says("the judge's lines", r"tutor: the judge's lines before \d+\.[^\n]*"),
        log.says("Bb5: its players' share", r"tutor: \d+\. Bb5: [^\n]*"),
        log.says("Bb5: its verdict", r"tutor: \d+\. Bb5 \?[^\n]*"),
        frame(
            "the tutor's screen, its frame",
            r"tutor: \d+\. Bb5 \?[^\n]*stops the game",
            "blunder",
        ),
        log.says("Take back", r"game: \d+ move\(s\) taken back"),
        log.says("O-O: its players' share", r"tutor: \d+\. O-O: [^\n]*"),
        frame("the share in the game's news, its frame", r"tutor: \d+\. O-O: ", "players-share"),
        log.says("the hint", r"game: the hint, [^\n]*"),
        frame("the hint, its frame", r"game: the hint, ", "hint"),
        maia_kept(log),
        log.says("Gaia the opponent", r"engine: Gaia, in [^\n]*"),
        log.says("the tutor's Maia beside Gaia", r"tutor: its Maia is the one that played[^\n]*"),
        against_gaia.says("a share from Maia against Gaia", share),
        frame("the share from Maia, its frame", share, "maia-share", against_gaia),
        seen(
            "a verdict against Gaia",
            against_gaia.found(verdicts[0]) or against_gaia.found(verdicts[1]),
        ),
        log.says("game: over", r"game: over[^\n]*"),
    ]


def radio_checks(log: Log, dump: str | None) -> list[Check]:
    """Wi-Fi and what it reaches, Bluetooth LE and what the phone read (`dump`)."""
    return [
        log.says("Wi-Fi joined", r"wifi: joined[^\n]*"),
        log.says("SNTP", r"clock: set from the network's time[^\n]*"),
        log.says("FemtoChess Web: a page", r"emu: FemtoChess Web, its page: HTTP/1.1 200[^\n]*"),
        log.says(
            "FemtoChess Web: a pairing", r"emu: FemtoChess Web, a pairing: HTTP/1.1 200[^\n]*"
        ),
        log.says("Local pages", rf"{re.escape(LOCAL_PAGES)} \S+"),
        log.says("HTTPS", r"emu: HTTPS GET \S+: 200 in [^\n]*"),
        log.says("mDNS query", r"emu: mDNS: [^\n]*"),
        log.says("BLE: Pegasus advertising", r"advertising as \"PCS-REVII-081500\""),
        log.says("BLE: phone connected", r"phone app connected|a phone connected[^\n]*"),
        seen("BLE: phone's board dump", dump),
    ]


def sound_checks(out: pathlib.Path, test_sound: bool) -> list[Check]:
    seconds = heard(out / "sound.wav", out / "sound-heard.wav")
    checks = [Check("sound", seconds > 0, f"{seconds:.1f} s heard")]
    if test_sound:
        hz = pitch(out / "sound-heard.wav")
        in_tune = hz is not None and abs(hz - TEST_SOUND) <= OUT_OF_TUNE
        detail = "none" if hz is None else f"{hz:.1f} Hz"
        checks.append(Check("test sound's pitch", in_tune, detail))
    return checks


def checks(out: pathlib.Path, played: Played, user: Player, dump: str | None) -> list[Check]:
    """The run's checks, from what it left in `out`."""
    log = Log((out / "p4.log").read_text(errors="replace"))
    short = played.scenario == "short"
    found = [*bring_up(log, played.radio), user.finished(), *start_checks(log, played.chessnut)]
    if played.replug:
        found.append(replug_check(log))
    if played.chessnut:
        found += air_checks(Log((out / "eboard.log").read_text(errors="replace")))
    if played.pie_check:
        found += pie_checks(log, played)
    if short:
        found += short_checks(out, log)
    else:
        found += opponent_checks(log, played)
        found += game_checks(log) if played.scenario == "game" else tutor_checks(out, log)
    found += heap_marks(log)
    found.append(log.says("Ethernet DHCP", r"ethernet: address 10\.0\.3\.2\b"))
    if played.radio:
        found += radio_checks(log, dump)
    found.append(seen("frames", frame_count(out)))
    if not short:
        found += sound_checks(out, played.test_sound)
        found.append(seen("game saved on the card", read_games(out)))
    return found
