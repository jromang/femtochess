# /// script
# requires-python = ">=3.11"
# dependencies = ["playwright>=1.55"]
# ///
"""Run a real App and its HTTP server with a fake board in headless Chromium.

From the workspace root, after installing Playwright and its Chromium shell:
    uv run tools/web/smoke.py
"""

import gzip
import json
import os
import re
from http.client import HTTPConnection
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib.parse import urlsplit

from broadcast import broadcast
from club import club, spectator
from duel import duel
from engines import engines
from keyboard import keyboard_game
from opponent import opponent
from photograph import photograph
from players import players
from playwright.sync_api import Browser, Locator, Page, Route, expect, sync_playwright
from readers import readers
from scoresheet import scoresheet
from speech import announcements
from study_smoke import (
    diagrams,
    game_analysis,
    personal_openings,
    practice,
    puzzle_sessions,
    repertoire,
    statistics,
    variations,
)
from teaching import teaching
from transfers import interrupted_games
from web_fixture import binary, fixture


def large_asset(url: str) -> None:
    """A response larger than the board's send window must let its reader run."""
    expected = (Path(__file__).resolve().parents[2] / "crates/web/assets/chess.js").read_bytes()
    connection = HTTPConnection(urlsplit(url).netloc, timeout=8)
    try:
        connection.request("GET", "/chess.js", headers={"Accept-Encoding": "gzip"})
        with connection.getresponse() as reply:
            assert reply.status == 200 and reply.getheader("Content-Encoding") == "gzip"
            with gzip.GzipFile(fileobj=reply) as script:
                assert script.read(len(expected) + 1) == expected
    finally:
        connection.close()


def smoke(page: Page, url: str) -> None:
    large_asset(url)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.on("console", lambda m: print(m.type, m.text) if m.type in ["warning", "error"] else None)
    page.set_default_timeout(12000)
    page.goto(url)
    expect(page.locator("#board .square")).to_have_count(64)
    expect(page.locator("#status")).to_have_text("Connected")
    expect(page.locator("#board .piece")).to_have_count(32)
    # Check the ink itself. Centring a text box used to leave the figures too high.
    assert page.evaluate("""async () => {
        const image = new Image();
        image.src = '/pieces.svg';
        await image.decode();
        const canvas = document.createElement('canvas');
        canvas.width = canvas.height = 100;
        const ctx = canvas.getContext('2d', {willReadFrequently: true});
        for (let i = 0; i < 12; i++) {
            ctx.clearRect(0, 0, 100, 100);
            ctx.drawImage(image, i % 6 * 100, i < 6 ? 0 : 100, 100, 100, 0, 0, 100, 100);
            const pixels = ctx.getImageData(0, 0, 100, 100).data;
            let left = 100, top = 100, right = 0, bottom = 0;
            let black = 0, white = 0;
            for (let j = 0; j < 10000; j++) {
                if (pixels[4*j + 3] < 128) continue;
                if (pixels[4*j + 3] === 255) {
                    if (pixels[4*j] === 0) black++;
                    if (pixels[4*j] === 255) white++;
                }
                const x = j % 100, y = Math.floor(j/100);
                left = Math.min(left, x); right = Math.max(right, x);
                top = Math.min(top, y); bottom = Math.max(bottom, y);
            }
            if (bottom - top < 60 || Math.abs(left + right - 99) > 1 ||
                Math.abs(top + bottom - 99) > 1) return false;
            // The fills and highlights must not show the square through them.
            // Only Cburnett's black pawn has no white detail.
            if (black < 100 || (i !== 11 && white < 100)) return false;
        }
        return true;
    }""")
    expect(page.locator("#panel")).to_contain_text("New game")
    for w, h in [(1250, 850), (820, 1024), (390, 844)]:
        page.set_viewport_size({"width": w, "height": h})
        assert page.evaluate("document.body.scrollWidth <= innerWidth")
        assert page.locator("#board .piece").evaluate_all("""pieces => pieces.every(piece => {
            const square = piece.parentElement;
            const i = "KQRBNPkqrbnp".indexOf(square.dataset.piece);
            const css = getComputedStyle(piece);
            return piece.offsetWidth === square.offsetWidth && piece.offsetWidth > 0 &&
                piece.offsetHeight === square.offsetHeight &&
                css.backgroundImage.includes("pieces.svg") &&
                css.backgroundPosition === (i % 6 * 20) + "% " + (i < 6 ? "0%" : "100%");
        })""")
        if folder := os.environ.get("WEB_SCREENSHOTS"):
            page.screenshot(path=Path(folder) / f"web-{w}.png", full_page=True)

    def click(text: str) -> None:
        page.get_by_role("button", name=text, exact=True).first.click()

    click("Pause")
    expect(page.locator("#panel")).to_contain_text("Resume")
    click("Explore variations")
    expect(page.locator("#panel")).to_contain_text("No analysis available")
    click("Return to game")
    click("Resume")
    click("Clock")
    page.locator("#topSide").click()
    click("New game")
    expect(page.locator("dialog")).to_be_visible()
    click("Close")
    click("Spectator link")
    spectator = page.context.new_page()
    link = page.locator("dialog input")
    # The dialog before it had fields too.
    expect(link).to_have_value(re.compile("^http"))
    watch = link.input_value()
    spectator.goto(watch)
    expect(spectator.locator("#board .square")).to_have_count(64)
    expect(spectator.get_by_role("button", name="New game")).to_have_count(0)
    assert (
        spectator.evaluate("""async () => (await fetch('/api/v1/settings', {
        headers:{Authorization: 'Bearer ' + sessionStorage.getItem('access')}
    })).status""")
        == 403
    )
    assert (
        spectator.evaluate("""async () => (await fetch('/api/v1/personal?kind=config', {
        headers:{Authorization: 'Bearer ' + sessionStorage.getItem('access')}
    })).status""")
        == 403
    )
    click("Close")
    click("Games")
    click("Import")
    page.locator("textarea").fill(
        '[White "Alice"]\n[Black "Bob"]\n\n1. e4 {Better: d4} (1. d4) e5 2. Nf3 *'
    )
    page.locator("dialog button").first.click()
    expect(page.locator("article")).to_contain_text("Alice")
    page.locator("button").filter(has_text="★").first.click()
    page.get_by_placeholder("Search").fill("★")
    expect(page.locator("article")).to_have_count(1)
    page.get_by_label("Select", exact=True).check()
    for plain in [False, True]:
        page.get_by_label("Main line", exact=True).set_checked(plain)
        with page.expect_download() as downloaded:
            click("Download")
        text = downloaded.value.path().read_text()
        assert "Alice" in text and ("Better" in text) != plain and ("d4" in text) != plain
    click("Results")
    expect(page.locator("dialog")).to_contain_text("Alice")
    click("Close")
    click("Replay")
    page.locator("#panel button").filter(has_text=re.compile("^▶$")).first.click()
    page.locator("#panel").get_by_role("button", name="Analyse", exact=True).click()
    expect(page.locator('[placeholder="FEN"]')).to_have_value(re.compile(".*4P3.* b .*"))
    with page.expect_download() as image:
        click("PNG")
    assert image.value.path().read_bytes().startswith(b"\x89PNG")
    click("Train")
    page.locator("article button").first.click()
    page.locator('[data-square="d2"][data-piece="P"]').click()
    page.locator('[data-square="d4"][data-piece=" "]').click()
    expect(page.locator("#panel")).to_contain_text("Correct")
    click("Settings")
    expect(page.locator("main")).to_contain_text("Diagnostics")
    click("Vintage")
    expect(page.locator("article").first).to_be_visible()
    click("Import")
    expect(page.locator("dialog")).to_contain_text("IPFS")
    click("Close")
    spectator.close()
    # Wait for the new game's first live snapshot before issuing another
    # position-sensitive command. Old game IDs are deliberately rejected.
    frames = []
    page.on(
        "websocket",
        lambda stream: stream.on(
            "framereceived", lambda payload: frames.append(json.loads(payload))
        ),
    )
    page.reload()
    expect(page.locator("#status")).to_have_text("Connected")
    click("New game")
    previous = frames[-1]["id"]
    click("Start")
    expect(page.locator("dialog")).to_be_hidden()
    for _ in range(50):
        if frames[-1]["id"] != previous:
            break
        page.wait_for_timeout(100)
    assert frames[-1]["id"] != previous
    expect(page.locator("#notice")).not_to_have_text("Invalid file or request")
    click("Games")
    click("Replay")
    page.locator("#panel button").filter(has_text=re.compile("^▶$")).first.click()
    page.once("dialog", lambda dialog: dialog.accept())
    click("Play from here")
    expect(page.locator("#panel .moves")).to_contain_text("e4")
    expect(page.locator("#panel .corrections")).to_contain_text("e4")
    assert not errors, errors


def direct_access(browser: Browser) -> None:
    """A bookmark and a spectator link keep their respective roles until local revocation."""
    with fixture("direct") as (url, controls):
        assert not urlsplit(url).fragment
        owner = browser.new_page()
        guest = browser.new_page()
        try:
            watch = spectator(owner, url)
            expect(owner.locator("#pair")).to_be_hidden()
            assert owner.evaluate("sessionStorage.getItem('access')") is None
            owner.reload()
            expect(owner.locator("#nav button")).to_have_count(6)
            guest.goto(watch)
            expect(guest.locator("#board .piece")).to_have_count(32)
            expect(guest.locator("#nav button")).to_have_count(1)
            guest.reload()
            expect(guest.locator("#nav button")).to_have_count(1)
            controls.write("protect\n")
            controls.flush()
            for page in [owner, guest]:
                expect(page.locator("#pair")).to_be_visible(timeout=12000)
                assert page.evaluate("sessionStorage.getItem('access')") is None
        finally:
            guest.close()
            owner.close()


def manual_pin_vintage(page: Page, address: str) -> None:
    url, pin = address.split("#pair=")
    page.goto(url)
    page.locator("#code").fill(pin)
    page.locator("#connect").click()
    page.get_by_role("button", name="Nouvelle partie").click()
    page.get_by_label("Adversaire").select_option("Vintage")
    page.locator("select:has(option[value=microchess])").select_option("microchess")
    page.get_by_label("Couleur").select_option("Black")
    expect(page.get_by_label("Cadence", exact=True)).to_be_hidden()
    page.get_by_role("button", name="Commencer").click()
    expect(page.locator("#bottomSide")).to_contain_text("MicroChess", timeout=12000)
    expect(page.locator("#panel .corrections")).to_be_visible(timeout=12000)
    for width, height in [(390, 844), (1250, 850)]:
        page.set_viewport_size({"width": width, "height": height})
        assert page.evaluate("document.body.scrollWidth <= innerWidth")
        if folder := os.environ.get("WEB_SCREENSHOTS"):
            page.screenshot(path=Path(folder) / f"fr-{width}.png", full_page=True)


def transfer(browser: Browser) -> None:
    """Move two collections to a new board with an independent browser."""
    from hashlib import sha256
    from zipfile import ZipFile

    def button(page: Page, name: str) -> Locator:
        return page.get_by_role("button", name=name, exact=True).first

    with TemporaryDirectory() as folder:
        backup = Path(folder) / "backup.zip"
        game = '[White "Alice"]\n[Black "Bob"]\n\n1. e4 {Notes} (1. d4) e5 *'
        study = '[White "Study"]\n[Black "London"]\n\n1. d4 d5 *'
        with fixture() as address:
            context = browser.new_context(locale="en-US")
            try:
                page = context.new_page()
                page.goto(address)
                button(page, "Games").click()
                for collection, text, player in [
                    ("games", game, "Alice"),
                    ("repertoires", study, "Study"),
                ]:
                    button(page, "Import").click()
                    page.locator("dialog textarea").fill(text)
                    page.locator("dialog select").select_option(collection)
                    page.locator("#sheet button").first.click()
                    expect(page.locator("article")).to_contain_text(player)
                    page.get_by_placeholder("Tags").fill("★ " + collection)
                    page.get_by_placeholder("Tags").blur()
                button(page, "Play").click()
                button(page, "New game").click()
                page.locator("dialog select:has(option[value=Black])").select_option("Black")
                page.once("dialog", lambda dialog: dialog.accept("blitz"))
                button(page, "Save").click()
                expect(button(page, "blitz")).to_be_visible()
                button(page, "Close").click()
                button(page, "Settings").click()
                button(page, "Backup").click()
                with page.expect_download() as downloaded:
                    button(page, "Download ZIP").click()
                downloaded.value.save_as(backup)
                with ZipFile(backup) as z:
                    assert len(z.namelist()) == 3
                    for collection, text in [("games", game), ("repertoires", study)]:
                        name = next(n for n in z.namelist() if n.startswith(collection + "/"))
                        assert z.read(name).decode() == text
                    assert b"access" not in z.read("femtochess.json")
                    # An older copy under the same name must leave Alice's game alone.
                    other = Path(folder) / "other.zip"
                    files = {path: z.read(path) for path in z.namelist()}
                    path = next(n for n in files if n.startswith("games/"))
                    files[path] = game.replace("Alice", "Carol").encode()
                    meta = json.loads(files["femtochess.json"])
                    meta["files"][path]["sha256"] = sha256(files[path]).hexdigest()
                    files["femtochess.json"] = json.dumps(meta).encode()
                    with ZipFile(other, "w") as modified:
                        for name, data in files.items():
                            modified.writestr(name, data)
            finally:
                context.close()
        with fixture() as address:
            context = browser.new_context(locale="en-US", viewport={"width": 390, "height": 844})
            try:
                page = context.new_page()
                page.goto(address)
                button(page, "Games").click()
                for step, preview in enumerate(["New files 2", "New files 2", "Identical 2"]):
                    button(page, "Backup").click()
                    page.locator("dialog input[type=file]").set_input_files(backup)
                    button(page, "Preview").click()
                    expect(page.locator("dialog")).to_contain_text(preview)
                    if step == 0 and (images := os.environ.get("WEB_SCREENSHOTS")):
                        assert page.evaluate("document.body.scrollWidth <= innerWidth")
                        page.screenshot(path=Path(images) / "restore.png", full_page=True)
                    if preview.startswith("Identical"):
                        break
                    if step == 1:
                        button(page, "Restore").click()
                        expect(page.locator("dialog")).to_contain_text("Restored 2 / 2")
                    button(page, "Close").click()
                page.locator("dialog input[type=file]").set_input_files(other)
                button(page, "Preview").click()
                expect(page.locator("dialog")).to_contain_text("Conflicts 1")
                button(page, "Restore").click()
                expect(page.locator("dialog")).to_contain_text("Restored 0 / 0")
                button(page, "Close").click()
                expect(page.locator("article")).to_contain_text("Alice")
                expect(page.get_by_placeholder("Tags")).to_have_value("★ games")
                page.locator("#page select").select_option("repertoires")
                expect(page.locator("article")).to_contain_text("Study")
                expect(page.get_by_placeholder("Tags")).to_have_value("★ repertoires")
                button(page, "Play").click()
                button(page, "New game").click()
                button(page, "blitz").click()
                expect(page.locator("dialog select:has(option[value=Black])")).to_have_value(
                    "Black"
                )
            finally:
                context.close()


def lichess_import(browser: Browser) -> None:
    with fixture() as address:
        page = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
        page.set_default_timeout(12000)
        dialog = page.locator("dialog")
        cards = page.locator("article")
        errors, requests = [], []
        page.on("pageerror", lambda e: errors.append(str(e)))
        first = (
            '[Event "Book"]\n[ChapterName "First"]\n\n'
            "1. e4 {Plan} { [%cal Ge2e4] } e5 (1... c5 $1 {Sicilian}) 2. Nf3 *"
        )
        second = '[Event "Book"]\n[ChapterName "Second"]\n\n1. d4 d5 *'
        study = "\n\n".join(
            [
                first,
                second,
                '[Event "Intro"]\n\n{Introduction} *',
                '[Event "Ending"]\n[SetUp "1"]\n[FEN "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1"]\n\n1. e4 *',
            ]
        )

        def export(route: Route) -> None:
            request = route.request
            requests.append(request.url)
            assert request.method == "GET"
            assert not {"authorization", "cookie", "referer"}.intersection(request.all_headers())
            status, body = 200, study
            if "Hide1234" in request.url:
                status, body = 404, ""
            if "Wait1234" in request.url:
                status, body = 429, ""
            if "Game1234" in request.url:
                body = '[White "Ada"]\n[Black "Bob"]\n\n1. c4 e5 *'
            route.fulfill(
                status=status,
                headers={"access-control-allow-origin": "*"},
                content_type="application/x-chess-pgn",
                body=body,
            )

        def click(text: str) -> None:
            page.get_by_role("button", name=text, exact=True).first.click()

        def preview(path: str) -> None:
            dialog.locator("input[type=url]").fill("https://lichess.org/" + path)
            click("Preview")

        page.route("https://lichess.org/**", export)
        try:
            page.goto(address)
            click("Games")
            click("Lichess")
            preview("study/Hide1234")
            expect(dialog).to_contain_text("Private or unavailable")
            preview("study/Book1234")
            expect(dialog).to_contain_text("3 / 4")
            expect(dialog).to_contain_text("No moves")
            dialog.locator("select").select_option("repertoires")
            expect(dialog).to_contain_text("Games only")
            expect(dialog).to_contain_text("2 / 4")
            dialog.get_by_label("All", exact=True).uncheck()
            expect(dialog.get_by_role("button", name="Import")).to_be_disabled()
            dialog.get_by_label(re.compile("First")).check()
            expect(dialog).to_contain_text("1 / 4")
            assert dialog.evaluate("d => d.scrollWidth <= d.clientWidth")
            if folder := os.environ.get("WEB_SCREENSHOTS"):
                page.screenshot(path=Path(folder) / "lichess.png")
            dialog.get_by_role("button", name="Import").click()
            expect(cards).to_have_count(1)
            expect(cards).to_contain_text("First")
            with page.expect_download() as downloaded:
                click("PGN")
            assert downloaded.value.path().read_text().strip() == first
            click("Lichess")
            preview("Game1234/black#4")
            expect(dialog).to_contain_text("Ada")
            dialog.locator("select").select_option("games")
            dialog.get_by_role("button", name="Import").click()
            expect(cards).to_have_count(1)
            expect(cards).to_contain_text("Ada")
            # Closing the dialog aborts a pending preview without writing a file.
            page.evaluate("""() => {
                const original = window.fetch;
                window.fetch = (url, opts) => String(url).includes('Slow1234')
                    ? new Promise((_, reject) => opts.signal.addEventListener('abort', () => {
                        window.previewCancelled = true;
                        reject(opts.signal.reason);
                    })) : original(url, opts);
            }""")
            click("Lichess")
            preview("study/Slow1234")
            click("Close")
            expect(dialog).to_be_hidden()
            click("Lichess")
            assert page.evaluate("window.previewCancelled")
            preview("study/Wait1234")
            expect(dialog).to_contain_text("Wait before trying again")
            preview("study/Book1234")
            expect(dialog).to_contain_text("Wait before trying again")
            click("Close")
            assert len(requests) == 4
            expect(cards).to_have_count(1)
            assert not errors, errors
        finally:
            page.close()


def inventory(browser: Browser) -> None:
    """Check a signed item on a narrow phone, without starting a download."""
    with fixture("inventory") as address:
        page = browser.new_page(locale="fr-FR", viewport={"width": 360, "height": 740})
        page.set_default_timeout(12000)
        dialog = page.locator("dialog")
        try:
            page.goto(address)
            page.get_by_role("button", name="Réglages", exact=True).first.click()
            page.get_by_role("button", name="Mises à jour", exact=True).first.click()
            dialog.get_by_role("button", name="Vérifier", exact=True).click()
            expect(dialog).to_contain_text("Non vérifié")
            dialog.get_by_role("button", name=re.compile("Vérifier · ")).click()
            expect(dialog).to_contain_text("Conforme")
            expect(dialog.get_by_role("button", name=re.compile("^Télécharger"))).to_have_count(0)
            assert dialog.evaluate("el => el.scrollWidth <= el.clientWidth")
        finally:
            page.close()


def updates(browser: Browser) -> None:
    """Use a signed local release, shared choices and an explicit device handoff."""
    with fixture("updates") as address:
        page = browser.new_page(locale="fr-FR", viewport={"width": 390, "height": 844})
        page.set_default_timeout(12000)
        dialog = page.locator("dialog")

        def button(name: str) -> Locator:
            return page.get_by_role("button", name=name, exact=True).first

        try:
            page.goto(address)
            button("Réglages").click()
            page.route("**/api/v1/ask", lambda route: route.abort(), times=1)
            button("Mises à jour").click()
            expect(dialog).to_contain_text("L’échiquier ne répond pas")
            expect(dialog).to_contain_text("0.1.0")
            button("Vérifier").click()
            expect(dialog).to_contain_text("Logiciel 0.2.0")
            notes = dialog.get_by_role("checkbox", name=re.compile("Release notes"))
            expect(notes).not_to_be_checked()
            notes.check()
            # Close and reopen to read back the choice made on the app thread.
            expect(dialog.locator("[inert]")).to_have_count(0)
            button("Fermer").click()
            button("Mises à jour").click()
            expect(notes).to_be_checked()
            assert dialog.evaluate("el => el.scrollWidth <= el.clientWidth")
            if images := os.environ.get("WEB_SCREENSHOTS"):
                page.screenshot(path=Path(images) / "updates.png")
            download = dialog.get_by_role("button", name=re.compile("^Télécharger"))
            page.once("dialog", lambda prompt: prompt.dismiss())
            download.click()
            expect(notes).to_be_checked()
            page.once("dialog", lambda prompt: prompt.accept())
            download.click()
            expect(dialog).to_contain_text("Confirmez le redémarrage sur l’appareil.")
            expect(download).to_have_count(0)
            button("Ouvrir sur l’appareil").click()
            expect(dialog.get_by_role("alert")).to_have_text("Sur l’appareil")
            expect(dialog.get_by_role("button")).to_have_count(2)
            button("Fermer").click()
        finally:
            page.close()


def playing_profiles(browser: Browser) -> None:
    """Card profiles stay separate from local profiles and never auto-start."""
    with fixture("books") as address:
        page = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
        page.set_default_timeout(12000)
        dialog = page.locator("dialog")

        def button(name: str) -> Locator:
            return page.get_by_role("button", name=name, exact=True).first

        def save(action: str, name: str) -> None:
            page.once("dialog", lambda prompt: prompt.accept(name))
            button(action).click()
            expect(button(name)).to_be_visible()

        def select(value: str) -> Locator:
            return dialog.locator(f"select:has(option[value='{value}'])")

        try:
            page.goto(address)
            button("New game").click()
            select("Black").select_option("Black")
            odds = "40/75:70/15+30"
            available = select(odds).locator(f"option[value='{odds}']")
            expect(available).to_have_count(1)
            assert available.inner_text() != odds
            select(odds).select_option(odds)
            save("Save on device", "Handicap")
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
            button("Close").click()
            page.reload()
            button("New game").click()
            button("Handicap").click()
            expect(select(odds)).to_have_value(odds)
            expect(available).to_have_count(1)
            button("Close").click()
            button("New game").click()
            select("Black").select_option("Black")
            select("5+3").select_option("5+3")
            select("mistakes").select_option("mistakes")
            select("Strong").select_option("Strong")
            select("b.bin").select_option("b.bin")
            select("highest").select_option("highest")
            dialog.get_by_label("Minimum share").select_option("20")
            dialog.get_by_label("Last book move").select_option("6")
            save("Save on device", "Rapide")
            select("Black").select_option("White")
            save("Duplicate", "Blitz")
            select("5+3").select_option("3+2")
            save("Save on device", "Blitz 3+2")
            expect(button("Blitz")).to_have_count(0)
            assert page.evaluate("!localStorage.getItem('femto.profiles')")
            page.reload()
            button("New game").click()
            button("Rapide").click()
            expect(select("Black")).to_have_value("Black")
            expect(select("5+3")).to_have_value("5+3")
            expect(select("mistakes")).to_have_value("mistakes")
            expect(select("b.bin")).to_have_value("b.bin")
            expect(select("highest")).to_have_value("highest")
            expect(dialog.get_by_label("Minimum share")).to_have_value("20")
            expect(dialog.get_by_label("Last book move")).to_have_value("6")
            if images := os.environ.get("WEB_SCREENSHOTS"):
                assert page.evaluate("document.body.scrollWidth <= innerWidth")
                page.screenshot(path=Path(images) / "profiles.png")
            button("Blitz 3+2").click()
            expect(select("Black")).to_have_value("White")
            expect(select("5+3")).to_have_value("3+2")
            page.once("dialog", lambda prompt: prompt.accept())
            button("Blitz 3+2").locator("..").get_by_role("button", name="Delete").click()
            expect(button("Blitz 3+2")).to_have_count(0)
            button("Close").click()
            page.evaluate("""localStorage.setItem('femto.profiles', JSON.stringify({
                Old:{engine:'HumanLike',color:'White',elo:1500,cadence:1},
                Missing:{engine:'Vintage',vintage:'missing-test',level:1,color:'White',elo:1500}
            }))""")
            button("New game").click()
            button("Old").click()
            expect(select("5+3")).to_have_value("3+0")
            button("Missing").click()
            expect(dialog).to_contain_text("Unavailable")
            expect(button("Start")).to_be_disabled()
            button("Rapide").click()
            expect(select("Black")).to_have_value("Black")
            button("Start").click()
            expect(dialog).to_be_hidden()
            expect(page.locator("#panel .corrections")).to_be_visible(timeout=12000)
        finally:
            page.close()


def personal_transfer(browser: Browser) -> None:
    """Check optional data on two unrelated cards and verify live settings."""
    from zipfile import ZipFile

    def button(name: str) -> Locator:
        return page.get_by_role("button", name=name, exact=True).first

    with TemporaryDirectory() as folder:
        backup = Path(folder) / "personal.zip"
        for source in [True, False]:
            with fixture("personal" if source else None) as address:
                page = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
                try:
                    page.set_default_timeout(12000)
                    page.goto(address)
                    button("Settings").click()
                    button("Backup").click()
                    dialog = page.locator("dialog")
                    if source:
                        with page.expect_download() as downloaded:
                            button("Download ZIP").click()
                        with ZipFile(downloaded.value.path()) as z:
                            assert z.namelist() == ["femtochess.json"]
                        dialog.get_by_text("Include in ZIP", exact=True).click()
                        dialog.get_by_role("checkbox", name="Device settings and progress").check()
                        with page.expect_download() as downloaded:
                            button("Download ZIP").click()
                        downloaded.value.save_as(backup)
                        with ZipFile(backup) as z:
                            assert len(z.namelist()) == 5
                            assert b"private-bridge" not in z.read("config/settings.toml")
                            assert b"Private study" not in z.read("config/settings.toml")
                            assert b"solved = 12" in z.read("config/puzzles.toml")
                            assert "config/private.toml" not in z.namelist()
                        continue
                    dialog.locator("input[type=file]").set_input_files(backup)
                    button("Preview").click()
                    expect(dialog).to_contain_text("New files 4")
                    expect(button("Restore")).to_be_disabled()
                    dialog.get_by_role("checkbox", name="Device settings and progress").check()
                    expect(button("Restore")).to_be_enabled()
                    if images := os.environ.get("WEB_SCREENSHOTS"):
                        page.screenshot(path=Path(images) / "personal.png")
                    button("Restore").click()
                    expect(dialog).to_contain_text("Restored 4 / 4")
                    expect(page.locator("#page select:has(option[value=fr])")).to_have_value("fr")
                    button("Preview").click()
                    expect(dialog).to_contain_text("Identical 4")
                    assert (
                        page.evaluate("""async () => (await (await fetch('/api/v1/settings', {
                        headers:{Authorization: 'Bearer ' + sessionStorage.getItem('access')}
                    })).json()).language""")
                        == "fr"
                    )
                finally:
                    page.close()

        with fixture() as address:
            page = browser.new_page(locale="en-US")
            try:
                page.goto(address)
                button("New game").click()
                page.get_by_label("Opponent").select_option("Vintage")
                page.locator("select:has(option[value=microchess])").select_option("microchess")
                page.locator("dialog select:has(option[value=Black])").select_option("Black")
                button("Start").click()
                expect(page.locator("#panel .corrections")).to_be_visible(timeout=12000)
                with ZipFile(backup) as z:
                    progress = z.read("config/puzzles.toml").decode()
                # A valid record is refused once the engine has played a move.
                assert page.evaluate(
                    """async body => {
                    const headers = {Authorization: 'Bearer ' + sessionStorage.getItem('access')};
                    const r = await fetch('/api/v1/record?name=puzzles.toml', {
                        method:'POST', headers, body
                    });
                    const {code} = await r.json();
                    const list = await fetch('/api/v1/personal?kind=config', {headers});
                    const files = await list.json();
                    return code === 'gameInProgress' && !files.includes('puzzles.toml');
                }""",
                    progress,
                )
            finally:
                page.close()


if __name__ == "__main__":
    binary()
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        try:
            direct_access(browser)
            interrupted_games(browser)
            lichess_import(browser)
            repertoire(browser)
            statistics(browser)
            practice(browser)
            puzzle_sessions(browser)
            game_analysis(browser)
            teaching(browser)
            variations(browser)
            engines(browser)
            duel(browser)
            readers(browser)
            personal_openings(browser)
            diagrams(browser)
            photograph(browser)
            updates(browser)
            inventory(browser)
            playing_profiles(browser)
            players(browser)
            personal_transfer(browser)
            transfer(browser)
            keyboard_game(browser)
            scoresheet(browser)
            opponent(browser)
            broadcast(browser)
            announcements(browser)
            club(browser)
            for locale, check in [("en-US", smoke), ("fr-FR", manual_pin_vintage)]:
                with fixture() as address:
                    context = browser.new_context(locale=locale)
                    try:
                        check(context.new_page(), address)
                    finally:
                        context.close()
        finally:
            browser.close()
    print("Web smoke test passed")
