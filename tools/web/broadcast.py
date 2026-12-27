"""Paired mobile browser and explicit consent on a simulated device with fake Lichess."""

from playwright.sync_api import Browser, expect, sync_playwright
from web_fixture import fixture


def broadcast(browser: Browser) -> None:
    with fixture("broadcast") as (address, board):
        page = browser.new_page(
            locale="fr-FR", viewport={"width": 390, "height": 844}, is_mobile=True, has_touch=True
        )
        try:
            page.goto(address)
            page.get_by_role("button", name="Diffusion Lichess", exact=True).tap(timeout=10000)
            inputs = page.locator("#modal input")
            start = page.get_by_role("button", name="Demander la diffusion")
            expect(start).to_be_disabled()
            inputs.nth(0).fill("Open")
            inputs.nth(1).fill("First")
            inputs.nth(2).fill("3601")
            expect(start).to_be_disabled()
            inputs.nth(2).fill("60")
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
            page.evaluate("async () => { window.device = (await import('/store.js')).store; }")
            start.tap()
            page.wait_for_function("() => device.state.broadcast === 'confirm'")
            link = page.get_by_role("link", name="Diffusion Lichess")
            expect(link).to_have_count(0)
            board.write("confirm\n")
            board.flush()
            expect(link).to_have_attribute(
                "href", "https://lichess.org/broadcast/open/first/abcdefgh"
            )
            board.write("dismiss\ne2e4\n")
            board.flush()
            page.wait_for_function("() => device.state.ply > 0")
            page.get_by_role("button", name="Arrêter la diffusion").tap()
            expect(link).to_have_count(0)
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
        finally:
            page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            broadcast(browser)
        finally:
            browser.close()
