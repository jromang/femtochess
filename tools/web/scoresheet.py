"""Follow a game on a phone beside the simulator's e-board."""

import os
from pathlib import Path

from playwright.sync_api import Browser, Page, WebSocketRoute, expect, sync_playwright
from web_fixture import fixture


def long_game(page: Page) -> None:
    """Take over a game as in replay, so the history exceeds both viewport sizes."""
    page.evaluate("""async () => {
        const { Chess } = await import('/chess.js');
        const { sendPosition } = await import('/views/setup.js');
        const game = new Chess();
        const initial = game.fen();
        const moves = 'e4 e5 Nf3 Nc6 Bb5 a6 Ba4 Nf6 O-O Be7 Re1 b5 Bb3 d6 c3 O-O h3 Nb8 d4 Nbd7 '
            + 'Nbd2 Bb7 Bc2 Re8 Nf1 Bf8 Ng3 g6 a4 c5 d5 c4 Bg5 h6 Be3 Nc5 Qd2 h5 Bg5 Be7';
        await sendPosition(initial, 'play', moves.split(' ').map(m => game.move(m).lan));
    }""")
    expect(page.locator(".score-history .moves button")).to_have_count(40)
    expect(page.locator(".latest strong")).to_have_text("Be7")
    expect(page.locator(".latest small")).to_have_text("20…")


def scoresheet(browser: Browser) -> None:
    with fixture("practice") as (address, board):
        page = browser.new_page(locale="fr-FR", viewport={"width": 390, "height": 844})
        page.set_default_timeout(10000)
        page.on("dialog", lambda dialog: dialog.accept())
        streams = []

        def intercept(socket: WebSocketRoute) -> None:
            streams.append(socket)
            socket.connect_to_server()

        page.route_web_socket("**/api/v1/live", intercept)
        try:
            page.goto(address)
            diagram = page.locator("#board")
            last = page.locator(".score-history .moves .active")
            expect(diagram).to_be_visible()
            words = page.evaluate("""async () => {
                const {t} = await import('/locale.js');
                return Object.fromEntries(['scoresheet','chessboard','take-back','clock']
                    .map(key => [key, t(key)]));
            }""")

            def click(key: str) -> None:
                page.get_by_role("button", name=words[key], exact=True).click()

            def follow() -> None:
                placement = page.evaluate("async () => (await import('/store.js')).game().expected")
                board.write(f"fen {placement}\n")
                board.flush()

            board.write("e2e4\n")
            board.flush()
            expect(page.locator("#panel .moves .active")).to_have_text("e4")
            click("scoresheet")
            expect(diagram).to_be_hidden()
            expect(last).to_have_text("e4")
            expect(page.locator(".latest small")).to_have_text("1…")
            reply = page.locator(".latest strong").inner_text()
            page.reload()
            expect(page.locator(".latest strong")).to_have_text(reply)
            expect(diagram).to_be_hidden()
            streams[-1].close()
            expect(page.locator("#status.live")).to_have_count(0)
            follow()
            expect(page.locator("#status.live")).to_have_count(1)
            expect(last).to_have_text(reply)
            click("chessboard")
            expect(diagram).to_be_visible()
            expect(page.locator("#panel .moves .active")).to_have_text(reply)
            click("scoresheet")
            long_game(page)
            follow()
            expect(page.locator(".corrections")).to_have_count(0)
            page.mouse.move(0, 0)
            for width in [390, 1200]:
                page.set_viewport_size({"width": width, "height": 844})
                expect(last).to_be_in_viewport()
                expect(page.locator(".side b")).to_have_count(2)
                for clock in page.locator(".side b").all():
                    expect(clock).to_be_in_viewport()
                assert page.evaluate("document.body.scrollWidth <= innerWidth")
                assert page.locator(".score-history .moves").evaluate(
                    "el => el.scrollTop > 0 && el.scrollHeight > el.clientHeight"
                )
                if images := os.environ.get("WEB_SCREENSHOTS"):
                    page.screenshot(path=Path(images) / f"scoresheet-{width}.png")
            click("clock")
            expect(page.locator(".latest")).to_be_hidden()
            page.locator("#topSide").click()
            expect(last).to_be_in_viewport()
            click("take-back")
            expect(page.locator(".score-history .moves button")).to_have_count(38)
            expect(last).to_have_text("h5")
            expect(page.locator(".latest strong")).to_have_text("h5")
            expect(page.locator(".latest small")).to_have_text("19…")
        finally:
            page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            scoresheet(browser)
        finally:
            browser.close()
