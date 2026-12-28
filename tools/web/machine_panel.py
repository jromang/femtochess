"""Paired mobile controller against the two display types. Requires the owner's local ROMs."""

from playwright.sync_api import Browser, expect, sync_playwright
from web_fixture import fixture


def exercise(browser: Browser, machine: str, display: str, levels: int) -> None:
    with fixture(machine) as url:
        page = browser.new_page(
            locale="fr-FR", viewport={"width": 390, "height": 844}, is_mobile=True, has_touch=True
        )
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        try:
            page.goto(url)
            modal = page.locator("#modal")
            page.get_by_role("button", name="Panneau machine").tap(timeout=15000)
            expect(modal.locator(display)).to_be_visible(timeout=15000)
            assert modal.evaluate("(d) => d.scrollWidth <= d.clientWidth")
            keys = modal.locator(".machine-keys button")
            keys.nth(1).tap()
            expect(keys).to_have_count(levels)
            keys.nth(1).tap()
            expect(keys).to_have_count(15 if machine == "nprimo" else 23)
            keys.first.hover()
            page.mouse.down()
            expect(modal.locator(".held")).to_have_count(1)
            page.mouse.move(2, 2)
            page.mouse.up()
            expect(modal.locator(".held")).to_have_count(0)
            page.once("dialog", lambda dialog: dialog.dismiss())
            modal.get_by_role("button", name="Réinitialiser").tap()
            expect(modal.locator(display)).to_be_visible()
            page.once("dialog", lambda dialog: dialog.accept())
            modal.get_by_role("button", name="Réinitialiser").tap()
            modal.get_by_role("button", name="Jeu guidé").tap()
            expect(modal).not_to_be_visible()
            expect(page.locator("#notice")).not_to_be_visible()
            assert not errors, errors
        finally:
            page.close()


if __name__ == "__main__":
    with sync_playwright() as playwright:
        chromium = playwright.chromium.launch()
        try:
            exercise(chromium, "nprimo", ".machine-digits", 48)
            exercise(chromium, "diablo68", ".machine-lcd", 64)
        finally:
            chromium.close()
