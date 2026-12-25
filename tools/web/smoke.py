# /// script
# requires-python = ">=3.11"
# dependencies = ["playwright>=1.55"]
# ///
"""Run a real App and its HTTP server with a fake board in headless Chromium.

From the workspace root, after installing Playwright and its Chromium shell:
    uv run tools/web/smoke.py
"""

import json
import os
import re
import subprocess
from collections.abc import Generator
from contextlib import contextmanager
from functools import cache
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import Any

from playwright.sync_api import Browser, Locator, Page, Route, expect, sync_playwright


@cache
def binary() -> str:
    if path := os.environ.get("WEB_FIXTURE_BINARY"):
        return path
    built = subprocess.check_output(
        [
            "cargo",
            "test",
            "-p",
            "femtochess-app",
            "--lib",
            "--no-run",
            "--message-format=json-render-diagnostics",
        ],
        text=True,
    )
    for line in built.splitlines():
        obj = json.loads(line)
        if obj.get("executable") and obj["target"]["name"] == "femtochess_app":
            return obj["executable"]
    raise RuntimeError("Missing femtochess-app test binary")


@contextmanager
def fixture(
    personal: bool = False,
    updates: bool = False,
    occupancy: bool = False,
    variation: bool = False,
    practice: bool = False,
    progress: bool = False,
) -> Generator[Any]:
    with TemporaryDirectory() as temp:
        proc = subprocess.Popen(
            [binary(), "web_browser_fixture", "--ignored", "--nocapture"],
            stdout=subprocess.PIPE,
            stdin=subprocess.PIPE if practice else None,
            text=True,
            env={
                **os.environ,
                "TMPDIR": temp,
                **({"WEB_PROGRESS_FIXTURE": "1"} if progress else {}),
                **({"WEB_PRACTICE_FIXTURE": "1"} if practice else {}),
                **({"WEB_VARIATION_FIXTURE": "1"} if variation else {}),
                **({"WEB_PERSONAL_FIXTURE": "1"} if personal else {}),
                **({"WEB_UPDATES_FIXTURE": "1"} if updates else {}),
                **({"WEB_OCCUPANCY_FIXTURE": "1"} if occupancy else {}),
            },
        )
        try:
            for line in proc.stdout or ():
                if "WEB_FIXTURE " in line:
                    url = line.split("WEB_FIXTURE ")[1].strip()
                    yield (url, proc.stdin) if practice else url
                    return
            raise RuntimeError("The test server did not start")
        finally:
            if proc.poll() is None:
                proc.terminate()
            proc.wait()


def smoke(page: Page, url: str) -> None:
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
            const i = "KQRBNPkqrbnp".indexOf(square.ariaLabel.slice(-1));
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
    watch = page.locator("dialog input").input_value()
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
        spectator.evaluate("""async () => (await fetch('/api/v1/personal', {
        headers:{Authorization: 'Bearer ' + sessionStorage.getItem('access'), 'X-Collection':'config'}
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
    click("★")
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
    click("▶")
    page.locator("#panel").get_by_role("button", name="Analyse", exact=True).click()
    expect(page.locator('[placeholder="FEN"]')).to_have_value(re.compile(".*4P3.* b .*"))
    with page.expect_download() as image:
        click("PNG")
    assert image.value.path().read_bytes().startswith(b"\x89PNG")
    click("Train")
    page.locator("article button").first.click()
    page.locator('[aria-label="d2 P"]').click()
    page.locator('[aria-label="d4  "]').click()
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
    click("▶")
    page.once("dialog", lambda dialog: dialog.accept())
    click("Play from here")
    expect(page.locator("#panel .moves")).to_contain_text("e4")
    expect(page.locator("#panel .corrections")).to_contain_text("e4")
    assert not errors, errors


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


def repertoire(browser: Browser) -> None:
    with fixture() as address:
        page = browser.new_page(locale="fr-FR", viewport={"width": 390, "height": 850})
        page.set_default_timeout(12000)
        page.on(
            "dialog",
            lambda dialog: dialog.accept("Blancs") if dialog.type == "prompt" else dialog.accept(),
        )
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        panel = page.locator("#panel")

        def click(text: str) -> None:
            page.get_by_role("button", name=text, exact=True).first.click()

        try:
            page.goto(address)
            click("Parties")
            page.locator("#page select").first.select_option("repertoires")
            click("Importer")
            page.locator("textarea").fill(
                '[Event "Italienne"]\n[Orientation "white"]\n\n1. e4 e5 (1... c5 {Sicilienne}) 2. Nf3 *\n\n'
                '[Event "Française"]\n\n1. e4 e6 2. d4 *'
            )
            page.locator("dialog button").first.click()
            expect(page.locator("article")).to_have_count(2)
            click("Modifier le répertoire")
            click("Réponses manquantes · 1")
            expect(panel.locator("textarea")).to_have_value("Sicilienne")
            page.locator('[aria-label="g1 N"]').click()
            page.locator('[aria-label="f3  "]').click()
            panel.locator("textarea").fill("Développer le cavalier")
            click("◀")
            click("Définir comme ligne principale")
            expect(panel).to_contain_text("Réponses manquantes · 0")
            assert panel.evaluate("el => el.scrollWidth <= el.clientWidth")
            if folder := os.environ.get("WEB_SCREENSHOTS"):
                expect(page.locator("#notice")).to_be_hidden()
                page.screenshot(path=Path(folder) / "repertoire.png")
            click("Enregistrer")
            expect(panel.get_by_role("button", name="Échiquier physique")).to_be_enabled()
            click("Retour")
            expect(page.locator("article")).to_have_count(2)
            click("Modifier le répertoire")
            click("1. e4")
            expect(panel.locator(".repertoire-choices button").first).to_have_text("1… c5")
            click("1… c5")
            click("2. Nf3")
            expect(panel.locator("textarea")).to_have_value("Développer le cavalier")
            panel.get_by_label("Chapitre").select_option("1")
            expect(panel).to_contain_text("1. e4")
            with page.expect_download() as downloaded:
                click("PGN")
            pgn = downloaded.value.path().read_text()
            assert "Française" in pgn and "Sicilienne" in pgn and "1... e5" in pgn
            click("Retour")
            click("Nouveau répertoire")
            page.locator('[aria-label="d2 P"]').click()
            page.locator('[aria-label="d4  "]').click()
            panel.locator("select").last.select_option("black")
            page.locator('[aria-label="d7 p"]').click()
            page.locator('[aria-label="d5  "]').click()
            click("Enregistrer")
            expect(panel.get_by_role("button", name="Échiquier physique")).to_be_enabled()
            click("Échiquier physique")
            expect(page.locator("#notice")).to_have_text("Suivez les indications de l’échiquier")
            assert not errors, errors
        finally:
            page.close()


def statistics(browser: Browser) -> None:
    with fixture(progress=True) as address:
        page = browser.new_page(locale="fr-FR", viewport={"width": 360, "height": 810})
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.set_default_timeout(12000)

        def click(name: str) -> None:
            page.get_by_role("button", name=name, exact=True).first.click()

        try:
            page.goto(address)
            click("Parties")
            click("Importer")
            page.locator("textarea").fill(
                '[White "Player"]\n[Black "Maia"]\n[Date "2026.11.20"]\n[WhiteElo "1460"]\n'
                '[BlackType "program"]\n[FemtoAids "hint"]\n[Opening "Bird"]\n[Result "0-1"]\n\n'
                "1. f4? {[%clk 00:04:59] [%emt 0:00:02.5] Mieux : e4.} e5 0-1\n\n"
                '[White "Bob"]\n[Black "Player"]\n[Date "2026.11.21"]\n[BlackElo "1470"]\n'
                '[FemtoAids "none"]\n[Result "0-1"]\n\n1. d4 d5 0-1\n\n'
                '[White "Player"]\n[Black "Guest"]\n[Result "*"]\n\n1. e4 *'
            )
            page.locator("dialog button").first.click()
            expect(page.locator("article")).to_have_count(3)
            click("Résultats")
            box = page.locator("dialog .stats")
            expect(box).to_contain_text("Date inconnue 1")
            expect(box).to_contain_text("1470 (+10)")
            expect(box.locator("table").first.locator("tr").last.locator("td")).to_have_text(
                ["Tous", "1", "0", "1", "1"]
            )
            if folder := os.environ.get("WEB_SCREENSHOTS"):
                expect(page.locator("#notice")).to_be_hidden()
                page.screenshot(path=Path(folder) / "stats.png", full_page=True)
            assert box.evaluate("el => el.scrollWidth <= el.clientWidth")
            box.locator("summary").first.click()
            expect(box).to_contain_text("Parties comptabilisées 3")
            expect(box).to_contain_text("Résolus 2 · Échoués 1 · Série en cours 1")
            expect(box.locator("canvas")).to_have_count(3)
            box.locator("summary").first.click()
            player, aids = box.locator("select").all()
            player.select_option("Guest")
            expect(box).to_contain_text("Parties 1")
            player.select_option("Player")
            aids.select_option("Assisted")
            expect(box).to_contain_text("Erreurs signalées par partie 1")
            box.locator("summary", has_text="Adversaire").click()
            expect(box).to_contain_text("Moteur · Maia")
            box.locator("summary", has_text="Ouverture").click()
            expect(box).to_contain_text("Bird")
            box.locator("summary", has_text="Rejouer").click()
            box.locator(".game-log button").click()
            expect(page.locator("#panel")).to_contain_text(
                "Temps du coup 0:00:02.5 · Pendule 00:04:59"
            )
            expect(page.locator("#panel")).to_contain_text("Mieux")
            assert not errors, errors
        finally:
            page.close()


def puzzle_sessions(browser: Browser) -> None:
    with fixture(practice=True) as (address, moves):
        page = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
        page.set_default_timeout(12000)
        page.on("dialog", lambda d: d.accept("R") if d.type == "prompt" else d.accept())
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        panel = page.locator("#panel")
        library = page.locator("#page")
        dialog = page.locator("dialog")

        def click(label: str) -> None:
            page.get_by_role("button", name=label, exact=True).first.click()

        def square(sq: str) -> None:
            page.locator(f'#board [aria-label^="{sq} "]').click()

        def pieces(fen: str) -> None:
            moves.write("fen " + fen + "\n")
            moves.flush()

        try:
            page.goto(address)
            click("Train")
            click("Puzzle collections")
            expect(library.locator("article")).to_have_count(3)
            expect(library.locator(".mini-board .piece")).to_have_count(9)
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
            if folder := os.environ.get("WEB_SCREENSHOTS"):
                page.screenshot(path=Path(folder) / "puzzles.png", full_page=True)
            click("New puzzle")
            dialog.get_by_label("Collection").fill("Promotions")
            start = "8/k1P5/2K5/8/8/8/8/8 w - - 0 1"
            dialog.get_by_label("FEN", exact=True).fill(start)
            dialog.get_by_label("Goal").select_option("Win")
            dialog.get_by_label("Solution").fill("c8=Q")
            click("Save")
            expect(dialog).to_contain_text("Invalid solution")
            dialog.get_by_label("Solution").fill("c8=R Ka6 Ra8#")
            click("Save")
            expect(library.locator("article")).to_have_count(1)
            library.get_by_label("Scheduled start").fill("2099-12-01T10:30")
            click("Schedule")
            expect(library).to_contain_text("2099")
            page.reload()
            click("Train")
            click("Start session")
            expect(panel).not_to_contain_text("Ra8")
            square("c7")
            square("c8")
            expect(panel).to_contain_text("Reply · Ka6")
            page.reload()
            click("Train")
            click("Resume session")
            expect(panel).to_contain_text("Reply · Ka6")
            square("c8")
            square("b8")
            expect(panel).to_contain_text("Try again")
            click("Back")
            click("Resume session")
            square("c8")
            square("a8")
            expect(panel).to_contain_text("0 / 1")
            click("Next")
            click("Physical board")
            pieces(start)
            expect(panel).to_contain_text("Play your move")
            pieces("2Q5/k7/2K5/8/8/8/8/8 b - - 0 1")
            click("Check move")
            expect(panel).to_contain_text("Try again")
            pieces(start)
            expect(panel).to_contain_text("Play your move")
            pieces("2R5/k7/2K5/8/8/8/8/8 b - - 0 1")
            click("Check move")
            expect(panel).to_contain_text("Reply · Ka6")
            pieces("2R5/8/k1K5/8/8/8/8/8 w - - 1 2")
            expect(panel).to_contain_text("Play your move")
            pieces("R7/8/k1K5/8/8/8/8/8 b - - 2 2")
            click("Check move")
            expect(panel).to_contain_text("Correct")
            expect(panel).to_contain_text("0 / 2")
            click("Next")
            click("On screen")
            square("c7")
            square("c8")
            square("c8")
            square("a8")
            expect(panel).to_contain_text("1 / 3")
            click("Back")
            expect(library.get_by_role("button", name="Resume session")).to_have_count(0)
            assert not errors, errors
        finally:
            page.close()


def practice(browser: Browser) -> None:
    with fixture(practice=True) as (address, moves):
        page = browser.new_page(locale="fr-FR", viewport={"width": 360, "height": 800})
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.on(
            "dialog",
            lambda dialog: dialog.accept("Léo") if dialog.type == "prompt" else dialog.accept(),
        )
        page.set_default_timeout(12000)
        panel = page.locator("#panel")

        def click(name: str) -> None:
            page.get_by_role("button", name=name, exact=True).first.click()

        try:
            page.goto(address)
            click("Parties")
            click("Importer")
            page.locator("textarea").fill(
                '[White "Alice"]\n[Black "Bob"]\n\n1. e4 {Mieux : d4 (+0.2).} *\n\n'
                '[White "Alice"]\n[Black "Bob"]\n\n1. f3 {Better: d4.} *'
            )
            page.locator("dialog button").first.click()
            expect(page.locator("article")).to_have_count(2)
            click("Entraînement")
            expect(page.locator("article")).to_have_count(1)
            click("Commencer")
            expect(panel).not_to_contain_text("d4")
            page.locator('[aria-label="e2 P"]').click()
            page.locator('[aria-label="e4  "]').click()
            expect(panel).to_contain_text("Réessayer")
            click("Voir la solution")
            expect(panel).to_contain_text("d4")
            expect(panel).to_contain_text("0 / 1")
            click("Suivant")
            expect(panel).not_to_contain_text("d4")
            click("Retour")
            click("Nouveau joueur")
            expect(page.locator("#page")).to_contain_text("À revoir 0")
            page.reload()
            click("Entraînement")
            expect(page.locator("#page select")).to_have_value("Léo")
            expect(page.locator("article")).to_have_count(1)
            page.locator("#page select").select_option("Player")
            expect(page.locator("#page")).to_contain_text("À revoir 1")
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
            if folder := os.environ.get("WEB_SCREENSHOTS"):
                page.screenshot(path=Path(folder) / "training.png", full_page=True)
            click("Revoir les erreurs")
            click("Échiquier physique")
            expect(panel).to_contain_text("Jouez votre coup")
            moves.write("d2d4\n")
            moves.flush()
            click("Vérifier le coup")
            expect(panel).to_contain_text("Correct")
            expect(panel).to_contain_text("1 / 2")
            click("Retour")
            expect(page.locator("article")).to_contain_text("Résolus")
            click("Jouer")
            expect(panel).to_contain_text("Reprendre")
            assert not errors, errors
        finally:
            page.close()


def game_analysis(browser: Browser) -> None:
    raw = (
        '[White "Alice"]\n[Black "Bob"]\n[Result "0-1"]\n\n'
        "1. f3 {First note} e5 (1... d5) 2. g4 $2 Qh4# 0-1"
    )
    for engine in (False, True):
        with fixture(variation=engine) as address:
            page = browser.new_page(
                locale="en-US" if engine else "fr-FR", viewport={"width": 390, "height": 844}
            )
            errors = []
            page.on("pageerror", lambda e: errors.append(str(e)))
            page.set_default_timeout(12000)
            panel = page.locator("#panel")

            def click(name: str) -> None:
                page.get_by_role("button", name=name, exact=True).first.click()

            try:
                page.goto(address)
                click("Games" if engine else "Parties")
                click("Import" if engine else "Importer")
                page.locator("textarea").fill(raw)
                page.locator("dialog button").first.click()
                click("Replay" if engine else "Rejouer")
                click("Analyse game" if engine else "Analyser la partie")
                if not engine:
                    expect(panel).to_contain_text("Analyse indisponible")
                    expect(panel.locator("canvas")).to_be_hidden()
                    click("▶")
                    expect(panel).to_contain_text("First note")
                    assert not errors, errors
                    continue
                chart = page.get_by_role("slider", name="Evaluation for White")
                expect(chart).to_be_visible()
                click("Cancel analysis")
                expect(panel).to_contain_text("Analysis stopped")
                click("Resume analysis")
                expect(panel).to_contain_text("Analysis complete", timeout=15000)
                expect(panel).to_contain_text("5 / 5")
                expect(panel).to_contain_text("Turning points")
                panel.locator(".turns button").first.click()
                expect(chart).to_have_attribute("aria-valuenow", "3")
                expect(page.locator('[aria-label="g4 P"]')).to_be_visible()
                assert page.evaluate("document.body.scrollWidth <= innerWidth")
                if folder := os.environ.get("WEB_SCREENSHOTS"):
                    expect(page.locator("#notice")).to_be_hidden()
                    page.screenshot(path=Path(folder) / "game-analysis.png", full_page=True)
                chart.click()
                expect(chart).to_have_attribute("aria-valuenow", "2")
                chart.press("ArrowLeft")
                expect(panel).to_contain_text("First note")
                chart.press("End")
                expect(chart).to_have_attribute("aria-valuetext", re.compile("Qh4#.*0-1"))
                with page.expect_download() as downloaded:
                    click("PGN")
                assert downloaded.value.path().read_text().strip() == raw
                click("Add to training")
                panel.get_by_role("button", name="Train", exact=True).click()
                expect(page.locator("article")).to_have_count(1)
                page.locator("article").get_by_role("button", name="Train", exact=True).click()
                # Before g4, after f3 e5.
                expect(page.locator('[aria-label="g2 P"]')).to_be_visible()
                expect(page.locator('[aria-label="f3 P"]')).to_be_visible()
                expect(page.locator('[aria-label="e5 p"]')).to_be_visible()
                click("Play")
                expect(panel).to_contain_text("Pause")
                expect(page.locator('[aria-label="f2 P"]')).to_be_visible()
                assert not errors, errors
            finally:
                page.close()


def personal_openings(browser: Browser) -> None:
    with fixture(variation=True) as address:
        page = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
        page.set_default_timeout(12000)
        page.on("dialog", lambda dialog: dialog.accept())
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.goto(address)
        panel = page.locator("#panel")
        box = panel.locator(".personal")

        def click(name: str) -> None:
            page.get_by_role("button", name=name, exact=True).click()

        def upload(folder: str, pgn: str) -> None:
            assert page.evaluate(
                """async ([folder,pgn]) => (await fetch('/api/v1/'+folder, {
                method:'POST', body:pgn, headers:{'X-Name':'study',
                Authorization:'Bearer '+sessionStorage.getItem('access')}
            })).ok""",
                [folder, pgn],
            )

        try:
            expect(panel.get_by_role("button", name="Pause")).to_be_visible()
            click("Explore variations")
            click("My games")
            expect(box).to_contain_text("Position · 0 / 0")
            expect(box).to_contain_text("No games")
            click("Return to game")
            expect(panel.get_by_role("button", name="Pause")).to_be_visible()
            upload(
                "games",
                '[White "Ada"]\n[Black "Bob"]\n[Result "1-0"]\n\n1. e4 e5 2. d4 exd4 1-0\n\n[White "Leo"]\n[Black "Ada"]\n\n1. e4 e5 2. Nf3 *',
            )
            upload(
                "repertoires",
                '[Event "King pawn"]\n[Orientation "white"]\n\n1. e4 e5 2. Nf3 (2. Bc4) *',
            )
            click("Games")
            click("Personal opening explorer")
            expect(box).to_contain_text("Position · 2 / 2")
            expect(box).to_contain_text("Small sample")
            e4 = box.get_by_role("row").filter(has_text="e4")
            expect(e4.locator("td").nth(1)).to_contain_text("+ 1 ?")
            expect(e4.locator("td").nth(2)).to_have_text("1 / 0 / 0")
            box.get_by_label("Repertoire").select_option(index=1)
            expect(box).to_contain_text("First departure · 2. d4 → Nf3, Bc4")
            box.get_by_label("Search by player").fill("ada")
            expect(box).to_contain_text("Position · 1 / 2")
            box.get_by_label("Side").select_option("black")
            expect(box.locator(".match")).to_contain_text("Leo – Ada")
            expect(box).not_to_contain_text("First departure")
            box.get_by_label("Side").select_option("white")
            e4.get_by_role("button").click()
            expect(box).to_contain_text("Wins / draws / losses · Black")
            expect(box.get_by_role("row").filter(has_text="e5")).to_contain_text("0 / 0 / 1")
            expect(box).to_contain_text("No games")
            box.locator(".match select").select_option("f1c4")
            box.get_by_role("button", name="Add to training").click()
            expect(page.locator("#notice")).to_contain_text("Changes saved")
            assert (
                page.evaluate("JSON.parse(localStorage['femto.practiceReviews'])[0].answer")
                == "f1c4"
            )
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
            if folder := os.environ.get("WEB_SCREENSHOTS"):
                page.screenshot(path=Path(folder) / "personal.png", full_page=True)
            box.get_by_role("button", name="2. d4", exact=True).click()
            expect(panel).to_contain_text("2 / 4")
            click("Train")
            expect(page.locator("#page")).to_contain_text("Ada · White · 2.")
            assert not errors, errors
        finally:
            page.close()


def variations(browser: Browser) -> None:
    with fixture(variation=True) as address:
        page = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
        page.set_default_timeout(12000)
        page.on("dialog", lambda dialog: dialog.accept())
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.goto(address)
        panel = page.locator("#panel")

        def button(name: str) -> Locator:
            return panel.get_by_role("button", name=name, exact=True)

        def square(name: str) -> None:
            page.locator(f'#board [aria-label^="{name} "]').click()

        def pgn() -> str:
            return page.evaluate("""async () => (await (await fetch('/api/v1/pgn', {
                headers:{Authorization: 'Bearer ' + sessionStorage.getItem('access')}
            })).json())""")

        try:
            expect(button("Pause")).to_be_visible()
            original = pgn()
            button("Explore variations").click()
            expect(panel).to_contain_text("Gaia")
            expect(panel).to_contain_text("Wins / draws / losses")
            button("Compare moves").click()
            table = panel.locator("table.comparison")
            expect(table).to_contain_text("Maia 1600")
            expect(table).to_contain_text("62.5%")
            expect(table).to_contain_text("50%")
            panel.get_by_label("Played games").select_option("band")
            expect(panel).to_contain_text("fixture · Elo 1600–1799 · Games 1")
            expect(table).to_contain_text("100%")
            expect(table).not_to_contain_text("Nf3")
            rating = panel.get_by_label("Maia Elo")
            rating.select_option("2600")
            expect(panel).to_contain_text("Elo 2500+ · No games")
            rating.select_option("1700")
            rating.select_option("1100")
            expect(panel).to_contain_text("Elo 1000–1199")
            expect(table).to_contain_text("37.5%")
            expect(table).to_contain_text("Nf3")
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
            if folder := os.environ.get("WEB_SCREENSHOTS"):
                page.screenshot(path=Path(folder) / "comparison.png", full_page=True)
            table.get_by_role("button", name="Nf3").click()
            expect(button("1. Nf3")).to_be_visible()
            button("Back").click()
            button("Compare moves").click()
            expect(table).to_have_count(0)
            panel.get_by_role("button", name="e4 1 / 0 / 0").click()
            square("e7")
            square("e5")
            expect(button("1… e5")).to_be_visible()
            button("Back").click()
            square("c7")
            square("c5")
            expect(button("1… c5")).to_be_visible()
            button("Back").click()
            expect(button("↳ 1… e5")).to_be_visible()
            expect(button("↳ 1… c5")).to_be_visible()
            expect(panel).to_contain_text("Gaia")
            button("Flip").click()
            button("Arrows").click()
            square("d7")
            square("d5")
            expect(page.locator("#board canvas")).to_have_count(1)
            assert page.evaluate("document.body.scrollWidth <= innerWidth")
            if folder := os.environ.get("WEB_SCREENSHOTS"):
                page.screenshot(path=Path(folder) / "variations.png", full_page=True)
            with page.expect_download() as image:
                button("PNG").click()
            assert image.value.path().read_bytes().startswith(b"\x89PNG")
            if folder := os.environ.get("WEB_SCREENSHOTS"):
                image.value.save_as(Path(folder) / "diagram.png")
            assert original == pgn()
            button("Return to game").click()
            expect(button("Pause")).to_be_visible()
            expect(page.locator('[aria-label="e2 P"]')).to_be_visible()
            assert original == pgn()
            button("Pause").click()
            expect(button("Resume")).to_be_visible()
            page.locator("#nav").get_by_role("button", name="Analyse").click()
            button("Explore variations").click()
            expect(panel).to_contain_text("Gaia")
            button("Return to game").click()
            expect(button("Resume")).to_be_visible()
            assert not errors, errors
        finally:
            page.close()


def diagrams(browser: Browser) -> None:
    """Edit a draft, check the board both ways and explicitly accept a new game."""
    for occupancy in (False, True):
        with fixture(occupancy=occupancy) as address:
            page = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
            page.set_default_timeout(12000)
            errors = []
            page.on("pageerror", lambda error: errors.append(str(error)))
            panel = page.locator("#panel")
            fen = page.get_by_placeholder("FEN")

            def button(name: str) -> Locator:
                return panel.get_by_role("button", name=name, exact=True)

            def square(name: str) -> Locator:
                return page.locator(f'#board [aria-label^="{name} "]')

            try:
                page.goto(address)
                page.locator("nav").get_by_role("button", name="Analyse").click()
                expect(fen).to_be_visible()
                start = fen.input_value()
                if occupancy:
                    expect(button("Physical board")).to_be_disabled()
                    expect(panel).to_contain_text("Occupancy only")
                else:
                    button("Physical board").click()
                    expect(fen).to_have_value(start.replace("KQkq", "-"))
                    button("Clear board").click()
                    expect(panel.locator(".palette .piece")).to_have_count(12)
                    square("e1").click()
                    button("Black k").click()
                    square("e8").click()
                    button("White P").click()
                    square("e2").click()
                    expect(fen).to_have_value("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1")
                    expect(panel.get_by_label("K", exact=True)).to_be_disabled()
                    assert page.evaluate("document.body.scrollWidth <= innerWidth")
                    if images := os.environ.get("WEB_SCREENSHOTS"):
                        page.screenshot(path=Path(images) / "editor.png", full_page=True)
                    # Invalid even though a syntactic FEN parser can read it.
                    fen.fill("4k3/8/8/8/8/8/4R3/4K3 w - - 0 1")
                    button("Import").click()
                    expect(panel.get_by_role("alert")).to_have_text("Invalid position")
                    expect(square("e2")).to_have_attribute("aria-label", "e2 P")
                    fen.fill("4k3/8/8/3pP3/8/8/8/4K3 w - - 0 2")
                    button("Import").click()
                    expect(square("d5")).to_have_attribute("aria-label", "d5 p")
                    panel.locator("summary").click()
                    panel.get_by_label("En passant").select_option("d6")
                    expect(fen).to_have_value(re.compile(" w - d6 0 2$"))
                    panel.get_by_label("Side").select_option("b")
                    expect(fen).to_have_value(re.compile(" b - - 0 2$"))
                    page.context.grant_permissions(["clipboard-read", "clipboard-write"])
                    button("Copy FEN").click()
                    expect(page.locator("#notice")).to_have_text("FEN copied")
                    assert page.evaluate("navigator.clipboard.readText()") == fen.input_value()
                    fen.fill(start)
                    button("Import").click()
                    expect(square("d2")).to_have_attribute("aria-label", "d2 P")
                expect(panel.locator("details")).not_to_have_attribute("open", "")
                square("e2").click()
                square("e4").click()
                expect(fen).to_have_value(re.compile(" b KQkq e3 0 1$"))
                button("Flip").click()
                expect(page.locator("#board > :first-child")).to_have_attribute(
                    "aria-label", "h1 R"
                )
                page.once("dialog", lambda prompt: prompt.accept())
                button("Guide placement").click()
                expect(button("Resume")).to_be_visible()
                expect(panel.locator(".placement")).to_contain_text("P e4")
                expect(panel.locator(".placement")).to_contain_text("× e2")
                expect(page.locator("#board .changed")).to_have_count(2)
                for sq in ["e2", "e4"]:
                    expect(square(sq)).to_have_class(re.compile("changed"))
                if images := os.environ.get("WEB_SCREENSHOTS"):
                    page.screenshot(path=Path(images) / f"guide-{occupancy}.png", full_page=True)
                page.once("dialog", lambda prompt: prompt.dismiss())
                with page.expect_event("dialog"):
                    button("Play from here").click()
                expect(fen).to_be_visible()
                expect(button("Resume")).to_be_visible()
                page.once("dialog", lambda prompt: prompt.accept())
                button("Play from here").click()
                expect(fen).to_be_hidden()
                expect(panel.locator(".corrections")).to_contain_text("e4")
                assert not errors, errors
            finally:
                page.close()


def updates(browser: Browser) -> None:
    """Use a signed local release, shared choices and an explicit device handoff."""
    with fixture(updates=True) as address:
        page = browser.new_page(locale="fr-FR", viewport={"width": 390, "height": 844})
        page.set_default_timeout(12000)
        dialog = page.locator("dialog")

        def button(name: str) -> Locator:
            return page.get_by_role("button", name=name, exact=True).first

        try:
            page.goto(address)
            button("Réglages").click()
            page.route("**/api/v1/action", lambda route: route.abort(), times=1)
            button("Mises à jour").click()
            expect(dialog).to_contain_text("Hors ligne")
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
    with fixture() as address:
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
            select("5+3").select_option("5+3")
            select("mistakes").select_option("mistakes")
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
            with fixture(personal=source) as address:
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
                    const r = await fetch('/api/v1/record', {
                        method:'POST', headers:{...headers,'X-Name':'puzzles.toml'}, body
                    });
                    const files = await (await fetch('/api/v1/personal', {
                        headers:{...headers,'X-Collection':'config'}
                    })).json();
                    return r.status === 409 && !files.includes('puzzles.toml');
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
            lichess_import(browser)
            repertoire(browser)
            statistics(browser)
            practice(browser)
            puzzle_sessions(browser)
            game_analysis(browser)
            variations(browser)
            personal_openings(browser)
            diagrams(browser)
            updates(browser)
            playing_profiles(browser)
            personal_transfer(browser)
            transfer(browser)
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
