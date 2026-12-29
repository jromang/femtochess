"""Mobile speaker controls with an instrumented local voice and the real move stream."""

from pathlib import Path
from typing import IO

from playwright.sync_api import APIResponse, Browser, Page, Response, expect, sync_playwright
from web_fixture import fixture


def announcements(browser: Browser) -> None:
    card_voice(browser)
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


def voice_access(page: Page, voices: Path) -> None:
    url = page.url.split("#")[0].rstrip("/") + "/api/v1/voice"
    owner = page.evaluate("sessionStorage.access")
    guest = page.evaluate("async () => (await import('/api.js')).spectatorToken()")

    def get(part: str, token: str = owner, pack: str = "en-test") -> APIResponse:
        return page.request.get(
            url,
            params={"part": part, "pack": pack},
            headers={"Authorization": f"Bearer {token}"} if token else {},
        )

    for part, extension, mime in (
        ("index", "json", "application/json"),
        ("sound", "opus", "audio/ogg"),
    ):
        assert get(part, "").status == get(part, guest).status == 403
        assert get(part, pack="../other").status == 409
        file = voices / f"en-test.{extension}"
        good = get(part)
        assert good.ok and good.headers["cache-control"] == "no-store"
        assert good.headers["content-type"].startswith(mime)
        assert good.body() == file.read_bytes()
        with file.open("wb") as stream:
            stream.truncate(2 * 1024 * 1024 + 1)
        assert get(part).status == 413
        file.write_bytes(good.body())
    assert get("../").status == 400


def reconnect(page: Page, board: IO[str]) -> None:
    """Keep the SD voice, skip the moves made offline and speak the next move once."""
    starts = page.evaluate("starts")

    def follow(ply: int) -> None:
        board.write("fen " + page.evaluate("device.state.expected") + "\n")
        board.flush()
        page.wait_for_function("ply => device.state.ply === ply", arg=ply)

    def renewed(response: Response) -> bool:
        if not response.ok or "takeSpeech" not in (response.request.post_data or ""):
            return False
        return response.request.post_data_json["game"]["ply"] >= 3

    with page.expect_response(renewed):
        page.evaluate("stream.close()")
        page.wait_for_function(
            "() => !document.querySelector('#status').classList.contains('live')"
        )
        board.write("g1f3\n")
        board.flush()
        page.wait_for_function("""() => document.querySelector('#status').classList.contains('live')
            && device.state.ply === 3 && device.state.phase === 'move'""")
        assert page.evaluate("starts") == starts
        follow(4)
    assert page.evaluate("starts") == starts
    board.write("b1c3\n")
    board.flush()
    page.wait_for_function(
        """n => device.state.ply === 5 && device.state.phase === 'move'
        && starts.length > n""",
        arg=len(starts),
    )
    resumed = page.evaluate("starts")
    follow(6)
    assert page.evaluate("starts") == resumed
    page.get_by_role("button", name=page.evaluate("t('settings')"), exact=True).first.tap()
    expect(
        page.get_by_role("checkbox", name=page.evaluate("t('speech-enable')"), exact=True)
    ).to_be_checked()


def card_voice(browser: Browser) -> None:
    with fixture("speech") as (address, board, voices):
        page = browser.new_page(
            locale="fr-FR", viewport={"width": 390, "height": 844}, is_mobile=True, has_touch=True
        )
        try:
            page.add_init_script("""
              window.WebSocket = class extends WebSocket {
                constructor(...args) {
                  super(...args);
                  window.stream = this;
                }
              };
              window.starts = [];
              const start = AudioBufferSourceNode.prototype.start;
              AudioBufferSourceNode.prototype.start = function(...args) {
                window.output = this.context;
                starts.push(args);
                return start.apply(this, args);
              };
            """)
            page.goto(address)
            expect(page.locator("#board .piece")).to_have_count(32)
            voice_access(page, voices)
            page.evaluate("""async () => {
                window.device = (await import('/store.js')).store;
                window.t = (await import('/locale.js')).t;
            }""")

            def label(key: str) -> str:
                return page.evaluate("key => t(key)", key)

            page.get_by_role("button", name=label("settings"), exact=True).first.tap()
            select = page.get_by_role("checkbox", name=label("speech-card"))
            enable = page.get_by_role("checkbox", name=label("speech-enable"), exact=True)
            handover = page.get_by_role("checkbox", name=label("speech-handover"))
            select.tap()
            downloads = []
            page.on("request", lambda r: downloads.append(r.url) if "/voice?" in r.url else None)
            enable.tap()
            expect(handover).to_be_enabled()
            assert len(page.evaluate("starts")) == 2
            with page.expect_response(
                lambda r: "takeSpeech" in (r.request.post_data or "")
            ) as taken:
                handover.tap()
            assert taken.value.ok
            board.write("e2e4\n")
            board.flush()
            page.wait_for_function("() => device.state.phase === 'move' && starts.length >= 6")
            started = page.evaluate("starts")
            assert all(offset == 0.1 and length == 0.1 for _, offset, length in started)
            board.write("fen " + page.evaluate("device.state.expected") + "\n")
            board.flush()
            page.wait_for_function("() => device.state.ply === 2")
            assert page.evaluate("starts") == started
            reconnect(page, board)
            assert len(downloads) == 2
            with page.expect_response(
                lambda r: "returnSpeech" in (r.request.post_data or "")
            ) as back:
                page.evaluate("output.suspend()")
            assert back.value.ok
            expect(enable).not_to_be_checked()
            expect(handover).not_to_be_checked()
            expect(page.locator("#notice")).to_contain_text(label("speech-failed"))
            assert page.evaluate("document.body.scrollWidth <= innerWidth")

            for file, key in (
                ("en-test.opus", "speech-card-failed"),
                ("en-test.json", "speech-index"),
            ):
                (voices / file).write_bytes(b"{}")
                enable.tap()
                expect(page.locator("#notice")).to_contain_text(label(key))
                expect(enable).not_to_be_checked()
                expect(handover).to_be_disabled()
        finally:
            page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            announcements(browser)
        finally:
            browser.close()
