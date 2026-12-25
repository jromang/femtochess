"""The game's and the tutor's summary."""

import pathlib
import re

from harness.game import Game
from harness.measures import STEP, frame_after, heap_marks, heard, logged_at, pitch, read_games
from harness.tutor import TutorGame


def summary(
    out: pathlib.Path,
    game: Game | TutorGame,
    radio: bool,
    ble: str | None,
    test_sound: bool,
    scenario: str,
    int8: bool,
    genius: pathlib.Path | None,
    vintage68k: pathlib.Path | None,
    zstd: bool = False,
) -> None:
    name = vintage68k.stem if vintage68k else None
    log = (out / "p4.log").read_text(errors="replace")
    lines = []
    steps = {}
    for m in STEP.finditer(log):
        n, what, rest = int(m.group(1)), m.group(2), m.group(3)
        status = (
            "FAILED"
            if rest.startswith("FAILED")
            else "skipped"
            if rest.startswith("skipped")
            else "passes"
        )
        steps[n] = (what, status, rest[:150])
    for n in range(1, 20):
        what, status, rest = steps.get(n, ("?", "not reached", ""))
        lines.append(f"{n:2}. {what}: {status} — {rest}")

    def found(pattern: str, after: int = 0) -> str | None:
        m = re.compile(pattern).search(log, after)
        return m.group(0)[:200] if m else None

    def at(pattern: str, after: int = 0) -> tuple[int | None, int | None]:
        m = re.compile(pattern).search(log, after)
        return (m.start(), logged_at(log, m.start())) if m else (None, None)

    codec = "Zstd" if zstd else "DEFLATE"
    checks = [
        ("resources restored and CRC verified", found(rf"{codec} assets: [^\n]*")),
        ("application started", found(r"the application started in [^\n]*")),
        ("PIE kernels installed", found(r"Maia's int8 kernels on the PIE installed[^\n]*")),
        (
            (f"Vintage {name}", found(rf"vintage programs: [^\n]*{name}"))
            if name
            else ("Genius 68030", found(r"vintage programs: [^\n]*gen32"))
            if genius
            else ("Maia in int8", found(r"Maia's network in int8[^\n]*"))
        ),
        ("the e-board on UART1", found(r"board: connected, [^\n]*")),
        # A tap's interrupt may come after the tick that read the panel first: the line that
        # it works, if it ever does.
        (
            "touch",
            found(r"its interrupt works[^\n]*")
            or found(r"a finger found without the interrupt[^\n]*"),
        ),
        ("PIE check", found(r"PIE check: (all equal|DIFFERENT)[^\n]*")),
        ("Gaia's PIE kernels installed", found(r"Gaia's P4-B kernels on the PIE installed[^\n]*")),
        ("PIE check: Gaia's kernels", found(r"PIE check: Gaia's kernels: all equal[^\n]*")),
        (
            "PIE check: Gaia's evaluations",
            found(r"PIE check: Gaia's evaluations: all \d+ equal[^\n]*"),
        ),
        (
            "PIE check: Gaia's searches",
            found(r"PIE check: Gaia's searches: [^\n]*")
            if not found(r"PIE check: Gaia to depth \d+ on [^\n]*DIFFERENT")
            else None,
        ),
        ("PIE check: Gaia passed", found(r"PIE check: passed: Gaia[^\n]*")),
    ]
    # Reference games from the interpreter. The last move replaces 2.d4
    # after takeback, with the machine's current transposition table.
    m68k_replies = {
        "feagv5": ["d7d5", "e7e6", "e7e6"],
        "feagv7": ["e7e6", "d7d5", "g8f6"],
        "feagv10": ["e7e6", "d7d5", "g8f6"],
        "feagv11": ["e7e6", "g8f6", "g8f6"],
        "lyon32t8": ["b8c6", "e7e5", "e7e5"],
        "berlinpl": ["g7g6", "f8g7", "f8g7"],
        "berl32t8p": ["b8c6", "e7e6", "e7e5"],
        "lond32t8": ["g7g6", "g8f6", "f8g7"],
        "fdes2325": ["e7e6", "f8b4", "f8a3"],
    }
    h8s_replies = {key: ["d7d5", "e7e6", "g8f6"] for key in ("sdiamond", "ssapphire")}
    osa_replies = {
        "osa_sparc": ["e7e5", "f8a3", "e5e4"],
        "osa_maestroa": ["e7e5", "f8a3", "f8a3"],
        "osa_maestro": ["e7e5", "e5d4", "f8a3"],
        "osa_analyst": ["e7e5", "e5d4", "f8a3"],
    }
    hmcs_replies = {
        "cpchess2": ["d7d5", "c8f5", "c8f5"],
        "pchess": ["e7e5", "b8c6", "e5e4"],
        "mk12": ["d7d5", "g8f6", "g8f6"],
        "electrio": ["d7d5", "g8f6", "b8c6"],
        "pmicrodx": ["d7d5", "e7e6", "b8c6"],
        "sjunior": ["d7d5", "c7c6", "e7e6"],
        "sroyal": ["d7d5", "b8c6", "b8c6"],
        "granada": ["e7e5", "e5d4", "e5e4"],
        "supra": ["e7e5", "e5d4", "e5e4"],
    }
    avr_replies = {
        "atm18mcc": ["b8c6", "e7e5", "d7d5"],
        "cc2schach": ["b8c6", "e7e5", "d7d5"],
    }
    h8_replies = {
        "osa_bforce": ["d7d5", "e7e6", "e7e6"],
        "diamond2": ["d7d5", "e7e6", "e7e6"],
        "sapphire2": ["e7e5", "f8b4", "f8a3"],
        "cougar": ["e7e6", "g8f6", "d7d5"],
        "gk2100": ["e7e6", "d7d5", "d7d5"],
        "mm6": ["e7e6", "d7d5", "d7d5"],
    }
    expected = None
    if genius:
        expected = ["e7e5", "e5d4", "b8c6"]
    elif name and isinstance(game, Game) and game.first == "b1a3":
        expected = (
            m68k_replies.get(name)
            or h8_replies.get(name)
            or avr_replies.get(name)
            or hmcs_replies.get(name)
            or h8s_replies.get(name)
            or osa_replies.get(name)
        )
    elif name == "feagv10":
        expected = ["e7e6", "d7d5", "d7d5"]
    if expected:
        replies = re.findall(r"game: the engine plays \S+ \((\w+)\)", log)
        checks.append(
            (f"{name or 'Genius'} replies", " ".join(replies) if replies == expected else None)
        )
    linked = name in m68k_replies and name != "feagv5"
    if name == "osa_sparc":
        checks.append(("SPARClite linked code", found(r"SPARClite JIT: linked [^\n]*")))
    if name in avr_replies:
        checks.append(("AVR8 linked code", found(r"AVR8 JIT: linked [^\n]*")))
    if name in h8s_replies:
        checks.append(("H8S linked code", found(r"H8S JIT: linked [^\n]*")))
    if name in h8_replies:
        checks.append(("H8 linked code", found(r"H8 JIT: linked [^\n]*")))
    # The Designer runs linked RAM code without installing an SRAM loop.
    if genius or (linked and name != "fdes2325"):
        checks.append(("68k JIT", found(r"68k JIT: \d+ bytes at SRAM offset \d+")))
    if linked:
        checks.append(("68k linked code", found(r"68k JIT: linked [^\n]*")))
    if not int8 and not genius and not name:
        checks.append(("Maia quantized while read", found(r"Maia: no int8 file[^\n]*")))
    if scenario == "game":
        checks += [
            ("game: new game", found(r"game: a new game")),
            ("game: engine's move", found(r"game: the engine plays [^\n]*")),
            ("game: takeback", found(r"game: \d+ move\(s\) taken back")),
            ("game: over", found(r"game: over[^\n]*")),
        ]
    else:
        gaia_at, _ = at(r"engine: Gaia, in ")
        maia_part = log[:gaia_at] if gaia_at is not None else log
        reread = re.findall(
            r"put away for the analysing Gaia|engine: Maia[^\n]* comes back", maia_part
        )
        maia_built = len(re.findall(r"Maia's network in int8", maia_part))
        _, blunder_ms = at(r"tutor: \d+\. Bb5 \?[^\n]*stops the game")
        _, castle_ms = at(r"tutor: \d+\. O-O: ")
        _, hint_ms = at(r"game: the hint, ")
        maia_share_at, maia_share_ms = at(
            r"tutor: \d+\.+ [^:\n]+: [^\n]*\(from Maia\)", gaia_at or 0
        )
        checks += [
            ("game from the Ruy Lopez", found(r"game: a new game")),
            ("Gaia built beside Maia", found(r"analysis: Gaia built in [^\n]*beside Maia[^\n]*")),
            ("the judge's lines", found(r"tutor: the judge's lines before \d+\.[^\n]*")),
            ("Bb5: its players' share", found(r"tutor: \d+\. Bb5: [^\n]*")),
            ("Bb5: its verdict", found(r"tutor: \d+\. Bb5 \?[^\n]*")),
            ("the tutor's screen, its frame", frame_after(out, blunder_ms, "blunder")),
            ("Take back", found(r"game: \d+ move\(s\) taken back")),
            ("O-O: its players' share", found(r"tutor: \d+\. O-O: [^\n]*")),
            (
                "the share in the game's news, its frame",
                frame_after(out, castle_ms, "players-share"),
            ),
            ("the hint", found(r"game: the hint, [^\n]*")),
            ("the hint, its frame", frame_after(out, hint_ms, "hint")),
            (
                "Maia read once, never put away against Maia",
                f"Maia built {maia_built} time(s), never put away"
                if maia_built == 1 and not reread
                else None,
            ),
            ("Gaia the opponent", found(r"engine: Gaia, in [^\n]*")),
            (
                "the tutor's Maia beside Gaia",
                found(r"tutor: its Maia built in [^\n]*beside Gaia[^\n]*"),
            ),
            (
                "a share from Maia against Gaia",
                found(r"tutor: \d+\.+ [^:\n]+: [^\n]*\(from Maia\)", gaia_at or 0),
            ),
            ("the share from Maia, its frame", frame_after(out, maia_share_ms, "maia-share")),
            (
                "a verdict against Gaia",
                (
                    found(r"tutor: \d+\.+ \S+ \?+: [^\n]*", gaia_at)
                    or found(r"tutor: \d+\.+ [^\n]* at depth [^\n]*", gaia_at)
                )
                if gaia_at is not None
                else None,
            ),
            ("game: over", found(r"game: over[^\n]*")),
        ]
    checks += heap_marks(log)
    checks.append(("Ethernet DHCP", found(r"ethernet: address 10\.0\.3\.2\b")))
    if radio:
        checks += [
            ("Wi-Fi joined", found(r"wifi: joined[^\n]*|joined \"[^\n]*")),
            ("SNTP", found(r"clock: set from the network's time[^\n]*")),
            ("HTTPS", found(r"emu: HTTPS GET[^\n]*")),
            ("mDNS query", found(r"emu: mDNS[^\n]*")),
            ("BLE: Pegasus advertising", found(r"advertising as \"PCS-REVII-081500\"")),
            ("BLE: phone connected", found(r"phone app connected|a phone connected[^\n]*")),
            ("BLE: phone's board dump", ble),
        ]
    frames = sorted((out / "frames").glob("*.png")) if (out / "frames").exists() else []
    seconds = heard(out / "sound.wav", out / "sound-heard.wav")
    checks += [
        ("frames", f"{len(frames)} PNG" if frames else None),
        ("sound", f"{seconds:.1f} s heard" if seconds > 0 else None),
    ]
    if test_sound:
        checks.append(("test sound's pitch", pitch(out / "sound-heard.wav")))
    pgn = read_games(out)
    checks.append(("game saved on the card", pgn))
    lines.append("")
    for what, result in checks:
        lines.append(f"{'ok ' if result else 'NO '} {what}: {result or '-'}")
    lines.append("")
    lines.append("events: " + "; ".join(game.events))
    text = "\n".join(lines)
    (out / "summary.txt").write_text(text + "\n")
    print(text)
