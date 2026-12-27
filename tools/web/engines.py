"""One local analyst and three explicitly selected, authenticated loopback UCI bridges."""

import os
from pathlib import Path

from playwright.sync_api import Browser, expect, sync_playwright
from web_fixture import fixture


def engines(browser: Browser) -> None:
    with fixture("engines") as address:
        page = browser.new_page(
            locale="fr-FR", viewport={"width": 390, "height": 844}, is_mobile=True, has_touch=True
        )
        page.set_default_timeout(12000)
        page.on("dialog", lambda dialog: dialog.accept())
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        try:
            page.goto(address)
            page.get_by_role("button", name="Explorer les variantes").tap()
            radios = page.locator(".engine-line input")
            expect(radios).to_have_count(1)
            page.get_by_role("button", name="Comparer les moteurs").tap()
            computers = page.locator(".engine-choices input")
            expect(computers).to_have_count(3)
            for box in computers.all():
                assert not box.is_checked()
            page.evaluate("performance.clearResourceTimings()")
            started = page.evaluate("performance.now()")
            for box in computers.all():
                box.check()
            expect(radios).to_have_count(10)
            elapsed = page.evaluate("performance.now()") - started
            traffic = page.evaluate("""performance.getEntriesByType('resource')
              .filter(r => r.name.endsWith('/command')).map(r => r.transferSize)""")
            assert traffic
            print(
                f"Four sources in {elapsed:.0f} ms, {len(traffic)} HTTP replies, {sum(traffic)} bytes"
            )
            bar = page.locator(".engine-lines progress")
            radios.nth(1).check()
            first = bar.evaluate("el => el.value")
            radios.nth(4).check()
            assert first < 0.5 < bar.evaluate("el => el.value")
            expect(page.locator("#board canvas")).to_have_count(1)
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
            if folder := os.environ.get("WEB_SCREENSHOTS"):
                page.screenshot(path=Path(folder) / "engines.png", full_page=True)
            page.locator(".engine-line button").nth(4).tap()
            expect(radios).to_have_count(10)
            radios.nth(4).check()
            assert bar.evaluate("el => el.value") < 0.5
            page.get_by_role("button", name="Comparer les moteurs").tap()
            expect(radios).to_have_count(1)
            assert not errors, errors
        finally:
            page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            engines(browser)
        finally:
            browser.close()
