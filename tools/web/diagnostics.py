"""Download a paired, paginated diagnostic after loading warnings from an emulated card."""

import json

from playwright.sync_api import expect, sync_playwright
from web_fixture import fixture


def main() -> None:
    with sync_playwright() as driver, fixture("diagnostics") as address:
        browser = driver.chromium.launch()
        page = browser.new_page(locale="fr-FR")
        page.goto(address)
        expect(page.locator("#nav button")).to_have_count(6)
        page.locator("#nav button").last.click()
        label = page.evaluate("async () => (await import('/locale.js')).t('download')")
        with page.expect_download() as downloaded:
            page.locator("#page").get_by_role("button", name=label, exact=True).click()
        text = downloaded.value.path().read_text()
        assert downloaded.value.suggested_filename == "diagnostics.json"
        assert "private-net" not in text
        report = json.loads(text)
        assert sorted(report) == ["audio", "card", "connected", "engines", "free", "log", "version"]
        log = report["log"]
        assert [row["event"]["memory"]["dma"] for row in log["entries"]] == list(range(1, 141))
        assert log["warnings"][0]["event"]["site"]["line"] == 145
        browser.close()


if __name__ == "__main__":
    main()
