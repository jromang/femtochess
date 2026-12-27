"""Two independent games, a QR link and a spectator-only projection in Chromium."""

import os
from pathlib import Path

from playwright.sync_api import Browser, Page, expect, sync_playwright
from web_fixture import fixture


def spectator(owner: Page, address: str) -> str:
    owner.goto(address)
    expect(owner.locator("#board .piece")).to_have_count(32)
    label = owner.evaluate("async () => (await import('/locale.js')).t('spectator-link')")
    owner.get_by_role("button", name=label, exact=True).click()
    canvas = owner.locator("dialog canvas")
    expect(canvas).to_be_visible()
    assert canvas.evaluate("""c => {
        const pixels = c.getContext("2d").getImageData(0,0,c.width,c.height).data;
        return c.width === c.height && pixels[0] === 255 &&
            pixels[(20*c.width + 20)*4] === 0;
    }""")
    return owner.locator("dialog input").input_value()


def club(browser: Browser) -> None:
    with fixture("practice") as (first, moves):
        owner = browser.new_page(locale="fr-FR")
        errors = []
        spectator(owner, first)
        with owner.expect_popup() as popup:
            owner.locator("dialog a[href^='/club.html']").click()
        screen = popup.value
        screen.on("pageerror", lambda error: errors.append(error))
        screen.set_default_timeout(12000)
        tables = screen.locator("#tables article")
        pieces = ".mini-board .piece"
        expect(tables.first.locator(pieces)).to_have_count(32)
        assert not screen.evaluate("location.hash || sessionStorage.getItem('access')")
        with fixture("practice") as (second, _):
            other = browser.new_page(locale="fr-FR")
            link = spectator(other, second)
            field = screen.locator("input")
            for bad in [second, "https://example.net/#watch=" + "a" * 32]:
                field.fill(bad)
                field.press("Enter")
                expect(tables).to_have_count(1)
            field.fill(link)
            field.press("Enter")
            expect(tables.last.locator(pieces)).to_have_count(32)
            expect(tables).to_have_count(2)
            field.fill(link)
            field.press("Enter")
            expect(tables).to_have_count(2)
            moves.write("e2e4\n")
            moves.flush()
            e4 = '[data-square="e4"]'
            expect(tables.first.locator(e4)).to_have_attribute("data-piece", "P")
            expect(tables.last.locator(e4)).to_have_attribute("data-piece", " ")
            screen.get_by_role("button", name="Projection / OBS").click()
            expect(screen.locator("button:visible")).to_have_count(0)
            expect(screen.locator(".square button")).to_have_count(0)
            if images := os.environ.get("WEB_SCREENSHOTS"):
                screen.screenshot(path=Path(images) / "club.png", full_page=True)
            screen.keyboard.press("Escape")
            expect(field).to_be_visible()
            other.close()
        expect(tables.last).to_have_class("disconnected", timeout=10000)
        expect(tables.last.locator(pieces)).to_have_count(32)
        expect(tables.first).not_to_have_class("disconnected")
        screen.set_viewport_size({"width": 390, "height": 844})
        assert screen.evaluate("document.body.scrollWidth <= innerWidth")
        tables.last.locator("button").click()
        expect(tables).to_have_count(1)
        assert not errors
        screen.close()
        owner.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            club(browser)
        finally:
            browser.close()
