"""Paired mobile controller against the two display types. Requires the owner's local ROMs."""

from playwright.sync_api import Browser, Page, expect, sync_playwright
from web_fixture import fixture


def lost_release(page: Page) -> None:
    """Losing a key-up must not lock guided play or release the next key press."""
    modal = page.locator("#modal")
    keys = modal.locator(".machine-keys button")
    held = modal.locator(".held")
    keys.first.hover()
    page.mouse.down()
    expect(held).to_have_count(1)
    page.route("**/api/v1/command", lambda route: route.abort("connectionreset"), times=1)
    with page.expect_request("**/api/v1/command") as lost:
        page.mouse.up()
    request = lost.value
    data = request.post_data_json
    assert data["command"]["panel"]["input"] == "up"
    expect(modal).not_to_be_visible()
    headers = {"Authorization": request.headers["authorization"]}

    def rejected(input_value: str | dict[str, int]) -> str:
        original = data["command"]["panel"]
        response = page.request.post(
            request.url,
            headers=headers,
            data={"game": data["game"], "command": {"panel": {**original, "input": input_value}}},
        )
        assert not response.ok
        return response.json()["code"]

    assert rejected({"down": 1}) == "boardBusy"
    # Observe the first frame after reopening, before the next panel refresh.
    page.evaluate("""() => {
        const dialog = document.querySelector("#modal");
        const observer = new MutationObserver(() => {
            if (!dialog.open) return;
            window.heldOnOpen = !!dialog.querySelector(".machine-keys button:first-child.held");
            observer.disconnect();
        });
        observer.observe(dialog, { attributes: true, attributeFilter: ["open"] });
    }""")
    page.get_by_role("button", name="Panneau machine").tap()
    expect(modal).to_be_visible()
    assert page.evaluate("window.heldOnOpen")
    expect(held).to_have_count(0, timeout=8000)
    keys.first.hover()
    page.mouse.down()
    expect(held).to_have_count(1)
    assert rejected("up") == "staleGame"
    assert page.evaluate("async () => (await (await import('/api.js')).ask('panel')).held") == 0
    page.mouse.up()
    expect(held).to_have_count(0)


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
            lost_release(page)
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
