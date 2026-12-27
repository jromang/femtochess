"""Check local players against the same device as smoke.py."""

from zipfile import ZipFile

from playwright.sync_api import Browser, Page, expect, sync_playwright
from smoke import fixture


def archive(page: Page) -> dict[str, bytes]:
    page.evaluate("async () => (await import('/views/backup.js')).backups()")
    dialog = page.locator("dialog")
    save = page.evaluate("async () => (await import('/locale.js')).t('download-zip')")
    with page.expect_download() as downloaded:
        dialog.get_by_role("button", name=save).click()
    with ZipFile(downloaded.value.path()) as saved:
        data = {path: saved.read(path) for path in saved.namelist()}
    page.locator("#close").click()
    return data


def players(browser: Browser) -> None:
    with fixture("progress") as address:
        page = browser.new_page(locale="fr-FR", viewport={"width": 360, "height": 810})
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.set_default_timeout(12000)
        page.goto(address)
        expect(page.locator("#nav button")).to_have_count(6)
        page.locator("#nav button").last.click()
        picks = page.locator(".player-list button")
        active = page.locator('.player-list [aria-pressed="true"]')
        expect(picks).to_have_count(2)
        original = page.evaluate("async () => (await import('/store.js')).game().player")
        game = '[White "A"]\\n[Black "B"]\\n\\n1. e4 e5 *'
        put = """async ([folder, pgn]) => {
            const api = await import('/api.js');
            await api.sendFile(folder, {as:"copy", name:"same.pgn"}, pgn);
        }"""
        for folder in ["games", "repertoires"]:
            page.evaluate(put, [folder, game])
        page.evaluate("async () => (await import('/store.js')).save('practice.Player', {a:1})")
        first = archive(page)
        assert first["games/same.pgn"] == game.encode()
        assert first["repertoires/same.pgn"] == game.encode()

        def name_player(action: str, name: str) -> None:
            label = page.evaluate("async key => (await import('/locale.js')).t(key)", action)
            page.get_by_role("button", name=label, exact=True).click()
            form = page.locator("article form")
            form.locator("input").fill(name)
            form.locator('[type="submit"]').click()
            expect(active).to_contain_text(name)

        name_player("new-player", "Noé")
        assert (
            page.evaluate("async () => (await import('/store.js')).stored('practice.Player')") == {}
        )
        assert page.evaluate("async () => (await import('/api.js')).listPersonal('config')") == []
        assert set(archive(page)) == {"femtochess.json"}
        stale = page.evaluate(
            """async old => {
            const headers = {Authorization: 'Bearer '+sessionStorage.getItem('access'),
                             'X-Femto-Player':old};
            const response = await fetch('/api/v1/games?offset=0', {headers});
            return (await response.json()).code;
        }""",
            original,
        )
        assert stale == "stalePlayer"
        other = game.replace("e4 e5", "d4 d5")
        page.evaluate(put, ["games", other])
        name_player("rename-player", "Ana")
        second = archive(page)
        assert second["games/same.pgn"] == other.encode()
        assert "repertoires/same.pgn" not in second
        picks.last.click()
        expect(page.locator("#nav button")).to_have_count(4)
        picks.first.click()
        expect(page.locator("#nav button")).to_have_count(6)
        expect(picks.first).to_have_attribute("aria-pressed", "true")
        assert page.evaluate(
            "async () => (await import('/store.js')).stored('practice.Player')"
        ) == {"a": 1}
        assert archive(page)["games/same.pgn"] == first["games/same.pgn"]
        assert not errors, errors
        page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            players(browser)
        finally:
            browser.close()
