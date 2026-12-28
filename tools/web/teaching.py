"""Replay a lesson with a hidden continuation and share only its marked diagram."""

from playwright.sync_api import Browser, expect, sync_playwright
from web_fixture import fixture


def teaching(browser: Browser) -> None:
    raw = '[White "Ada"]\n[Black "Cam"]\n[Result "0-1"]\n\n1. f3 {Hidden note} e5 2. g4 Qh4# 0-1'
    with fixture() as address:
        page = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
        guest = browser.new_page(locale="en-US", viewport={"width": 360, "height": 800})
        panel = page.locator("#panel")
        page.set_default_timeout(10000)

        def click(label: str) -> None:
            page.get_by_role("button", name=label, exact=True).first.click()

        try:
            page.goto(address)
            click("Games")
            click("Import")
            page.locator("textarea").fill(raw)
            page.locator("dialog button").first.click()
            click("Replay")
            with page.expect_download() as before:
                click("PGN")
            click("Guess the next move")
            expect(panel).not_to_contain_text("Qh4")
            expect(panel).not_to_contain_text("Hidden note")
            expect(panel.get_by_role("button", name="PGN")).to_have_count(0)
            click("Hand and Brain · Name the piece")
            expect(panel.get_by_role("status")).to_contain_text("White, Pawn")
            field = page.get_by_placeholder("Move · Nf3 or g1f3")
            field.fill("e5")
            field.press("Enter")
            expect(panel.get_by_role("status")).to_contain_text("Illegal move")
            field.fill("d4")
            field.press("Enter")
            expect(panel.get_by_role("status")).to_contain_text("A legal move")
            panel.locator("summary").click()
            mark = page.get_by_placeholder("Square or arrow · e4 or e2e4")
            for key in ["f3", "f2f3"]:
                mark.fill(key)
                mark.press("Enter")
            expect(page.locator("#board canvas")).to_have_count(1)
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
            link = page.evaluate("""async () =>
                location.origin + "/#watch=" + await (await import("/api.js")).spectatorToken()""")
            guest.goto(link)
            click("Share diagram")
            guest.get_by_role("button", name="Shared diagram", exact=True).click()
            expect(guest.locator("#board canvas")).to_have_count(1)
            expect(guest.locator("#topSide")).to_be_hidden()
            assert guest.evaluate("""async () => {
                const {lesson} = (await import('/store.js')).game();
                return Object.keys(lesson).sort().join() === 'fen,marks' &&
                  lesson.marks.join() === 'f3,f2f3';
            }""")
            assert guest.evaluate("document.body.scrollWidth <= innerWidth")
            click("Stop sharing")
            expect(guest.locator("#board canvas")).to_have_count(0)
            expect(guest.locator("#topSide")).to_be_visible()
            with page.expect_download() as diagram:
                click("PNG")
            assert diagram.value.path().read_bytes().startswith(b"\x89PNG")
            for answer in ["f3", "e7e5"]:
                field.fill(answer)
                field.press("Enter")
                expect(field).to_have_value("")
                expect(panel).not_to_contain_text("Qh4")
                expect(page.locator("#board canvas")).to_have_count(0)
            click("Show solution")
            expect(page.locator('[data-square="g4"][data-piece="P"]')).to_be_visible()
            field.fill("Qh4")
            field.press("Enter")
            with page.expect_download() as after:
                click("PGN")
            assert before.value.path().read_bytes() == after.value.path().read_bytes()
        finally:
            guest.close()
            page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            teaching(browser)
        finally:
            browser.close()
