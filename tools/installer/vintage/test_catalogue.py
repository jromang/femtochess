"""Regression checks for the public catalogue. No ROMs or network required."""
import unittest

from build import catalogue


class CatalogueTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.data = catalogue()
        cls.profiles = {p["id"]: p for p in cls.data["profiles"]}

    def test_histories_and_credits(self):
        for key, p in self.profiles.items():
            self.assertIn(p["family"], self.profiles)
            for lang in ("fr", "en"):
                self.assertTrue(p["about"][lang], key)
                self.assertTrue(self.data["history"][p["family"]][lang], key)
        for key, photo in self.data["photos"].items():
            self.assertIn(key, self.profiles)
            self.assertTrue(photo["url"].startswith("https://upload.wikimedia.org/"))
            self.assertTrue(photo["author"])
            self.assertRegex(photo["license"], r"^by(-sa)?/[234]\.0$")

    def test_archive_mapping(self):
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

    def test_measurements(self):
        self.assertEqual(self.profiles["turochamp"]["speed"], [])
        self.assertEqual(self.profiles["mm4"]["speed"], [4.1536, 4.1547])
        self.assertAlmostEqual(self.profiles["feagv11"]["speed"][0], 1.119, places=3)
        self.assertAlmostEqual(self.profiles["tascr40b"]["speed"][0], 1.661, places=3)


if __name__ == "__main__":
    unittest.main()
