"""Exercise local keyboard play, refresh and a deliberate return to the e-board."""

from playwright.sync_api import Browser, expect, sync_playwright
from web_fixture import fixture


def keyboard_game(browser: Browser) -> None:
    with fixture("practice") as (address, board):
        page = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
        try:
            page.on("dialog", lambda dialog: dialog.accept())
            page.goto(address)
            start = page.get_by_role("button", name="Play by keyboard")
            handover = page.get_by_role("button", name="Return to board")
            field = page.get_by_placeholder("Your move · Nf3 or g1f3")
            start.click()
            field.fill("e5")
            field.press("Enter")
            expect(page.get_by_text("Illegal move. Use SAN or coordinates.")).to_be_visible()
            field.fill("e4")
            field.press("Enter")
            page.evaluate("async () => { window.device = (await import('/store.js')).store; }")
            page.wait_for_function("() => device.state.ply === 2 && device.state.phase === 'turn'")
            expected = page.evaluate("device.state.expected")
            page.reload()
            expect(field).to_be_visible()
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
            handover.click()
            expect(
                page.get_by_text("Match the pieces to the screen and try again.")
            ).to_be_visible()
            expect(field).to_be_visible()
            board.write("fen " + expected + "\n")
            board.flush()
            expect(handover).to_be_enabled()
            handover.click()
            expect(start).to_be_visible()
            expect(field).to_have_count(0)
        finally:
            page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            keyboard_game(browser)
        finally:
            browser.close()
