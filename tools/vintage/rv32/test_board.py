import argparse
import contextlib
import csv
import io
import tempfile
import unittest
from collections import Counter
from collections.abc import Iterable, Sequence
from pathlib import Path
from unittest.mock import patch

import block_order
import board
import cache_trials
import trace_trials
import trials
from run import MOVES


class BoardTest(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.refs = board.references()
        self.trace = ""
        for move in ("b1a3", "g2g4"):
            reply = self.refs["risc2500", move]
            self.trace += f"BOARDTEST BEGIN risc2500 {move}\n"
            for phase in board.PHASES:
                self.trace += f"P4COUNTERS {phase} 5000000000 1 2 3 4\n"
                self.trace += f"BOARDTEST PHASE {phase} 20 10\n"
            self.trace += f"BOARDTEST END risc2500 {move} {reply} 30\n"

    def decode(self, trace: str, *options: str) -> None:
        log = self.root / "trial.log"
        log.write_text(trace)
        args = ["board.py", "--out", str(self.root), "--sets", "risc2500", *options, str(log)]
        with patch("sys.argv", args), contextlib.redirect_stdout(io.StringIO()):
            board.main()

    def test_cache_traffic_is_paired_with_the_right_phase(self) -> None:
        log = self.root / "cache.log"
        refs = {
            ("risc2500", move): {
                "reply": self.refs["risc2500", move],
                **{p + "_s": "0.000020" for p in board.PHASES},
            }
            for move in ("b1a3", "g2g4")
        }
        text = "P4L2 131072\n" + self.trace + "BOARDTEST FINISHED 1\n"
        for i, phase in enumerate(board.PHASES):
            marker = f"BOARDTEST PHASE {phase}"
            text = text.replace(marker, f"P4CACHE {phase} {i} 1 2 3 4 5 6 7 8 9\n{marker}")
        log.write_text(text)
        rows = list(cache_trials.decode(log, Counter(), refs))
        self.assertEqual(len(rows), 6)
        for row in rows:
            sample = dict(zip(cache_trials.HEADER, row, strict=True))
            self.assertEqual(sample["l2_kib"], 128)
            self.assertEqual(sample["cycles"], 5000000000)
            self.assertEqual(sample["l1_i1_hit"], board.PHASES.index(sample["phase"]))
            self.assertEqual(sample["l2_d1_writes"], 9)
        for bad in (
            text.replace("P4CACHE boot", "P4CACHE input"),
            text.replace("P4CACHE search", "P4CACHE search 1"),
            text.replace("P4L2 131072", "P4L2 0"),
            text.replace("P4L2 131072", "P4L2 262144"),
            text + "pthread: Failed to create task!\n",
            text.replace("P4CACHE input", "SKIP input"),
            text.replace("5 6 7 8 9", "5 6 7 8 4294967295"),
        ):
            log.write_text(bad)
            with self.assertRaises(ValueError):
                list(cache_trials.decode(log, Counter(), refs))
        log.write_text(text.replace("P4L2 131072", "P4L2 262144\nP4V5PSRAM true"))
        self.assertEqual(list(cache_trials.decode(log, Counter(), refs))[0][0], 256)

    def test_locality_counters_are_separate_for_each_mode(self) -> None:
        log = self.root / "locality.log"
        refs = {
            ("risc2500", move): {
                "reply": self.refs["risc2500", move],
                **{p + "_s": "0.000020" for p in board.PHASES},
            }
            for move in ("b1a3", "g2g4")
        }
        text = "P4L2 262144\nP4V5PSRAM true\nP4ENGINEPSRAM true\n"
        modes = ["Baseline", "Chains", "Dense", "Combined"]
        for i, mode in enumerate(modes):
            section = self.trace
            for phase in board.PHASES:
                marker = f"BOARDTEST PHASE {phase}"
                section = section.replace(
                    marker, f"P4CACHE {phase} 0 1 {i} 3 4 5 6 7 8 9\n{marker}"
                )
            text += f"BOARDTEST TRACE {mode}\n{section}"
        text += "BOARDTEST FINISHED 1\n"
        log.write_text(text)
        rows = list(cache_trials.decode(log, Counter({256: 1}), refs, modes=cache_trials.LOCALITY))
        self.assertEqual(len(rows), 24)
        for i, row in enumerate(rows):
            sample = dict(zip(["mode", *cache_trials.HEADER], row, strict=True))
            self.assertEqual(sample["mode"], modes[i // 6].lower())
            self.assertEqual(sample["trial"], 2)
            self.assertEqual(sample["l1_i1_reads"], i // 6)
        for bad in (
            text.replace("Combined", "Chains"),
            text.replace("Dense", "Unknown"),
            text.replace("P4ENGINEPSRAM true", "P4ENGINEPSRAM false"),
            text.replace("P4CACHE search", "SKIP search", 1),
        ):
            log.write_text(bad)
            with self.assertRaises(ValueError):
                list(cache_trials.decode(log, Counter(), refs, modes=cache_trials.LOCALITY))

        for group, expected in (
            (cache_trials.BUDGET, ["combined", "budget", "reuse", "widebudget"]),
            (cache_trials.BYTES, ["reuse", "pairs", "delayed", "fused"]),
            (cache_trials.RETURNS, ["pairs", "mono", "multi", "fanout"]),
            (cache_trials.SPLIT, ["multi", "split", "islands", "cluster"]),
            (cache_trials.LIVE, ["cluster", "sink", "narrow", "live"]),
            (cache_trials.LOOPS, ["sink", "scan", "probe", "walk"]),
            (cache_trials.WIDTH, ["walk", "extend", "copies", "flow"]),
            (cache_trials.DEADLINES, ["flow", "counted", "longbudget", "longcounted"]),
            (cache_trials.MEMORY, ["longcounted", "packed", "paired", "vector"]),
            (cache_trials.BURSTS, ["longcounted", "stream", "burst", "compactburst"]),
            (cache_trials.SCHEDULE, ["stream", "latency", "stagger", "ahead"]),
            (cache_trials.BYTE_TEST, ["latency", "latebyte", "bytetest", "latetest"]),
            (cache_trials.RELATIVE, ["latency", "relboard", "relstack", "relset"]),
        ):
            capture = text
            for old, new in reversed(list(zip(modes, group, strict=True))):
                capture = capture.replace("TRACE " + old, "TRACE " + new)
            if group in (
                cache_trials.MEMORY,
                cache_trials.BURSTS,
                cache_trials.SCHEDULE,
                cache_trials.BYTE_TEST,
                cache_trials.RELATIVE,
            ):
                log.write_text(capture)
                with self.assertRaisesRegex(ValueError, "copy verification"):
                    list(cache_trials.decode(log, Counter(), refs, modes=group))
                capture = "P4COPY verified\n" + capture
            log.write_text(capture)
            rows = list(cache_trials.decode(log, Counter(), refs, modes=group))
            self.assertEqual([r[0] for r in rows[::6]], expected)
            with self.assertRaises(ValueError):
                list(cache_trials.decode(log, Counter(), refs, modes=cache_trials.LOCALITY))

    def test_inventory(self) -> None:
        catalogue = board.machines(board.MACHINES.read_text(encoding="utf-8"))
        names = {p["set"] for p in catalogue if p["archive"]}
        self.assertEqual(set(self.refs), {(s, m) for s in names for m in board.DEFAULT_OPENINGS})

    def test_only_fresh_games_give_opening_replies(self) -> None:
        replies = board.references(MOVES)
        for machine, capture in (("cmking05", "after"), ("spechess", "consoles")):
            with (board.HERE / f"corep4x/p4-369-{capture}.csv").open() as source:
                expected = {
                    row["played"]: row["reply"]
                    for row in csv.DictReader(source)
                    if row["set"] == machine and row["turn"] == "start"
                }
            self.assertEqual(set(expected), set(board.DEFAULT_OPENINGS))
            self.assertEqual({m: r for (s, m), r in replies.items() if s == machine}, expected)

    def check_osa_references(self, module: str, count: int, suffixes: Iterable[str]) -> None:
        names = {name for name, _ in self.refs if name.startswith("osa_" + module)}
        self.assertEqual(len(names), count)
        self.check_captures(module, names, suffixes)

    def check_captures(
        self,
        module: str,
        names: Iterable[str],
        suffixes: Iterable[str],
        moves: Sequence[str] = board.DEFAULT_OPENINGS,
        *,
        capture_stem: str | None = None,
        additional: tuple[str, ...] = (),
    ) -> None:
        games = {}
        for reference in (module, *additional):
            with (board.HERE / f"{reference}.csv").open() as source:
                for row in csv.DictReader(source):
                    key = row["set"], row["played"]
                    self.assertNotIn(key, games)
                    games[key] = row
        self.assertEqual(set(games), {(s, m) for s in names for m in moves})
        refs = board.references(moves)
        for suffix in suffixes:
            remaining = games.copy()
            stem = capture_stem or f"p4-229-{module}"
            path = board.HERE / "corep4x" / f"{stem}{suffix}.csv"
            with path.open() as capture:
                for row in csv.DictReader(capture):
                    key = row["set"], row["played"]
                    ref = remaining.pop(key)
                    self.assertEqual(row["reply"], refs[key])
                    for phase in board.PHASES:
                        expected = float(ref[phase + "_s"]) * 1e6
                        actual = int(row[phase + "_guest_us"])
                        self.assertLess(abs(actual - expected), 1, (key, phase))
            self.assertFalse(remaining)

    def test_maestro_references(self) -> None:
        self.check_osa_references("maestro", 12, ("-before", ""))

    def test_analyst_references(self) -> None:
        self.check_osa_references("analyst", 8, ("",))

    def test_sparc_references(self) -> None:
        self.check_osa_references("sparc", 2, ("-before", "", "-2", "-3"))

    def test_elite_2265_references(self) -> None:
        moves = board.parse_openings("b1a3 g2g4 e2e4 d2d4 g2g3")
        self.check_captures("elite2265", {"feagv2", "feagv3", "feagv4a", "feagv4b"}, ("",), moves)
        for name, control, different in (
            ("feagv2", "feagv4b", {"e2e4", "d2d4", "g2g3"}),
            ("feagv3", "feagv4a", {"e2e4", "g2g3"}),
        ):
            small = self.check_openings(name, moves)
            large = self.check_openings(control, moves)
            self.assertEqual({m for m in small if small[m] != large[m]}, different)

    def test_elite_2325_references(self) -> None:
        moves = board.parse_openings("b1a3 g2g4 e2e4 d2d4 g2g3")
        profiles = {
            "feagv6",
            "feagv6_oc",
            "feagv7a_oc",
            "feagv7c_oc",
            "feagv7b",
            "feagv7a",
            "feagv7c",
        }
        self.check_captures("elite2325", profiles, ("",), moves)
        replies = {name: self.check_openings(name, moves) for name in profiles}
        self.assertEqual(replies["feagv6"], replies["feagv7b"])
        self.assertEqual(replies["feagv6"], replies["feagv6_oc"])
        for name in ("feagv7a", "feagv7c"):
            base, fast = replies[name], replies[name + "_oc"]
            self.assertEqual({m for m in base if base[m] != fast[m]}, {"d2d4", "g2g3"})

    def test_almeria_motorised_and_chessmachine_references(self) -> None:
        profiles = {
            "alm16a",
            "alm32",
            "alm32_oc",
            "alm32_oc_alt",
            "grandmas",
            "fphantom",
            "cphantom",
            "emirage",
            "chessm31",
        }
        self.check_captures(
            "additions364",
            profiles,
            ("-repeat",),
            capture_stem="p4-364",
            additional=("chessmachine",),
        )

    def test_final_chesscard_references(self) -> None:
        profiles = {"fcc20", "fcc36", "fcc10", "fcc15"}
        self.check_captures("chesscard", profiles, ("",), MOVES)
        for name in profiles:
            replies = self.check_openings(name, MOVES)
            self.assertEqual(replies["e2e4"], "d7d5" if name == "fcc15" else "e7e5")

    def test_elite_v9_references(self) -> None:
        moves = board.parse_openings("b1a3 g2g4 e2e4 d2d4 g2g3 a2a4 g1h3 c2c3")
        profiles = {
            "feagv9" + revision + clock for revision in ("", "a", "b", "c") for clock in ("", "_oc")
        }
        self.check_captures("elitev9-before", profiles, ("",), moves)
        self.check_captures("elitev9", profiles, ("",), MOVES)
        replies = {name: self.check_openings(name, MOVES) for name in profiles}
        for revision in ("", "a", "b", "c"):
            base = replies["feagv9" + revision]
            fast = replies["feagv9" + revision + "_oc"]
            self.assertEqual(
                {m: (base[m], fast[m]) for m in base if base[m] != fast[m]},
                {
                    "a2a4": ("e7e5", "d7d5"),
                    "d2d4": ("g8f6", "d7d5"),
                    "e2e4": ("e7e5", "e7e6"),
                    "g2g3": ("e7e5", "d7d5"),
                },
            )

    def test_elite_v9_jit_preserves_guest_time(self) -> None:
        def phases(suffix: str) -> dict[tuple[str, str], tuple[str, ...]]:
            with (board.HERE / f"elitev9{suffix}.csv").open() as source:
                return {
                    (r["set"], r["played"]): (r["reply"], r["boot_s"], r["input_s"], r["search_s"])
                    for r in csv.DictReader(source)
                }

        optimized = phases("")
        for key, expected in phases("-before").items():
            self.assertEqual(optimized[key], expected, key)

    def test_star_sapphire_references(self) -> None:
        self.check_captures("ssapphire-openings", {"ssapphire"}, ("", "-2", "-3"), MOVES)
        replies = self.check_openings("ssapphire", MOVES)
        self.assertEqual(replies["b1a3"], "d7d5")
        self.assertEqual(replies["e2e4"], "e7e5")
        self.assertEqual(replies["c2c4"], "c7c5")

    def test_star_sapphire_game_across_reboots(self) -> None:
        # Wall times vary. The same game must consume the same guest time.
        reference = None
        for suffix in ("", "-2", "-3"):
            path = board.HERE / "corep4x" / f"p4-229-ssapphire-line{suffix}.csv"
            with path.open() as capture:
                rows = list(csv.DictReader(capture))
            self.assertEqual(len(rows), 15)
            game = []
            for turn, row in enumerate(rows, 1):
                self.assertEqual((row["set"], int(row["turn"])), ("ssapphire", turn))
                guest = int(row["search_guest_us"])
                wall = int(row["search_wall_us"])
                self.assertAlmostEqual(guest / wall, float(row["search_x"]), delta=1e-6)
                game.append((row["played"], row["reply"], guest))
            if reference is None:
                reference = game
            self.assertEqual(game, reference)

    def test_selected_openings(self) -> None:
        first = self.trace.split("BOARDTEST BEGIN risc2500 g2g4")[0]
        self.decode(first, "--openings", "b1a3")
        with self.assertRaises(SystemExit):
            self.decode(first, "--openings", "b1a3 g2g4")

    def test_invalid_openings(self) -> None:
        for value in ("", "b1a3 b1a3", "e2e4 e7e5"):
            with self.assertRaises(argparse.ArgumentTypeError):
                board.parse_openings(value)

    def test_genius66_references(self) -> None:
        originals = {"gen32", "gen32a", "gen32l"}
        variants = {name + "_oc" for name in originals}
        self.check_captures("genius66", originals | variants, ("-before", "", "-2", "-3"))
        for name in variants:
            self.check_openings(name)

    def test_modular24_references(self) -> None:
        originals = {"port32", "port32a", "port32b", "lyon32", "van32", "lond32"}
        variants = {name + "_oc" for name in originals}
        self.check_captures("modular24", originals | variants, ("-before", "", "-2", "-3"))
        for name in variants:
            self.check_openings(name)

    def test_berlin24_references(self) -> None:
        originals = {"berl16", "berl16a", "berl16l"}
        variants = {name + "_oc" for name in originals}
        self.check_captures("berlin24", originals | variants, ("-before", "-42k", ""))
        for name in variants:
            self.check_openings(name)

    def test_cc1_references(self) -> None:
        names = {"cc1", "cc1x"}
        self.check_captures("cc1", names, ("",))
        for name in names:
            self.check_openings(name)

    def test_conic_references(self) -> None:
        names = {"cncchess2", "cncchess2x"}
        self.check_captures("conic", names, ("",))
        for name in names:
            self.check_openings(name)

    def test_saitek_dpp_references(self) -> None:
        names = {"corona", "coronax", "tking", "tkingx"}
        self.check_captures("saitek-dpp", names, ("",))
        for name in ("coronax", "tkingx"):
            self.check_openings(name)

    def test_milano_references(self) -> None:
        names = {"milano10", "milanoa10", "nshort10", "nshort20"}
        self.check_captures("milano", names, ("-before", ""))
        self.check_openings("nshort20")

    def test_conchess_references(self) -> None:
        self.check_captures("conchess", {"concams", "concams5", "concams8"}, ("",))
        self.check_openings("concams8")

    def check_openings(
        self, name: str, moves: Sequence[str] = board.DEFAULT_OPENINGS
    ) -> dict[str, str]:
        with (board.HERE / f"{name}-openings.csv").open() as source:
            replies = {r["played"]: r["reply"] for r in csv.DictReader(source)}
        pawns = {f"{file}2{file}{rank}" for file in "abcdefgh" for rank in "34"}
        self.assertEqual(set(replies), pawns | {"b1a3", "b1c3", "g1f3", "g1h3"})
        refs = board.references(moves)
        for move in moves:
            self.assertEqual(replies[move], refs[name, move])
        return replies

    def test_v11_r40_cache_comparison(self) -> None:
        baseline = cache_trials.fidelity_r40_references(128)
        current = cache_trials.fidelity_r40_references(256)
        self.assertEqual(len(baseline), 6)
        self.assertEqual(len(current), 24)
        self.assertEqual(
            {name for name, _ in current},
            {"feagv10", "feagv11", "tascr40", "tascr40a", "tascr40b", "tascr40g"},
        )
        for key, row in baseline.items():
            self.assertEqual(current[key], row)
        with self.assertRaises(ValueError):
            cache_trials.fidelity_r40_references(512)

    def test_v11_r40_requires_default_layout_and_both_stack_markers(self) -> None:
        log = self.root / "stacks.log"
        for kib, psram in ((128, "false"), (256, "true")):
            config = f"P4L2 {kib * 1024}\nP4V5PSRAM {psram}\n"
            end = "BOARDTEST FINISHED 1\n"
            log.write_text(config + end)
            with self.assertRaisesRegex(ValueError, "stack configuration"):
                list(cache_trials.decode(log, Counter(), None))
            log.write_text(config + f"P4ENGINEPSRAM {psram}\nBOARDTEST TRACE Baseline\n" + end)
            with self.assertRaisesRegex(ValueError, "default 68040 layout"):
                list(cache_trials.decode(log, Counter(), None))

    def test_v11_r40_board_phases_match_qemu(self) -> None:
        refs = {kib: cache_trials.fidelity_r40_references(kib) for kib in (128, 256)}
        expected = {
            (kib, trial, key, phase)
            for kib, games in refs.items()
            for trial in range(1, 4)
            for key in games
            for phase in board.PHASES
        }
        with (board.HERE / "corep4x" / "p4-229-v11-r40.csv").open() as source:
            for row in csv.DictReader(source):
                kib, trial = int(row["l2_kib"]), int(row["trial"])
                key, phase = (row["set"], row["played"]), row["phase"]
                expected.remove((kib, trial, key, phase))
                ref = refs[kib][key]
                self.assertEqual(row["reply"], ref["reply"])
                self.assertLess(abs(int(row["guest_us"]) - float(ref[phase + "_s"]) * 1e6), 1)
                self.assertGreater(int(row["wall_us"]), 0)
        self.assertFalse(expected)

    def test_four_opening_references(self) -> None:
        games = cache_trials.references(z8=True) | cache_trials.references(u880=True)
        games.update(cache_trials.references(korchnoi=True))
        games.update(cache_trials.references(r40=True))
        for name in (
            "miniscco",
            "cac_z8",
            "cbo_z8",
            "lc80e",
            "poly880s",
            "slc1a",
            "cncchess3",
            "tascr40",
            "tascr40a",
            "tascr40b",
            "tascr40g",
        ):
            for move in ("b1a3", "g2g4", "h2h3", "c2c3"):
                row = games[name, move]
                if move in ("b1a3", "g2g4"):
                    self.assertEqual(self.refs[name, move], row["reply"])
                self.assertTrue(all(float(row[p + "_s"]) > 0 for p in board.PHASES))

    def test_hot_chains_preserve_direction_and_reject_cycles(self) -> None:
        heat = {2: 3000, 4: 6000, 6: 7000, 8: 20000, 10: 999}
        size = {pc: 1 for pc in heat}
        edges = Counter({(2, 4): 3000, (6, 2): 4000, (4, 6): 2000, (4, 8): 999, (8, 10): 5000})
        self.assertEqual(block_order.chains(heat, size, edges), [[8], [6, 2, 4]])

    def test_confidence_accounts_for_other_arrivals_and_departures(self) -> None:
        edges = Counter({(2, 4): 3000, (2, 8): 1000, (4, 6): 5000, (8, 6): 3000})
        shares = block_order.confidence([[2, 4, 6], [8]], edges)
        self.assertEqual(list(shares), [75, 62, 0, 0])

    def test_trace_modes_keep_repeated_openings_separate(self) -> None:
        log = self.root / "modes.log"
        refs = {
            ("risc2500", move): {
                "reply": self.refs["risc2500", move],
                **{p + "_s": "0.000020" for p in board.PHASES},
            }
            for move in ("b1a3", "g2g4")
        }
        modes = ["Baseline", "Linear"]
        text = "".join(f"BOARDTEST TRACE {mode}\n{self.trace}" for mode in modes)
        text += "BOARDTEST FINISHED 1\n"
        log.write_text(text)
        rows = list(trace_trials.decode(log, 2, refs, modes))
        self.assertEqual([r[:2] for r in rows], [["baseline", 2]] * 2 + [["linear", 2]] * 2)
        for bad in (
            text.replace("Linear", "Baseline"),
            text.replace("search 20", "search 12"),
            text.replace("END risc2500 b1a3 ", "END risc2500 b1a3 x"),
        ):
            log.write_text(bad)
            with self.assertRaises(ValueError):
                list(trace_trials.decode(log, 2, refs, modes))

    def test_filtered(self) -> None:
        self.decode(self.trace)
        self.assertIn("5000000000", (self.root / "counters.csv").read_text())

    def test_linked(self) -> None:
        self.decode(
            self.trace.replace("P4COUNTERS search", "P4LINKED search 27 21 5\nP4COUNTERS search")
        )
        self.assertIn("cold,search,27,21,5", (self.root / "linked.csv").read_text())

    def test_waits(self) -> None:
        self.decode(
            self.trace.replace(
                "P4COUNTERS search", "P4WAIT search primary 17 2 3 4\nP4COUNTERS search"
            )
        )
        self.assertIn("cold,search,primary,17,2,3,4", (self.root / "waits.csv").read_text())

    def test_trials(self) -> None:
        logs = []
        for wall in (20, 10, 5):
            log = self.root / f"{wall}.log"
            log.write_text(
                self.trace.replace("search 20 10", f"search 20 {wall}") + "BOARDTEST FINISHED\n"
            )
            logs.append(str(log))
        with patch("sys.argv", ["trials.py", "--out", str(self.root), "--sets", "risc2500", *logs]):
            trials.main()
        self.assertIn("search,3,1.0,2.0,4.0", (self.root / "summary.csv").read_text())

    def test_wrong_reply(self) -> None:
        with self.assertRaises(SystemExit) as error:
            self.decode(self.trace.replace("e7e5", "a7a5", 1))
        self.assertEqual(error.exception.code, 1)

    def test_recorded_trials_verify_black_and_summarise_each_turn(self) -> None:
        expected = trials.recorded("risc2500")
        args = ["trials.py", "--out", str(self.root), "--sets", "risc2500", "--golden"]
        for wall in (20, 10, 5):
            log = self.root / f"{wall}.log"
            trace = self.trace
            for (name, turn), (played, reply) in expected.items():
                trace += f"BOARDTEST LINE {name} {turn} {played}\n"
                if turn == 1:
                    trace += "BOARDTEST PHASE boot 20 10\n"
                trace += "BOARDTEST PHASE input 20 10\n"
                trace += f"BOARDTEST PHASE search 20 {wall}\nBOARDTEST REPLY {reply}\n"
            log.write_text(trace + "BOARDTEST FINISHED\n")
            args.append(str(log))
        with patch("sys.argv", args):
            trials.main()
            with (self.root / "line-summary.csv").open() as source:
                rows = list(csv.DictReader(source))
            self.assertEqual(len(rows), len(expected))
            for row in rows:
                self.assertEqual(
                    [row[key] for key in ("min_x", "median_x", "max_x")], ["1.0", "2.0", "4.0"]
                )
            first = Path(args[-3])
            first.write_text(first.read_text().replace("BOARDTEST REPLY ", "BOARDTEST REPLY x", 1))
            with self.assertRaises(ValueError):
                trials.main()

    def test_missing_reference(self) -> None:
        del self.refs["risc2500", "b1a3"]
        with (
            patch.object(board, "references", return_value=self.refs),
            self.assertRaises(SystemExit),
        ):
            self.decode(self.trace)

    def test_incomplete(self) -> None:
        with self.assertRaisesRegex(ValueError, "incomplete timing"):
            self.decode(self.trace.replace("PHASE boot", "PHASE skipped", 1))

    def test_duplicate(self) -> None:
        with self.assertRaisesRegex(ValueError, "duplicate trial"):
            self.decode(self.trace * 2)

    def test_continuations_cannot_overwrite_a_trial_or_skip_a_turn(self) -> None:
        line = (
            "BOARDTEST LINE risc2500 1 a2a3\n"
            "BOARDTEST PHASE boot 20 10\n"
            "BOARDTEST PHASE input 20 10\n"
            "BOARDTEST PHASE search 20 10\n"
            "BOARDTEST REPLY d7d5\n"
        )
        self.decode(self.trace + line, "--line", "risc2500 a2a3")
        for bad in (
            line * 2,
            line.replace(" 1 ", " 2 ").replace("BOARDTEST PHASE boot 20 10\n", ""),
            line + "BOARDTEST LINE risc2500 2 e2e4\n",
            "BOARDTEST BEGIN mm4 b1a3\n" + line,
            line.replace("search 20 10", "search 20 0"),
        ):
            with self.subTest(trace=bad), self.assertRaises(ValueError):
                self.decode(self.trace + bad)

    def test_one_recorded_line_per_machine_and_no_missing_or_changed_reply(self) -> None:
        expected = trials.recorded("feagv5 feagv11")
        self.assertEqual(len(expected), 12)
        white = trials.white_moves(expected)
        self.assertEqual(len(white.split(",")), 2)
        self.assertEqual(board.expected_moves(white), {k: v[0] for k, v in expected.items()})
        for invalid in ("", "mm4", "mm4 a2a3,mm4 e2e4", "mm4 a2a3,"):
            with self.assertRaises(argparse.ArgumentTypeError):
                board.expected_moves(invalid)
        with self.assertRaises(ValueError):
            trials.recorded("feagv11 unknown")
        with self.assertRaises(ValueError):
            trials.recorded("feagv11 feagv11")
        path = self.root / "line.csv"
        rows = [
            [name, turn, played, reply, 20, 10, 2]
            for (name, turn), (played, reply) in expected.items()
        ]
        header = "set turn played reply search_guest_us search_wall_us search_x".split()
        board.write_csv(path, header, rows)
        self.assertEqual(len(trials.check_line(path, expected)), 12)
        for bad in (rows[1:], rows + rows[:1], [[*rows[0][:3], "0000", 20, 10, 2], *rows[1:]]):
            board.write_csv(path, header, bad)
            with self.assertRaises(ValueError):
                trials.check_line(path, expected)
