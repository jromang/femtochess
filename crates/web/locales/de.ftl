### FemtoChess Web's texts in German, one line each. `node tools/web/locales.mjs` makes the
### page's modules from them, with those it takes from the device's own texts (crates/i18n).

## Words used on many views
previous-move = Voriger Zug
next-move = Nächster Zug
toggle-favourite = Favoritenstatus ändern
test-voice = Stimme testen
starting-position = Grundstellung
chessboard = Schachbrett
empty-square = Leeres Feld

back = Zurück
next = Weiter
edit = Bearbeiten
delete = Löschen
save = Speichern
save-a-copy = Kopie speichern
search = Suchen
select = Auswählen
import = Importieren
download = Herunterladen
preview = Vorschau
unavailable = Nicht verfügbar
this-browser = Dieser Browser
on-device = Am Gerät
changes-saved = Gespeichert
try-again = Erneut versuchen
invalid-request = Ungültige Datei oder Aktion
wins-draws-losses = Siege / Remis / Niederlagen
evaluation-for-white = Bewertung für Weiß
opening = Eröffnung
position = Stellung
side = Farbe
player = Spieler
game-over = Partie beendet
invalid-position = Ungültige Stellung
board-busy = Warten, bis das Brett frei ist
occupancy-only = Nur belegte Felder werden erkannt. Figuren und Farben prüfen.
physical-board = Schachbrett
board-disconnected = Brett getrennt
keyboard-use = Mit Tastatur spielen
keyboard-confirm = Züge hier eingeben und Züge auf dem Brett ignorieren?
keyboard-active = Tastatureingabe
keyboard-notation = Ihr Zug · Nf3 oder g1f3
keyboard-play = Zug spielen
keyboard-return = Zurück zum Brett
keyboard-handover = Die Stellung muss übereinstimmen. Auf dem Brett weiterspielen?
keyboard-mismatch = Figuren wie angezeigt aufstellen und erneut versuchen.
keyboard-illegal = Ungültiger Zug. SAN oder Koordinaten verwenden.
calibrate-certabo = Certabo lernt die Figuren. Stellen Sie die Grundstellung auf. Stellen Sie zusätzliche Damen, falls vorhanden, auf d3 und d6.
show-solution = Lösung zeigen
no-games = Keine Partien
random = Zufällig

## Navigation
confirm-on-device = Am Gerät bestätigen
local-engine = Lokale Engine
use-engine = Verwenden
refresh-connections = Verbindungen aktualisieren

games = Partien
analyse = Analyse
train = Training
vintage = Vintage
duel = Vintage-Turnier
duel-guest = Nur die Bedenkzeit zählt. Gäste verlieren beim Verlassen ihren Spielstand.
duel-points = Punkte
duel-openings = Bis zu drei Eröffnungen in englischer algebraischer Notation, eine pro Zeile. Leer lassen, um vom Diagramm aus zu spielen. Jede Eröffnung wird mit vertauschten Farben wiederholt. Der Vergleich nutzt die erste Zeile.
duel-clock = Nur die Bedenkzeit zählt. Beim Verlassen pausiert der Wettkampf. Der Spielstand bleibt für diesen Spieler in diesem Browser gespeichert.
duel-flag = Zeitüberschreitung
duel-resigns = Aufgabe
duel-limit = Remis am Zuglimit
vintage-failure = Ein Vintage-Programm konnte keinen legalen Zug berechnen. Kein Punkt vergeben.
duel-discard = Turnier und gespeicherte Partien löschen?
duel-changed = Ein anderer Tab hat dieses Turnier geändert. Bitte erneut öffnen.
results = Ergebnisse

## Pairing and the connection

connect = Verbinden
enter-pin = PIN aus Einstellungen › FemtoChess Web eingeben.
connected = Verbunden
access-ended = Das Brett kennt diesen Browser nicht mehr. Bitte neu verbinden.
reader-title = API-Schlüssel für Lesezugriff
reader-warning = Verwende ein vertrauenswürdiges lokales Netzwerk. HTTP ist unverschlüsselt. Jeder Schlüssel gilt, bis du ihn widerrufst oder FemtoChess Web ausschaltest.
reader-library = Gespeicherte Partien (PGN)
reader-progress = Spielfortschritt
reader-catalogue = Vintage-Katalog
reader-grant = Schlüssel erstellen
reader-revoke = Schlüssel widerrufen
reader-secret = Kopiere den Schlüssel in deine Anwendung. Er wird nur einmal angezeigt.
wrong-pin = PIN falsch oder abgelaufen
board-unreachable = Das Brett antwortet nicht
request-refused = Das Brett kann das jetzt nicht ausführen
no-answer = Das Brett ist beschäftigt. Bitte erneut versuchen.
page-outdated = Diese Seite passt nicht zum Brett. Bitte neu laden.
online-game = Nicht während einer Online-Partie
phone-in-use = Eine Handy-App benutzt das Brett
interrupted-game = Eine unterbrochene Partie wartet am Gerät auf Ihre Antwort
game-changed = Die Partie hat sich inzwischen geändert. Bitte erneut versuchen.
game-paused = Setzen Sie zuerst die Partie fort
game-in-progress = Beenden Sie zuerst die Partie
not-on-this-device = Dieses Gerät kann das nicht
choice-gone = Diese Auswahl gibt es nicht mehr. Öffnen Sie die Seite erneut.
missing-part = Eine Engine, eine Stimme oder ein Buch fehlt auf der Karte
transfer-interrupted = Die Übertragung wurde unterbrochen
no-card = Im Gerät ist keine Karte
card-failed = Die Karte kann nicht gelesen oder beschrieben werden

## The live game

live-game = Live-Partie
phase-waiting = Figuren aufstellen
phase-turn = Du bist am Zug
phase-thinking = Denkt nach
phase-move = Zug ausführen
pause = Pause
resume = Fortsetzen
take-back = Zurücknehmen
move-now = Sofort ziehen
switch-sides = Seite wechseln
flip = Drehen
clock = Uhr
scoresheet = Partieformular
spectator-link = Zuschauerlink
invite-player = Spieler einladen
invite-colour = Farbe des Gastes
invite-scope = Wer den Link hat, kann bis zum Ende der Einladung im lokalen Netzwerk diese Farbe spielen. Link nur privat teilen.
invite-link = Spielerlink
invite-wait = Warten auf das Brett
invite-stop = Einladung beenden
invite-confirm = Partie beenden und Spielerlink deaktivieren?
invite-ended = Diese Einladung ist abgelaufen.
broadcast-warning = Alle mit dem Link sehen Namen und Züge. Die Partie bleibt nach dem Stopp auf Lichess.
broadcast-delay = Verzögerung (Sekunden)
broadcast-scope = Bearbeiten von Lichess-Studien erlauben
broadcast-request = Übertragung anfordern
broadcast-starting = Übertragung wird erstellt…
broadcast-failed = Übertragung fehlgeschlagen. Prüfe das Gerät.
invalid-broadcast = Verwende 3 bis 80 Zeichen pro Name und eine Verzögerung von 0 bis 3600 Sekunden.
club = Vereinsübersicht
club-table = Brett
club-project = Projektion / OBS
club-add = Link hinzufügen
club-info = Nur zum Zuschauen. Je Brett einen Zuschauerlink hinzufügen. Mit Esc oder Tippen zurück.
club-invalid = Lokalen Zuschauerlink eingeben.
club-duplicate = Dieses Brett ist bereits gelistet.
club-limit = Vor dem Hinzufügen ein Brett entfernen.
replay = Nachspielen
replace-game = Aktuelle Partie ersetzen?

## A new game

opponent = Gegner
level = Stufe
module = Modul
auto = Auto
time-control = Bedenkzeit
tutor = Trainer
mistakes = Fehler
book = Buch
book-choice = Buchzug
book-weighted = Gewichtete Auswahl
book-highest = Höchstes Gewicht
book-minimum = Mindestanteil
book-moves = Letzter Buchzug (Weiß und Schwarz)
book-unlimited = Unbegrenzt
book-scope = Maia und historische Geräte spielen ihre eigenen Eröffnungen. Erfüllt kein Zug die Bedingungen, rechnet die Engine.
off = Aus
start = Start
duplicate = Duplizieren
save-on-device = Auf Gerät speichern
profiles = Profile
name-already-used = Name bereits vergeben
invalid-profile-name = Ungültiger Profilname (max. 24 Zeichen)
profiles-changed = Die Profile haben sich geändert. Öffnen Sie Neue Partie erneut.
too-many-profiles = Das Gerät kann keine weiteren Profile speichern

## The library of games

collection = Sammlung
tags = Schlagwörter
event = Turnier
date = Datum
place = Ort
round = Runde
main-line = Hauptvariante
files = Dateien
file-not-found = Diese Datei ist nicht mehr auf der Karte
file-too-large = Diese Datei ist leer oder zu groß
file-exists = Auf der Karte gibt es schon eine Datei mit diesem Namen
invalid-file-name = Dieser Dateiname ist auf der Karte nicht möglich
invalid-games = Eine Partie dieser Datei ist nicht lesbar
choose-a-file = Datei wählen oder Partie einfügen

## Lichess

destination = Ziel
lichess-link = Öffentlicher Link zu Partie, Studie oder Kapitel
lichess-link-invalid = Ungültiger Lichess-Link
lichess-private = Privat oder auf Lichess nicht verfügbar
lichess-too-long = Lichess-Importlimit überschritten
lichess-busy = Lichess ist ausgelastet. Bitte vor dem nächsten Versuch warten.
lichess-unreachable = Lichess nicht erreichbar
no-moves = Keine Züge
games-only = Nur Partien
not-a-repertoire = Als Repertoire ungeeignet. Versuchen Sie Partien.
chapter = Kapitel

## A replayed game and its analysis

end = Ende
play-from-here = Ab hier spielen
move-time = Zugzeit
guess-move = Nächsten Zug erraten
guess-notation = Zug · Nf3 oder g1f3
guess-other = Gültiger Zug. Gespielt wurde ein anderer.
guess-illegal = Ungültiger Zug in dieser Stellung.
guess-piece = Hand und Hirn · Figur nennen
mark-diagram = Markieren und teilen
lesson-title = Geteiltes Diagramm
lesson-share = Diagramm teilen
lesson-stop = Freigabe beenden
lesson-audience = Alle mit dem Zuschauerlink können diese Stellung und ihre Markierungen zwei Minuten lang sehen. Teile sie erneut, um sie zu aktualisieren.
lesson-shared = Diagramm geteilt.
lesson-stopped = Diagramm entfernt.
mark-example = Feld oder Pfeil · e4 oder e2e4
mark-toggle = Hinzufügen oder entfernen
analyse-game = Partie analysieren
cancel-analysis = Analyse abbrechen
resume-analysis = Analyse fortsetzen
analysis-stopped = Analyse angehalten
analysis-complete = Analyse abgeschlossen
analysing = Analyse läuft…
turning-points = Wendepunkte
alternative = Alternative
analysis-too-long = Analyse auf 512 Halbzüge begrenzt
no-analysis-engine = Die Analyse-Engine ist nicht auf der Karte
analysis-ended = Das Brett hat diese Analyse beendet
invalid-moves = Diese Züge lassen sich nicht nachspielen
add-to-training = Zum Training hinzufügen

## The position editor

setup = Aufstellung
live = Live
copy-fen = FEN kopieren
fen-copied = FEN kopiert
copy-fen-by-hand = Markierte FEN kopieren.
import-fen-first = Zuerst FEN importieren.
finish-editing = Zum Abschließen Spielen wählen.
clear-board = Brett leeren
photo-import = Diagramm importieren
photo-local = PNG oder JPEG bis 12 MiB. Das Foto bleibt im Browser.
photo-invalid = Wähle ein lesbares PNG- oder JPEG-Bild.
photo-size = Mindestens 96 Pixel je Seite, höchstens 24 Megapixel.
photo-frame = Ganzes Brett verwenden oder die vier Ecken ab oben links im Uhrzeigersinn markieren
photo-corners = Ecken und Reihenfolge prüfen.
photo-reset = Ecken zurücksetzen
photo-check = Feld bestätigen
photo-review = Figuren und Ausrichtung prüfen. Zugrecht und Rochaderechte im Editor einstellen.
photo-edit = Editor öffnen
en-passant = En passant
guide-placement = Aufstellung prüfen
pause-to-set-up = Partie für die Aufstellung pausieren?
board-matches = Aufstellung stimmt
explore-variations = Varianten erkunden
save-as-puzzle = Als Aufgabe speichern
analyse-on-device = Am Gerät analysieren

## Variations

pause-to-explore = Partie für die Variantenanalyse pausieren?
return-to-game = Zurück zur Partie
arrows = Pfeile
clear-arrows = Pfeile löschen
no-analysis-available = Keine Analyse verfügbar
variation-limit-reached = Variantenlimit erreicht
compare-moves = Züge vergleichen
compare-engines = Engines vergleichen
engine-sharing = Wähle gekoppelte Computer für diese Stellung und ihre Züge. Sie analysieren nacheinander.
engine-pair = Kopple in den Geräteeinstellungen einen weiteren Computer, um Engines zu vergleichen.
engine-arrow = Diese Variante auf dem Brett zeigen
engine-queued = In der Warteschlange
maia-elo = Maia-Elo
played-games = Gespielte Partien
all-ratings = Alle Spielstärken
same-elo-band = Gleicher Elo-Bereich
move = Zug
played = Gespielt
outside-the-selection = Außerhalb der Auswahl

## The player's own openings

my-games = Meine Partien
personal-opening-explorer = Meine Eröffnungen
opening-tree = Eröffnungsbaum
first-departure = Erste Abweichung
small-sample = Kleine Stichprobe
top-eight-moves = Acht häufigste Züge
index-limit-reached = Indexgrenze erreicht
skipped = Übersprungen
leave-exploration = Erkundung verlassen und Partie fortsetzen?
search-by-player = Nach Spieler suchen

## The repertoire editor

new-repertoire = Neues Repertoire
edit-repertoire = Repertoire bearbeiten
add-a-branch = Zug spielen, um eine Variante hinzuzufügen
make-main-line = Zur Hauptvariante machen
missing-replies = Fehlende Antworten
comment = Kommentar
discard-changes = Änderungen verwerfen?
update-repertoire = Dieses Repertoire aktualisieren?
delete-moves = Diesen Zug und seine Fortsetzungen löschen?
start-on-board = Training am Brett starten?
follow-the-board = Hinweisen am Brett folgen
repertoire-changed = Aktualisierung fehlgeschlagen. Neu laden oder Kopie speichern.
unsupported-start = Startstellung nicht unterstützt
repertoire-too-long = Repertoire zu lang für das Brett
invalid-comment = Ungültiger Kommentar
play-a-move-first = Zuerst einen Zug spielen
duplicate-variation = Doppelte Variante

## Training

new-player = Neuer Spieler
to-review = Wiederholen
solved = Gelöst
correct = Richtig
repeat-missed = Fehler wiederholen
training-empty = Partie mit Trainerkommentaren importieren oder Wendepunkte aus einer Analyse hinzufügen.
no-exercises = Keine Aufgaben
exercise-limit-reached = Aufgabenlimit erreicht
player-limit-reached = Spielerlimit erreicht
could-not-save-progress = Fortschritt konnte nicht gespeichert werden
on-screen = Auf dem Bildschirm
check-move = Zug prüfen
play-then-check = Zug ausführen, dann prüfen.
reply = Antwort
restore-board = Stellung vor dem Weiterspielen wiederherstellen.

## Puzzles

puzzles = Aufgaben
puzzle-collections = Aufgabensammlungen
my-puzzles = Meine Aufgaben
teacher-import = ROM des Novag Chess Teacher laden
teacher-not-found = Die gewählte Datei enthält das ROM des Chess Teacher nicht.
teacher-invalid = Die Aufgaben des Chess Teacher können nicht gelesen werden.
new-puzzle = Neue Aufgabe
goal = Ziel
find-the-move = Zug finden
win = Gewinnen
defend = Verteidigen
endgames = Endspiele
solution = Lösung
solution-help = Beide Seiten eingeben und mit dem eigenen Zug enden. Bis zu 21 Halbzüge.
invalid-solution = Ungültige Lösung
already-in-collection = Bereits in der Sammlung
delete-puzzle = Aufgabe löschen?
start-session = Einheit starten
resume-session = Einheit fortsetzen
replace-session = Gespeicherte Einheit ersetzen?
discard = Verwerfen
discard-session = Einheit verwerfen?
session-length = Anzahl der Aufgaben
scheduled-start = Geplanter Start
schedule = Planen
choose-future-time = Zeitpunkt in der Zukunft wählen

## Results

rated-games = Gewertete Partien
rating = Wertung
provisional = Vorläufig
failed = Fehlgeschlagen
streak = Serie
unknown-date = Datum unbekannt
assistance = Hilfen
assisted = Mit Hilfe
unassisted = Ohne Hilfe
unknown = Unbekannt
engine = Engine
unfinished = Unbeendet
errors-per-game = Markierte Fehler pro Partie
annotated-games = Kommentierte Partien

## The vintage collection
loading-programs = Schachcomputer werden geladen…
processor = Prozessor
rom-builtin = Integriert
rom-complete = Vollständiger ROM-Satz
rom-incomplete = Unvollständiger oder beschädigter ROM-Satz
rom-missing = Fehlender ROM-Satz

installed = Installiert
verify-item = Prüfen
item-unchecked = Ungeprüft
item-verified = Geprüft
item-repair = Reparatur im Update enthalten
item-unreadable = Datei nicht lesbar
favourites = Favoriten
share-cid = CID und Pfad an gateway.pinata.cloud senden?
rom-link-help = Für CID-Prüfung oder WebTorrent im HTTPS-Installer die ROM-ZIP herunterladen und hier öffnen.
rom-link-invalid = HTTPS-Link oder IPFS-Adresse eingeben
rom-direct = Link auf dem Gerät importieren
rom-direct-confirm = Dieses HTTPS-Archiv auf die SD-Karte laden und alle vollständigen Sätze installieren? Vorhandene Sätze bleiben erhalten.
download-failed = Diese Datei konnte nicht heruntergeladen werden

## Settings and updates

sound = Ton
speech-phone = Auf diesem Telefon
speech-enable = Züge ansagen
speech-loading = Stimme wird geladen…
speech-card = Stimme der SD-Karte verwenden
speech-index = Der Sprachindex ist unvollständig oder ungültig. Prüfe das Sprachpaket auf der SD-Karte.
speech-card-failed = Die SD-Stimme kann nicht abgespielt werden. Deaktiviere die Option für eine lokale Stimme.
speech-volume = Lautstärke
speech-preview = Beispiel anhören
speech-handover = Züge nur auf diesem Telefon ansagen
speech-local = Die Stimme bleibt in diesem Tab. Lass die Seite nach der Hörprobe sichtbar. Signaltöne bleiben am Brett. Bei Verbindungsverlust übernimmt es die Züge innerhalb von fünf Sekunden wieder.
speech-handover-failed = Die Zugansage konnte nicht übertragen werden. Das Brett behält seine Stimme.
speech-unavailable = Keine lokale deutsche Stimme. Verwenden Sie den Brettton.
speech-failed = Wiedergabe fehlgeschlagen. Aktivieren Sie die Ansagen erneut oder verwenden Sie den Brettton.
say-short = kurze Rochade
say-long = lange Rochade
say-takes = schlägt
say-mate = Schachmatt
say-check = Schach
essential = Wichtig
diagnostics = Diagnose
open-on-device = Am Gerät öffnen
confirm-restart = Bestätige den Neustart am Gerät.
update-refused = Prüfe die aktuelle Auswahl und versuche es erneut.

## Backup

backup = Sicherung
backup-contents = Partien, Repertoires, Profile, Schlagwörter und geänderte Kopfdaten.
include-in-zip = Im ZIP einschließen
device-settings-and-progress = Geräteeinstellungen und Fortschritt
personal-roms = Eigene ROMs
optional-files = Optionale Dateien außerhalb einer Partie auswählen.
zip-is-private = Dieses unverschlüsselte ZIP privat halten. Ein vertrauenswürdiges Netz verwenden.
download-zip = ZIP herunterladen
restore = Wiederherstellen
restored = Wiederhergestellt
not-restored = Nicht wiederhergestellt
new-files = Neue Dateien
identical = Identisch
conflicts = Konflikte
contents = Inhalt
restore-keeps = Vorhandene Dateien und lokale Änderungen bleiben erhalten.
invalid-backup = Diese ZIP-Datei ist keine FemtoChess-Sicherung
invalid-record = Diese Einstellungen oder Ergebnisse sind nicht lesbar
invalid-rom = Diese Chips gehören nicht zu diesem ROM

player-locked = Erst beenden
temporary-guest = Ohne Speichern
player-active = Aktiv
player-loading = Lädt…
local-players = Lokale Spieler
rename-player = Umbenennen
select-player = Wähle hier oder am Gerät einen Spieler.
guest-temporary = Partien und Fortschritte von Gästen werden nicht gespeichert.
player-changed = Der aktive Spieler hat gewechselt. Versuche es erneut.
invalid-player-name = Wähle einen anderen Namen mit höchstens 32 Zeichen.
visitor-no-library = Gäste haben keine gespeicherte Sammlung.
player-failed = Spieler konnte nicht geladen oder gespeichert werden.
