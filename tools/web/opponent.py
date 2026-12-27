"""A separate browser plays only its invited colour on the simulator's temporary board."""

from playwright.sync_api import Browser, expect, sync_playwright
from web_fixture import fixture


def opponent(browser: Browser) -> None:
    with fixture("practice") as (address, board):
        owner = browser.new_page(locale="en-US")
        visitor = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
        try:
            owner.on("dialog", lambda dialog: dialog.accept())
            owner.goto(address)
            owner.get_by_role("button", name="Invite a player").click()
            owner.get_by_role("dialog").get_by_role("button", name="White", exact=True).click()
            url = owner.locator("dialog input").input_value()
            owner.keyboard.press("Escape")
            owner.evaluate("async () => { window.device = (await import('/store.js')).store; }")
            visitor.goto(url)
            field = visitor.get_by_placeholder("Your move · Nf3 or g1f3")
            expect(field).to_be_visible()
            denied = visitor.evaluate("""async () => {
                const headers = {Authorization: 'Bearer ' + sessionStorage.getItem('opponent')};
                const checks = [['settings','GET'], ['guest','GET'], ['command','POST']];
                return Promise.all(checks.map(async ([name, method]) =>
                    (await fetch('/api/v1/' + name,{headers,method})).status));
            }""")
            assert denied == [403, 403, 403]
            spectator = owner.evaluate("""async () => {
                const {spectatorToken} = await import('/api.js');
                const headers = {Authorization: 'Bearer ' + await spectatorToken()};
                return (await fetch('/api/v1/opponent',{headers})).status;
            }""")
            assert spectator == 403
            assert visitor.evaluate("location.hash === '' && !sessionStorage.getItem('access')")
            assert visitor.evaluate("document.body.scrollWidth <= innerWidth")
            expect(visitor.get_by_role("button", name="Settings")).to_have_count(0)
            visitor.reload()
            field.fill("e5")
            field.press("Enter")
            expect(visitor.get_by_text("Illegal move. Use SAN or coordinates.")).to_be_visible()
            field.fill("e4")
            field.press("Enter")
            owner.wait_for_function("() => device.state.phase === 'move'")
            expect(field).to_have_count(0)
            board.write("fen " + owner.evaluate("device.state.expected") + "\n")
            board.flush()
            owner.wait_for_function("() => device.state.ply === 1 && device.state.phase === 'turn'")
            expect(field).to_have_count(0)
            board.write("e7e5\n")
            board.flush()
            expect(field).to_be_visible()
            owner.wait_for_function("() => device.state.ply === 2 && device.state.invited")
            owner.get_by_role("button", name="End invitation").click()
            owner.wait_for_function("() => device.state.invited === undefined")
            expect(visitor.get_by_text("This invitation has ended.")).to_be_visible()
            expect(field).not_to_be_visible()
        finally:
            visitor.close()
            owner.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            opponent(browser)
        finally:
            browser.close()
