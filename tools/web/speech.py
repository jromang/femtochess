"""Mobile speaker controls with an instrumented local voice and the real move stream."""

from playwright.sync_api import Browser, Response, expect, sync_playwright
from web_fixture import fixture


def announcements(browser: Browser) -> None:
    with fixture("practice") as (address, board):
        page = browser.new_page(
            locale="fr-FR", viewport={"width": 390, "height": 844}, is_mobile=True, has_touch=True
        )
        try:
            page.add_init_script("""
              window.messages = [];
              const voice = {lang: 'fr-FR', localService: true};
              Object.defineProperty(window, 'speechSynthesis', {value: {
                getVoices: () => [voice],
                cancel: () => {},
                speak: m => {
                  messages.push({text: m.text, local: m.voice === voice});
                  queueMicrotask(() => m.onend?.());
                },
              }});
              window.SpeechSynthesisUtterance = class {
                constructor(text) { this.text = text; }
              };
            """)
            page.goto(address)
            expect(page.locator("#board .piece")).to_have_count(32)
            page.evaluate("async () => { window.device = (await import('/store.js')).store; }")
            page.get_by_role("button", name="Réglages", exact=True).first.tap()
            page.get_by_role("checkbox", name="Annoncer les coups", exact=True).tap()
            page.wait_for_function("() => messages.length === 1")

            def handover(response: Response) -> bool:
                return "takeSpeech" in (response.request.post_data or "")

            with page.expect_response(handover) as claimed:
                page.get_by_role(
                    "checkbox", name="Annoncer les coups sur ce téléphone uniquement"
                ).tap()
            assert claimed.value.ok
            board.write("e2e4\n")
            board.flush()
            page.wait_for_function("() => device.state.phase === 'move'")
            spoken = page.evaluate("messages")
            assert all(m["local"] for m in spoken)
            assert "e 4" in " ".join(m["text"] for m in spoken[2:])
            board.write("fen " + page.evaluate("device.state.expected") + "\n")
            board.flush()
            page.wait_for_function("() => device.state.ply === 2")
            assert page.evaluate("messages") == spoken
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
        finally:
            page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            announcements(browser)
        finally:
            browser.close()
