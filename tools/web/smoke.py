"""Run a real App and its HTTP server with a fake board in headless Chromium.

From the workspace root, after installing Playwright and its Chromium shell:
    uv run --with playwright python tools/web/smoke.py
"""
from contextlib import contextmanager
from functools import cache
import json
import os
import re
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from playwright.sync_api import sync_playwright, expect


@cache
def binary():
    if path := os.environ.get("WEB_FIXTURE_BINARY"):
        return path
    built = subprocess.check_output(
        ["cargo", "test", "-p", "femtochess-app", "--lib", "--no-run", "--message-format=json-render-diagnostics"],
        text=True,
    )
    for line in built.splitlines():
        obj = json.loads(line)
        if obj.get("executable") and obj["target"]["name"] == "femtochess_app":
            return obj["executable"]
    raise RuntimeError("Missing femtochess-app test binary")


@contextmanager
def fixture():
    with TemporaryDirectory() as temp:
        proc = subprocess.Popen(
            [binary(), "web_browser_fixture", "--ignored", "--nocapture"],
            stdout=subprocess.PIPE,
            text=True,
            env={**os.environ, "TMPDIR": temp},
        )
        try:
            for line in proc.stdout:
                if "WEB_FIXTURE " in line:
                    yield line.split("WEB_FIXTURE ")[1].strip()
                    return
            raise RuntimeError("The test server did not start")
        finally:
            if proc.poll() is None:
                proc.terminate()
            proc.wait()


def smoke(page, url):
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.on("console", lambda m: print(m.type, m.text) if m.type in ["warning", "error"] else None)
    page.set_default_timeout(12000)
    page.goto(url)
    expect(page.locator("#board .square")).to_have_count(64)
    expect(page.locator("#status")).to_have_text("Connected")
    page.wait_for_function('document.fonts.check("16px Pieces")')
    expect(page.locator("#panel")).to_contain_text("New game")
    for w, h in [(1250, 850), (820, 1024), (390, 844)]:
        page.set_viewport_size({"width": w, "height": h})
        assert page.evaluate("document.body.scrollWidth <= innerWidth")
        if folder := os.environ.get("WEB_SCREENSHOTS"):
            page.screenshot(path=Path(folder) / f"web-{w}.png", full_page=True)
    def click(text):
        page.get_by_role("button", name=text, exact=True).first.click()

    click("Pause")
    click("Resume")
    click("Clock")
    page.locator("#topSide").click()
    click("New game")
    expect(page.locator("dialog")).to_be_visible()
    click("Close")
    click("Spectator link")
    spectator = page.context.new_page()
    watch = page.locator("dialog input").input_value()
    spectator.goto(watch)
    expect(spectator.locator("#board .square")).to_have_count(64)
    expect(spectator.get_by_role("button", name="New game")).to_have_count(0)
    assert spectator.evaluate("""async () => (await fetch('/api/v1/settings', {
        headers:{Authorization: 'Bearer ' + sessionStorage.getItem('access')}
    })).status""") == 403
    click("Close")
    click("Games")
    click("Import")
    page.locator("textarea").fill('[White "Alice"]\n[Black "Bob"]\n\n1. e4 {Better: d4} (1. d4) e5 2. Nf3 *')
    page.locator("dialog button").first.click()
    expect(page.locator("article")).to_contain_text("Alice")
    click("★")
    page.get_by_placeholder("Search").fill("★")
    expect(page.locator("article")).to_have_count(1)
    page.get_by_label("Select", exact=True).check()
    for plain in [False, True]:
        page.get_by_label("Main line", exact=True).set_checked(plain)
        with page.expect_download() as downloaded:
            click("Download")
        text = downloaded.value.path().read_text()
        assert "Alice" in text and ("Better" in text) != plain and ("d4" in text) != plain
    click("Results")
    expect(page.locator("dialog")).to_contain_text("Alice")
    click("Close")
    click("Replay")
    click("▶")
    page.locator("#panel").get_by_role("button", name="Analyse", exact=True).click()
    expect(page.locator('[placeholder="FEN"]')).to_have_value(re.compile('.*4P3.* b .*'))
    with page.expect_download() as image:
        click("PNG")
    assert image.value.path().read_bytes().startswith(b"\x89PNG")
    click("Train")
    page.locator("article button").first.click()
    page.locator('[aria-label="d2 P"]').click()
    page.locator('[aria-label="d4  "]').click()
    expect(page.locator("#panel")).to_contain_text("Correct")
    click("Settings")
    expect(page.locator("main")).to_contain_text("Diagnostics")
    click("Vintage")
    expect(page.locator("article").first).to_be_visible()
    click("Import")
    expect(page.locator("dialog")).to_contain_text("IPFS")
    click("Close")
    spectator.close()
    # Wait for the new game's first live snapshot before issuing another
    # position-sensitive command. Old game IDs are deliberately rejected.
    frames = []
    page.on("websocket", lambda stream: stream.on(
        "framereceived", lambda payload: frames.append(json.loads(payload))
    ))
    page.reload()
    expect(page.locator("#status")).to_have_text("Connected")
    click("New game")
    previous = frames[-1]["id"]
    click("Start")
    expect(page.locator("dialog")).to_be_hidden()
    for _ in range(50):
        if frames[-1]["id"] != previous:
            break
        page.wait_for_timeout(100)
    assert frames[-1]["id"] != previous
    expect(page.locator("#notice")).not_to_have_text("Invalid file or request")
    click("Games")
    click("Replay")
    click("▶")
    page.once("dialog", lambda dialog: dialog.accept())
    click("Play from here")
    expect(page.locator("#panel .moves")).to_contain_text("e4")
    expect(page.locator("#panel .corrections")).to_contain_text("e4")
    assert not errors, errors


def manual_pin_vintage(page, address):
    url, pin = address.split("#pair=")
    page.goto(url)
    page.locator("#code").fill(pin)
    page.locator("#connect").click()
    page.get_by_role("button", name="Nouvelle partie").click()
    page.get_by_label("Adversaire").select_option("Vintage")
    page.locator("select:has(option[value=microchess])").select_option("microchess")
    page.get_by_label("Couleur").select_option("Black")
    expect(page.get_by_label("Cadence", exact=True)).to_be_hidden()
    page.get_by_role("button", name="Commencer").click()
    expect(page.locator("#bottomSide")).to_contain_text("MicroChess", timeout=12000)
    expect(page.locator("#panel .corrections")).to_be_visible(timeout=12000)
    for width, height in [(390, 844), (1250, 850)]:
        page.set_viewport_size({"width":width, "height":height})
        assert page.evaluate("document.body.scrollWidth <= innerWidth")
        if folder := os.environ.get("WEB_SCREENSHOTS"):
            page.screenshot(path=Path(folder) / f"fr-{width}.png", full_page=True)


if __name__ == "__main__":
    binary()
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            for locale, check in [("en-US", smoke), ("fr-FR", manual_pin_vintage)]:
                with fixture() as address:
                    context = browser.new_context(locale=locale)
                    try:
                        check(context.new_page(), address)
                    finally:
                        context.close()
        finally:
            browser.close()
    print("Web smoke test passed")
