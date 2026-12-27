"""Two built-in vintage programs on the real HTTP service and a simulated board."""

import os
from pathlib import Path

from playwright.sync_api import Browser, Page, expect, sync_playwright
from web_fixture import fixture


def open_match(page: Page) -> None:
    page.get_by_role("button", name="Vintage", exact=True).tap()
    page.get_by_role("button", name="Tournoi Vintage").tap()
    expect(page.locator(".duel .mini-board .square")).to_have_count(64)


def duel(browser: Browser) -> None:
    with fixture() as address:
        page = browser.new_page(
            locale="fr-FR", viewport={"width": 390, "height": 844}, is_mobile=True, has_touch=True
        )
        page.set_default_timeout(12000)
        page.on("dialog", lambda dialog: dialog.accept())
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        try:
            page.goto(address)
            open_match(page)
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
            page.get_by_role("button", name="Comparer les coups").tap()
            expect(page.locator(".duel tbody tr")).to_have_count(2, timeout=20000)
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
            if folder := os.environ.get("WEB_SCREENSHOTS"):
                page.screenshot(path=Path(folder) / "comparison.png", full_page=True)

            page.locator(".duel textarea").fill("")
            page.get_by_role("button", name="Commencer").tap()
            # The increment is visible only once that side's reply has been saved.
            labels = page.locator(".duel-state > div")
            expect(labels).to_have_count(3)
            expect(labels.nth(1)).not_to_contain_text("3:00", timeout=12000)
            page.get_by_role("button", name="Pause", exact=True).tap()
            resume = page.get_by_role("button", name="Reprendre", exact=True)
            expect(resume).to_be_enabled()
            saved = page.evaluate("localStorage.getItem('femto.vintageMatch')")
            page.reload()
            open_match(page)
            expect(resume).to_be_enabled()
            assert page.evaluate("localStorage.getItem('femto.vintageMatch')") == saved
            clocks = labels.first
            previous = clocks.inner_text()
            resume.tap()
            expect(clocks).not_to_have_text(previous)
            assert page.evaluate("localStorage.getItem('femto.vintageMatch')") != saved
            page.get_by_role("button", name="Pause", exact=True).tap()
            expect(resume).to_be_enabled()
            page.locator(".duel").get_by_role("button", name="Abandonner").tap()

            # White has just one escape, Kxa2. Both colours must get their turn.
            page.locator(".duel textarea").fill("")
            page.get_by_label("FEN", exact=True).fill("8/8/8/8/8/8/r1k5/K7 w - - 0 1")
            page.get_by_role("button", name="Commencer").tap()
            expect(page.locator(".duel table").last.locator("tbody tr")).to_have_count(2)
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
            if folder := os.environ.get("WEB_SCREENSHOTS"):
                page.screenshot(path=Path(folder) / "tournament.png", full_page=True)
            with page.expect_download() as downloading:
                page.locator(".duel").get_by_role("button", name="PGN").tap()
            pgn = downloading.value.path().read_text()
            assert pgn.count('[Round "') == 2 and pgn.count('[TimeControl "180+2"]') == 2
            assert pgn.count('[Result "1/2-1/2"]') == 2, pgn
            assert pgn.count("Kxa2") == 2
            assert page.evaluate("async () => (await import('/api.js')).seen().ply") == 0
            assert not errors, errors
        finally:
            page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            duel(browser)
        finally:
            browser.close()
