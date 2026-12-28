"""Use the documented client beside an owner in Chromium."""

import json
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib.parse import urlsplit

from playwright.sync_api import Browser, Page, expect, sync_playwright
from web_fixture import fixture

GAME = '[Event "API"]\n[Result "0-1"]\n\n1. f3 e5 2. g4 Qh4# 0-1\n'


def example(page: Page, key: str, *args: str) -> str:
    address = urlsplit(page.url)
    run = subprocess.run(
        ["node", "tools/web/reader.mjs", f"http://{address.netloc}/", *args],
        input=key,
        capture_output=True,
        text=True,
        check=True,
        timeout=40,
    )
    return run.stdout


def connecting(page: Page, key: str) -> None:
    snapshot = page.evaluate(
        """token => new Promise((resolve,reject) => {
        const ws = new WebSocket("ws://" + location.host + "/api/v1/live",token);
        window.closedReader = new Promise(done => ws.onclose = () => done(true));
        ws.onmessage = event => resolve(JSON.parse(event.data));
        ws.onerror = () => reject(new Error("reader handshake"));
    })""",
        key,
    )
    assert snapshot["guest"] and not snapshot["online"]
    assert {"player", "playerName", "lines", "actual", "keyboard"}.isdisjoint(snapshot)


def exercise(page: Page) -> None:
    expect(page.locator("#board .piece").first).to_be_visible(timeout=60000)
    uploaded = page.evaluate(
        """async game => (await import("/api.js")).sendFile(
        "games", { as:"import", name:"reader" }, game)""",
        GAME,
    )
    page.get_by_role("button", name="Settings", exact=True).click()
    panel = page.locator("details").filter(has=page.locator("summary", has_text="Read-only API"))
    panel.locator("summary").click()

    def change(label: str, action: str) -> None:
        panel.get_by_role("button", name=f"{label} · {action} key", exact=True).click()

    change("Live game", "Create")
    live = panel.locator("input").input_value()
    connecting(page, live)
    assert "fen" in json.loads(example(page, live, "state"))
    assert (
        page.request.get(
            f"http://{urlsplit(page.url).netloc}/api/v1/games?offset=0",
            headers={"Authorization": f"Bearer {live}"},
        ).status
        == 403
    )
    panel.locator("summary").click()
    expect(panel.locator("input")).to_have_count(0)
    panel.locator("summary").click()
    change("Saved games (PGN)", "Create")
    library = panel.locator("input").input_value()
    name = uploaded["name"]
    assert name in [json.loads(line) for line in example(page, library, "games").splitlines()]
    with TemporaryDirectory() as folder:
        destination = Path(folder) / "game.pgn"
        example(page, library, "export", name, str(destination))
        assert destination.read_bytes() == GAME.encode()
    change("Live game", "Revoke")
    page.wait_for_function("() => window.closedReader", timeout=10000)
    change("Saved games (PGN)", "Revoke")
    expect(panel.locator("input")).to_have_count(0)
    assert page.evaluate("async () => (await import('/api.js')).readers()") == []


def readers(browser: Browser) -> None:
    with fixture() as address:
        page = browser.new_page(locale="en-US", viewport={"width": 360, "height": 800})
        try:
            page.goto(address)
            exercise(page)
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
        finally:
            page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            readers(browser)
        finally:
            browser.close()
