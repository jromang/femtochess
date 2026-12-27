"""Check the settings fields and the catalogue while the device is still answering."""

from playwright.sync_api import Browser, Page, expect, sync_playwright
from smoke import fixture


def settings(page: Page) -> None:
    page.locator("#nav button").last.click()
    expect(page.locator("article select").first).to_be_visible()
    for width in [1200, 820, 390]:
        page.set_viewport_size({"width": width, "height": 840})
        overflow = page.locator("article :is(button,input,select)").evaluate_all(
            """fields => fields.filter(field => {
                const parent = field.closest('article').getBoundingClientRect();
                const box = field.getBoundingClientRect();
                return box.width && (box.right > parent.right + 1 || box.left < parent.left - 1);
            }).map(el => el.tagName)"""
        )
        assert not overflow, (width, overflow)


def layout(browser: Browser) -> None:
    with fixture() as address:
        page = browser.new_page(locale="fr-FR")
        try:
            page.goto(address)
            expect(page.locator("#nav button")).to_have_count(6)
            settings(page)
            # Hold the first batch until the status is visible, independent of host speed.
            waiting = []
            page.route("**/api/v1/ask", lambda route: waiting.append(route), times=1)
            page.locator("#nav button").nth(4).click()
            status = page.locator('#page [role="status"]')
            expect(status).to_be_visible(timeout=1000)
            expect(page.locator("#page input")).to_be_visible()
            with page.expect_response("**/api/v1/ask"):
                if not waiting:
                    page.wait_for_event("request", predicate=lambda r: r.url.endswith("/ask"))
                waiting[0].continue_()
            expect(status).to_have_count(0, timeout=15000)
        finally:
            page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            layout(browser)
        finally:
            browser.close()
