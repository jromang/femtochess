"""Regression checks for the public catalogue. No ROMs or network required."""

import csv
import re
import unittest
from statistics import median

from build import (
    ADDITIONS,
    HERE,
    MOVES,
    ROOT,
    SURVEY,
    benchmarks,
    catalogue,
    descriptions,
    include_development,
)


class CatalogueTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.data = catalogue()
        cls.profiles = {p["id"]: p for p in cls.data["profiles"]}

    def test_languages(self) -> None:
        languages = {p.stem for p in (ROOT / "crates/i18n/locales").glob("*.ftl")}
        self.assertEqual(set(self.data["languages"]), languages)
        keys = set(re.findall(r'data-text="(\w+)"', (HERE / "index.html").read_text()))
        keys.update(re.findall(r"\bui\.(\w+)", (HERE / "catalogue.js").read_text()))
        for lang in languages:
            messages = self.data["messages"][lang]
            self.assertEqual(set(messages), keys, lang)
            self.assertIn(messages["knight"], messages["speed"], lang)
            self.assertIn("ROM", messages["rights"], lang)

    def test_preview_keeps_the_release_and_marks_only_new_ids(self) -> None:
        released = self.profiles["microchess"]
        stable = dict(profiles=[released], files={}, history={}, photos={})
        include_development(stable, self.data)
        profiles = {p["id"]: p for p in stable["profiles"]}
        self.assertEqual(len(profiles), len(self.profiles))
        self.assertEqual(profiles["microchess"], released)
        self.assertNotIn("development", released)
        self.assertTrue(profiles["alm32"]["development"])
        self.assertEqual(stable["files"], self.data["files"])
        self.assertEqual(stable["photos"], self.data["photos"])
        self.assertIn("emirage", stable["history"])
        promoted = dict(profiles=list(self.data["profiles"]))
        include_development(promoted, self.data)
        self.assertTrue(all("development" not in p for p in promoted["profiles"]))

    def test_different_chips_must_not_replace_a_released_archive(self) -> None:
        stable = dict(profiles=[], files={"hg440": []}, history={}, photos={})
        with self.assertRaises(ValueError):
            include_development(stable, self.data)

    def test_about_texts_are_resolved(self) -> None:
        for key, profile in self.profiles.items():
            for lang, about in profile["about"].items():
                self.assertNotRegex(about, r"[{}]", (key, lang))

    def test_description_aliases(self) -> None:
        chain = "vintage-about-a = { vintage-about-b }\nvintage-about-b = { vintage-about-c }\n"
        self.assertEqual(descriptions(chain + "vintage-about-c = 123")["a"], "123")
        for invalid in [chain, chain + "vintage-about-c = { vintage-about-a }"]:
            with self.assertRaises(ValueError):
                descriptions(invalid)

    def test_histories_and_credits(self) -> None:
        for key, p in self.profiles.items():
            self.assertIn(p["family"], self.profiles)
            self.assertTrue(p["family"] in self.data["history"], key)
            for lang in self.data["languages"]:
                self.assertTrue(p["about"][lang].strip(), (key, lang))
                self.assertTrue(self.data["history"][p["family"]][lang], (key, lang))
        for key, photo in self.data["photos"].items():
            self.assertIn(key, self.profiles)
            self.assertTrue(photo["url"].startswith("https://upload.wikimedia.org/"))
            self.assertTrue(photo["author"])
            self.assertRegex(photo["license"], r"^by(-sa)?/[234]\.0$")

    def test_archive_mapping(self) -> None:
        self.assertIsNone(self.profiles["turochamp"]["archive"])
        self.assertIsNone(self.profiles["microchess"]["archive"])
        self.assertEqual(self.profiles["tascr40b"]["archive"], "tascr30b")
        self.assertEqual(self.profiles["feagv9a_oc"]["archive"], "feagv7a")
        self.assertEqual(self.profiles["mm4"]["modules"], ["hg440"])
        self.assertIn("eoe", self.profiles["fscc9"]["modules"])
        self.assertNotIn("eoe", self.profiles["feas"]["modules"])
        for chips in self.data["files"].values():
            for chip in chips:
                self.assertEqual(set(chip), {"file", "size", "crc32", "sha256"})
                self.assertRegex(chip["sha256"], r"^[0-9a-f]{64}$")

    def test_measurements(self) -> None:
        turing = self.profiles["turochamp"]
        self.assertEqual(turing["speed"], [])
        self.assertEqual(turing["callMs"], [13.556, 11.982])
        self.assertEqual(
            [round(x, 2) for x in self.profiles["microchess"]["speed"]], [14.13, 14.15]
        )
        self.assertEqual([round(x, 3) for x in self.profiles["mm4"]["speed"]], [4.113, 4.116])
        self.assertAlmostEqual(self.profiles["feagv11"]["speed"][0], 1.1178, places=4)
        self.assertAlmostEqual(self.profiles["tascr40b"]["speed"][0], 1.6815, places=4)

    def test_additional_measurements(self) -> None:
        survey = benchmarks(SURVEY)
        additions = benchmarks(ADDITIONS)
        new = additions.keys() - survey.keys()
        self.assertEqual(len(new), 9)
        self.assertIn("chessm31", new)
        for key in new:
            speed = self.profiles[key]["speed"]
            self.assertEqual(speed, additions[key])
            self.assertGreaterEqual(min(speed), 1.2)

    def test_survey_summary(self) -> None:
        survey = benchmarks(SURVEY)
        roms = {key: p for key, p in self.profiles.items() if p["archive"] and key in survey}
        slower = [min(p["speed"]) for p in roms.values()]
        self.assertEqual(len(slower), 492)
        self.assertEqual(
            [sum(x >= limit for x in slower) for limit in (1, 1.2, 2)], [492, 484, 407]
        )
        self.assertAlmostEqual(median(slower), 3.63, places=2)
        below = set()
        with SURVEY.open(newline="") as stream:
            for row in csv.DictReader(stream):
                key = row["set"]
                if key not in roms:
                    continue
                speed = roms[key]["speed"][MOVES.index(row["played"])]
                self.assertAlmostEqual(speed, float(row["search_x"]), delta=0.00000051)
                for phase in ("boot", "input", "search"):
                    if int(row[f"{phase}_guest_us"]) < int(row[f"{phase}_wall_us"]):
                        below.add((key, phase))
        self.assertEqual(below, {("gen32a_oc", "boot"), ("mm4tk", "boot")})


if __name__ == "__main__":
    unittest.main()
