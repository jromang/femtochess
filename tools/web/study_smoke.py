"""Exercise the study, training and position tools in Chromium."""

import os
import re
from pathlib import Path

from playwright.sync_api import Browser, Locator, Page, expect
from web_fixture import fixture


def repertoire(browser: Browser) -> None:
    with fixture() as address:
        page = browser.new_page(locale="fr-FR", viewport={"width": 390, "height": 850})
        page.set_default_timeout(12000)
        page.on(
            "dialog",
            lambda dialog: dialog.accept("Blancs") if dialog.type == "prompt" else dialog.accept(),
        )
        errors = []
        page.on("pageerror", lambda e, seen=errors: seen.append(str(e)))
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
            page.locator('[data-square="g1"][data-piece="N"]').click()
            page.locator('[data-square="f3"][data-piece=" "]').click()
            panel.locator("textarea").fill("Développer le cavalier")
            panel.locator("button").filter(has_text=re.compile("^◀$")).first.click()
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
            page.locator('[data-square="d2"][data-piece="P"]').click()
            page.locator('[data-square="d4"][data-piece=" "]').click()
            panel.locator("select").last.select_option("black")
            page.locator('[data-square="d7"][data-piece="p"]').click()
            page.locator('[data-square="d5"][data-piece=" "]').click()
            click("Enregistrer")
            expect(panel.get_by_role("button", name="Échiquier physique")).to_be_enabled()
            click("Échiquier physique")
            expect(page.locator("#notice")).to_have_text("Suivez les indications de l’échiquier")
            assert not errors, errors
        finally:
            page.close()


def statistics(browser: Browser) -> None:
    with fixture("progress") as address:
        page = browser.new_page(locale="fr-FR", viewport={"width": 360, "height": 810})
        errors = []
        page.on("pageerror", lambda e, seen=errors: seen.append(str(e)))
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
    with fixture("practice") as (address, moves):
        page = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
        page.set_default_timeout(12000)
        page.on("dialog", lambda d: d.accept("R") if d.type == "prompt" else d.accept())
        errors = []
        page.on("pageerror", lambda e, seen=errors: seen.append(str(e)))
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
    with fixture("practice") as (address, moves):
        page = browser.new_page(locale="fr-FR", viewport={"width": 360, "height": 800})
        errors = []
        page.on("pageerror", lambda e, seen=errors: seen.append(str(e)))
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
            page.locator('[data-square="e2"][data-piece="P"]').click()
            page.locator('[data-square="e4"][data-piece=" "]').click()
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
        with fixture("variation" if engine else None) as address:
            page = browser.new_page(
                locale="en-US" if engine else "fr-FR", viewport={"width": 390, "height": 844}
            )
            errors = []
            page.on("pageerror", lambda e, seen=errors: seen.append(str(e)))
            page.set_default_timeout(12000)
            panel = page.locator("#panel")

            def click(name: str, page: Page = page) -> None:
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
                    panel.locator("button").filter(has_text=re.compile("^▶$")).first.click()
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
                expect(page.locator('[data-square="g4"][data-piece="P"]')).to_be_visible()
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
                expect(page.locator('[data-square="g2"][data-piece="P"]')).to_be_visible()
                expect(page.locator('[data-square="f3"][data-piece="P"]')).to_be_visible()
                expect(page.locator('[data-square="e5"][data-piece="p"]')).to_be_visible()
                click("Play")
                expect(panel).to_contain_text("Pause")
                expect(page.locator('[data-square="f2"][data-piece="P"]')).to_be_visible()
                assert not errors, errors
            finally:
                page.close()


def personal_openings(browser: Browser) -> None:
    with fixture("variation") as address:
        page = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
        page.set_default_timeout(12000)
        page.on("dialog", lambda dialog: dialog.accept())
        errors = []
        page.on("pageerror", lambda e, seen=errors: seen.append(str(e)))
        page.goto(address)
        panel = page.locator("#panel")
        box = panel.locator(".personal")

        def click(name: str) -> None:
            page.get_by_role("button", name=name, exact=True).click()

        def upload(folder: str, pgn: str) -> None:
            assert page.evaluate(
                """async ([folder,pgn]) => (await fetch(`/api/v1/${folder}?as=import&name=study`, {
                method:'POST', body:pgn,
                headers:{Authorization:'Bearer '+sessionStorage.getItem('access')}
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
    with fixture("variation") as address:
        page = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
        page.set_default_timeout(12000)
        page.on("dialog", lambda dialog: dialog.accept())
        errors = []
        page.on("pageerror", lambda e, seen=errors: seen.append(str(e)))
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
            expect(page.locator('[data-square="e2"][data-piece="P"]')).to_be_visible()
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
        with fixture("occupancy" if occupancy else None) as address:
            page = browser.new_page(locale="en-US", viewport={"width": 390, "height": 844})
            page.set_default_timeout(12000)
            errors = []
            page.on("pageerror", lambda error, seen=errors: seen.append(str(error)))
            panel = page.locator("#panel")
            fen = page.get_by_placeholder("FEN")

            def button(name: str, panel: Locator = panel) -> Locator:
                return panel.get_by_role("button", name=name, exact=True)

            def square(name: str, page: Page = page) -> Locator:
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
                    panel.locator(".palette button").nth(6).click()
                    square("e8").click()
                    panel.locator(".palette button").nth(5).click()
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
                    expect(square("e2")).to_have_attribute("data-piece", "P")
                    fen.fill("4k3/8/8/3pP3/8/8/8/4K3 w - - 0 2")
                    button("Import").click()
                    expect(square("d5")).to_have_attribute("data-piece", "p")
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
                    expect(square("d2")).to_have_attribute("data-piece", "P")
                expect(panel.locator("details")).not_to_have_attribute("open", "")
                square("e2").click()
                square("e4").click()
                expect(fen).to_have_value(re.compile(" b KQkq e3 0 1$"))
                button("Flip").click()
                expect(page.locator("#board > :first-child")).to_have_attribute("data-piece", "R")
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
