"""Check Chromium's accessibility tree, keyboard controls and tablet landscape."""

from playwright.sync_api import Browser, Locator, Page, expect, sync_playwright
from web_fixture import fixture


def tab_to(page: Page, target: Locator) -> None:
    expect(target).to_be_visible()
    for _ in range(24):
        if target.evaluate("el => el === document.activeElement"):
            return
        page.keyboard.press("Tab")
    expect(target).to_be_focused()


def keyboard(page: Page) -> None:
    nav = page.locator("#nav button")
    board = page.locator("#board")
    expect(nav.first).to_have_attribute("aria-current", "page")
    expect(board.get_by_role("button")).to_have_count(0)
    expect(board.get_by_role("img")).to_have_count(64)
    labels = page.evaluate("""async () => {
        const {t} = await import('/locale.js');
        return ['new-game', 'white', 'black', 'piece-pawn', 'empty-square'].map(t);
    }""")
    new_game, white, black, pawn, empty = labels
    start = page.get_by_role("button", name=new_game, exact=True)
    tab_to(page, start)
    page.keyboard.press("Enter")
    dialog = page.get_by_role("dialog", name=new_game, exact=True)
    expect(dialog).to_be_visible()
    assert dialog.evaluate("el => el.contains(document.activeElement)")
    page.keyboard.press("Tab")
    page.keyboard.press("Shift+Tab")
    assert dialog.evaluate("el => el.contains(document.activeElement)")
    page.keyboard.press("Escape")
    expect(start).to_be_focused()
    tab_to(page, nav.nth(2))
    page.keyboard.press("Enter")
    expect(nav.nth(2)).to_have_attribute("aria-current", "page")
    expect(board.get_by_role("button")).to_have_count(64)
    expect(board.locator('[tabindex="0"]')).to_have_count(1)
    tab_to(page, board.locator('[tabindex="0"]'))
    for key in ["Home", "ArrowUp", "ArrowLeft", "ArrowRight", "ArrowDown"]:
        page.keyboard.press(key)
    expect(board.get_by_role("button", name=f"b7 {black}, {pawn}", exact=True)).to_be_focused()
    for key in ["End", "ArrowRight", "ArrowDown", "ArrowLeft", "ArrowLeft", "ArrowLeft", "ArrowUp"]:
        page.keyboard.press(key)
    origin = board.get_by_role("button", name=f"e2 {white}, {pawn}", exact=True)
    expect(origin).to_be_focused()
    page.keyboard.press("Space")
    expect(origin).to_be_focused()
    expect(origin).to_have_attribute("aria-pressed", "true")
    page.keyboard.press("ArrowUp")
    page.keyboard.press("ArrowUp")
    expect(board.get_by_role("button", name=f"e4 {empty}", exact=True)).to_be_focused()
    page.keyboard.press("Enter")
    expect(board.get_by_role("button", name=f"e4 {white}, {pawn}", exact=True)).to_be_focused()
    page.keyboard.press("Tab")
    assert not board.evaluate("el => el.contains(document.activeElement)")


def landscape(browser: Browser, language: str) -> None:
    with fixture() as address:
        page = browser.new_page(locale=language, viewport={"width": 1024, "height": 768})
        try:
            page.goto(address)
            expect(page.locator("#board .piece")).to_have_count(32)
            keyboard(page)
            for width, height in [(1024, 768), (900, 600), (844, 390)]:
                page.set_viewport_size({"width": width, "height": height})
                assert page.evaluate("document.body.scrollWidth <= innerWidth"), (language, width)
                assert page.locator("#board").evaluate("""el => {
                    const box = el.getBoundingClientRect();
                    return box.left >= 0 && box.right <= innerWidth &&
                        Math.abs(box.height - box.width) < 1;
                }"""), (language, width)
        finally:
            page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            for language in ["fr", "en", "de", "nl", "es", "it"]:
                landscape(browser, language)
        finally:
            browser.close()
