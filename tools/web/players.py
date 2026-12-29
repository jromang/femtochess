"""Check local players against the same device as smoke.py."""

from pathlib import Path
from zipfile import ZipFile

from playwright.sync_api import Browser, Page, expect, sync_playwright
from web_fixture import fixture


def label(page: Page, key: str) -> str:
    return page.evaluate("async key => (await import('/locale.js')).t(key)", key)


def download(page: Page) -> Path:
    page.evaluate("async () => (await import('/views/backup.js')).backups()")
    dialog = page.locator("dialog")
    with page.expect_download() as downloaded:
        dialog.get_by_role("button", name=label(page, "download-zip")).click()
    page.locator("#close").click()
    return downloaded.value.path()


def contents(path: Path) -> dict[str, bytes]:
    with ZipFile(path) as saved:
        return {name: saved.read(name) for name in saved.namelist()}


def restore(page: Page, backup: Path) -> None:
    page.evaluate("async () => (await import('/views/backup.js')).backups()")
    dialog = page.locator("dialog")
    dialog.locator('input[type="file"]').set_input_files(backup)
    dialog.get_by_role("button", name=label(page, "preview"), exact=True).click()
    confirm = dialog.get_by_role("button", name=label(page, "restore"), exact=True)
    expect(confirm).to_be_enabled()
    expect(dialog).to_contain_text("× games/same.pgn")
    expect(dialog).to_contain_text("+ repertoires/same.pgn")
    confirm.click()
    expect(dialog).to_contain_text(label(page, "restored"))
    page.locator("#close").click()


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
        backup = download(page)
        first = contents(backup)
        assert first["games/same.pgn"] == game.encode()
        assert first["repertoires/same.pgn"] == game.encode()

        def name_player(action: str, name: str) -> None:
            page.get_by_role("button", name=label(page, action), exact=True).click()
            form = page.locator("article form")
            form.locator("input").fill(name)
            form.locator('[type="submit"]').click()
            expect(active).to_contain_text(name)

        name_player("new-player", "Noé")
        assert (
            page.evaluate("async () => (await import('/store.js')).stored('practice.Player')") == {}
        )
        assert page.evaluate("async () => (await import('/api.js')).listPersonal('config')") == []
        assert set(contents(download(page))) == {"femtochess.json"}
        stale = page.evaluate(
            """async ([old, game]) => {
            const headers = {Authorization: 'Bearer '+sessionStorage.getItem('access'),
                             'X-Femto-Player':old};
            const read = await fetch('/api/v1/games?offset=0', {headers});
            const write = await fetch('/api/v1/games?as=copy&name=stale.pgn', {
                headers, method: 'POST', body: game
            });
            return Promise.all([read, write].map(async response =>
                [response.status, (await response.json()).code]));
        }""",
            [original, game],
        )
        assert stale == [[409, "stalePlayer"], [409, "stalePlayer"]]
        other = game.replace("e4 e5", "d4 d5")
        page.evaluate(put, ["games", other])
        name_player("rename-player", "Ana")
        second = contents(download(page))
        assert second["games/same.pgn"] == other.encode()
        assert "repertoires/same.pgn" not in second
        restore(page, backup)
        restored = contents(download(page))
        assert restored["games/same.pgn"] == second["games/same.pgn"]
        assert restored["repertoires/same.pgn"] == first["repertoires/same.pgn"]
        assert set(restored) == set(first)
        picks.last.click()
        expect(page.locator("#nav button")).to_have_count(4)
        picks.first.click()
        expect(page.locator("#nav button")).to_have_count(6)
        expect(picks.first).to_have_attribute("aria-pressed", "true")
        assert page.evaluate(
            "async () => (await import('/store.js')).stored('practice.Player')"
        ) == {"a": 1}
        original_files = contents(download(page))
        assert set(original_files) == set(first)
        for path in ["games/same.pgn", "repertoires/same.pgn"]:
            assert original_files[path] == first[path]
        assert not errors, errors
        page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            players(browser)
        finally:
            browser.close()
