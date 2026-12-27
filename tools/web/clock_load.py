"""Measure the live clock with a spectator and catalogue traffic, on a temporary card."""

from playwright.sync_api import Browser, Page, expect, sync_playwright
from web_fixture import fixture


def sample(page: Page) -> dict[str, float]:
    """The device sampled its clock between sending the request and receiving its answer."""
    return page.evaluate("""async () => {
        const headers = {Authorization: 'Bearer ' + sessionStorage.getItem('access')};
        const before = performance.now();
        const response = await fetch('/api/v1/state', {headers, cache: 'no-store'});
        const state = await response.json();
        if (!response.ok || state.running !== 0 || state.ply !== 2)
            throw new Error('The position or running side changed');
        return {before, after: performance.now(), remaining: state.clock[0]};
    }""")


def measure(browser: Browser) -> None:
    with fixture("practice") as (address, board):
        owner = browser.new_page()
        spectator = browser.new_page()
        try:
            owner.goto(address)
            expect(owner.locator("#board .piece")).to_have_count(32)
            watch = owner.evaluate("""async () => {
                const {spectatorToken} = await import('/api.js');
                return location.origin + '/#watch=' + await spectatorToken();
            }""")
            spectator.goto(watch)
            expect(spectator.locator("#board .piece")).to_have_count(32)
            owner.evaluate("async () => { window.device = (await import('/store.js')).store; }")
            board.write("e2e4\n")
            board.flush()
            owner.wait_for_function("() => device.state.phase === 'move'")
            board.write("fen " + owner.evaluate("device.state.expected") + "\n")
            board.flush()
            owner.wait_for_function("() => device.state.ply === 2 && device.state.running === 0")
            expect(spectator.locator("#bottomSide.running")).to_be_visible()
            first = sample(owner)
            programmes, requests = owner.evaluate("""async () => {
                const api = await import('/api.js');
                const start = performance.now();
                const [catalogue] = await Promise.all([api.catalogue(), api.settings()]);
                let count = 1;
                while (performance.now() - start < 30000) {
                    await api.settings();
                    count++;
                }
                return [catalogue.length, count];
            }""")
            last = sample(owner)
            elapsed = first["remaining"] - last["remaining"]
            lower = last["before"] - first["after"]
            upper = last["after"] - first["before"]
            print(
                f"{programmes} programmes, clock {elapsed:.0f} ms, browser {lower:.1f}–{upper:.1f} ms"
            )
            print(f"{requests} settings requests")
            assert programmes > 0 and elapsed > 0
            # Integer clock readings at both ends can each be rounded by a millisecond.
            assert lower - 2 <= elapsed <= upper + 2
        finally:
            spectator.close()
            owner.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            measure(browser)
        finally:
            browser.close()
