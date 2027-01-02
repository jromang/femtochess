"""Console records from the two firmware confirmation paths."""

import unittest

from check_boot import READY, ready


class Boot(unittest.TestCase):
    def test_only_the_last_reset_needs_confirmation(self) -> None:
        self.assertTrue(ready(READY, False))
        self.assertFalse(ready(READY, True))

    def test_fresh_install_and_repeat_boot(self) -> None:
        prefix = READY + b"\r\nI (38157) femtochess_app::updates: updates: firmware 0.3.6 "
        for line in (b"confirmed\r\n", b"ran a while: this start confirmed\n"):
            self.assertTrue(ready(prefix + line, True))
        for line in (b"not confirmed: I/O error\n", b"confirmed", b"confirmed later\n"):
            self.assertFalse(ready(prefix + line, True))
        self.assertFalse(ready(b"updates: firmware 0.3.6 confirmed\n", True))
