"""Exercise live palette updates, including the colours written into a PNG."""

import json

from playwright.sync_api import Browser, WebSocketRoute, expect, sync_playwright
from smoke import fixture


def themes(browser: Browser, width: int, scheme: str) -> None:
    with fixture() as address:
        page = browser.new_page(viewport={"width": width, "height": 850}, color_scheme=scheme)
        palette = "green"
        connections = []

        def intercept(socket: WebSocketRoute) -> None:
            connections.append(socket)
            server = socket.connect_to_server()

            def update(data: str | bytes) -> None:
                state = json.loads(data)
                state["theme"] = palette
                socket.send(json.dumps(state))

            server.on_message(update)

        page.route_web_socket("**/api/v1/live", intercept)
        page.goto(address)
        expect(page.locator("#board .piece")).to_have_count(32)
        seen = set()
        for palette in ["green", "slate", "walnut", "green"]:
            expect(page.locator("html")).to_have_attribute("data-theme", palette)
            colours = page.evaluate("""async () => {
                const {diagram, draw} = await import('/board.js');
                const {game} = await import('/store.js');
                const mini = document.createElement('div');
                mini.className = 'mini-board';
                document.body.append(mini);
                draw(game().fen, undefined, {target: mini});
                const ink = el => getComputedStyle(el).backgroundColor;
                const board = ink(document.querySelector('#board .dark'));
                const preview = ink(mini.querySelector('.dark'));
                mini.remove();
                const original = HTMLCanvasElement.prototype.toBlob;
                let exported;
                try {
                    HTMLCanvasElement.prototype.toBlob = function() {
                        const pixel = this.getContext('2d').getImageData(150, 210, 1, 1).data;
                        exported = 'rgb(' + Array.from(pixel).slice(0, 3).join(', ') + ')';
                    };
                    await diagram(game().fen);
                } finally {
                    HTMLCanvasElement.prototype.toBlob = original;
                }
                return {board, preview, exported, background: ink(document.body)};
            }""")
            assert colours["preview"] == colours["board"] == colours["exported"], colours
            seen.add((colours["board"], colours["background"]))
        assert len(seen) == 3
        assert len(connections) == 1
        page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            for width in [390, 1024]:
                for scheme in ["light", "dark"]:
                    themes(browser, width, scheme)
        finally:
            browser.close()
