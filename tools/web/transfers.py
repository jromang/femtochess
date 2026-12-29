"""Interrupted PGN writes through the paired device's HTTP service."""

import json
from http.client import HTTPConnection
from socket import SHUT_WR
from urllib.parse import urlsplit

from playwright.sync_api import Browser, expect
from web_fixture import device

GAMES = (
    b'[White "Alice"]\n[Result "1-0"]\n\n1. e4 {Tutor: e5} (1. d4 d5) 1-0\n\n'
    b'[White "Bob"]\n[Result "*"]\n\n1. d4 {' + b"x" * 9000 + b"} d5 *\n"
)


def interrupted_games(browser: Browser) -> None:
    """A complete first game in a short request must never appear in the library."""
    with device() as host:
        url = host.address
        page = browser.new_page()
        try:
            page.goto(url)
            expect(page.locator("#board .piece")).to_have_count(32)
            headers = {"Authorization": "Bearer " + page.evaluate("sessionStorage.access")}
            folder = host.card / "games"
            before = set(folder.glob("*"))
            target = "/api/v1/games?as=copy&name=pair.pgn"
            partial = HTTPConnection(urlsplit(url).netloc, timeout=8)
            try:
                partial.request(
                    "POST",
                    target,
                    GAMES[:-1],
                    headers={**headers, "Content-Length": str(len(GAMES))},
                )
                assert partial.sock is not None
                partial.sock.shutdown(SHUT_WR)
                with partial.getresponse() as reply:
                    assert reply.status == 408
                    assert json.loads(reply.read(4096))["code"] == "transferFailed"
            finally:
                partial.close()
            assert set(folder.glob("*")) == before

            root = url.split("#")[0].rstrip("/")
            result = page.request.post(root + target, headers=headers, data=GAMES)
            assert result.ok and result.json() == {"name": "pair.pgn", "games": 2}
            assert set(folder.glob("*")) == before | {folder / "pair.pgn"}
            file = root + "/api/v1/file?folder=games&name=pair.pgn"
            downloaded = page.request.get(file, headers=headers)
            assert downloaded.ok and downloaded.body() == GAMES
        finally:
            page.close()
