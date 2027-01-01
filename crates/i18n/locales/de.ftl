### FemtoChess's texts in German (de), translated from the English reference (en.ftl).
###
### Register: the formal "Sie" (imperatives with "Sie", "Ihr", "Ihre"); buttons, tabs and titles
### use the infinitive or a noun, as German interfaces do ("Abbrechen", "Stellung aufbauen").
### Quotation marks „…“; a no-break space U+00A0 between a number and its unit or "%".
### Terms: Partie (game), Zug (move), Bedenkzeit (clock as a time control), Uhr (the running
### clock), Eröffnungsbuch, Remis, Matt, Patt, Schach, Aufgabe, Rochade, en passant, Umwandlung
### (said aloud "b8, wird Dame");
### König, Dame, Turm, Läufer, Springer, Bauer; Tipp (hint); Einstellungen; Brett (the board, and
### the device as a whole, as "the board" in English); Engine; Stufe (a level); Wertung (a
### rating); WLAN (Wi-Fi); Handy (the phone); Karte (the SD card); Vintage (the old chess
### computers, "Vintage-Computer"); Lichess: Gewertet / Ungewertet, Bullet, Blitz, Rapid,
### Klassisch, Lichess-KI. A ROM set is a "ROM-Satz", a dump a "Dump".

## Startup

boot-tables = Endspieldatenbanken lesen
boot-engine = Engine starten
boot-openings = Eröffnungen laden
boot-roms = ROMs prüfen

## Words used on many screens

you = Sie
white = Weiß
black = Schwarz
random = Zufällig
start = Start
cancel = Abbrechen
panel-open = Bedienfeld
panel-local = Lokale Eingabe
panel-web = Web-Eingabe
panel-guided = Geführtes Spiel
panel-confirm = Kopie zurücksetzen?
panel-more = Mehr Tasten
panel-yes = Bestätigen
panel-reset = Zurücksetzen
panel-starting = Startet…
panel-failed = Nicht verfügbar
key-info = Info
key-level = Stufe
key-sound = Ton
key-go = Start
key-back = Zurück
key-forward = Vorwärts
key-restore = Laden
key-colour = Farbe
key-verify = Prüfen
key-easy = Leicht
key-mate = Matt
key-referee = Schiedsrichter
key-sound-info = Info / Ton
key-display = Anzeige
key-left = −
key-right = +
key-yes = Ja
key-no = Nein
key-best = Bester Zug
key-priority = Priorität
key-duo = Duo
key-book = Buch
key-moves = Züge
key-list = Liste
key-board = Brett
pair-tab = Duo
pair-game = Zwei Spieler
pair-detail = Beide Seiten am Brett spielen.
cast-off = Senden
cast-on = Live an
rom-import = ROM-Import
rom-fetch = Download auf die SD-Karte
rom-install = Programme installieren
rom-cancelled = Import abgebrochen
rom-invalid = Kein gültiger kompletter Satz
rom-large = Archivgrenzen überschritten
rom-failed = Download unterbrochen
rom-finished = Import abgeschlossen
rom-existing = bereits vorhanden
rom-hide = Ausblenden
close = Schließen
undo = Zug zurück
set-up = Aufbauen
try-again = Erneut versuchen
new-game = Neue Partie
accept = Annehmen
decline = Ablehnen
forget = Vergessen
never = Nie
# The setting just chosen, as a notice: "Bedenkzeit: 15+10".
setting-chosen = { $name }: { $value }
# "Stufe 3": a vintage program's level, Lichess AI's.
level = Stufe { $level }

## Home

# The way back to Home, among up to four buttons of a row: "Startseite" would crowd them.
home = Menü
# Home's card that opens New game.
play-card = Spielen
# Under Play: the set-up screen.
or-set-up = oder Figuren aufstellen
analyse = Analyse
online = Online
puzzles = Puzzles
openings = Eröffnung
openings-detail = Zum Lernen
# "Einstellungen" (213 px) does not fit the tile (191 px).
settings-tile = Optionen
# Under Settings.
settings-detail = WLAN, Ton…
# Analyse, without Gaia's file (its neural network) on the card; a tile's line has little room.
no-gaia = Gaia fehlt

## The recorded games of the card, replayed on the screen and on the board

games-title = Partien
games-detail = Nachspielen
games-played = Hier gespielt
games-files = PGN-Dateien
several-games = Mehrere Partien
unreadable-game = Nicht lesbar
more-games = Mehr anzeigen
no-games-played = Noch keine Partie auf der Karte gespeichert.
no-games-files = Kopieren Sie PGN-Dateien in den Ordner „games“ der Karte, um sie hier zu finden.
replay = Nachspielen
replay-cut = Der Rest der Partie ist nicht lesbar.
replay-set-up = Stellung aufbauen
replay-set-up-note = Das Nachspielen beginnt, sobald die Figuren stehen.
replay-play = Diesen Zug ausführen
replay-end = Ende der Partie
take-over = Ab hier weiterspielen
game-date = { $day }. { $month } { $year }

## The puzzles (Lichess's, from the card)

puzzles-missing = Fehlen
puzzle-theme = Thema
puzzle-any = Von allem etwas
puzzle-any-about = Alle Themen, wie sie kommen
puzzle-mates = Matts
puzzle-tactics = Taktik
puzzle-stages = Partiephasen
puzzle-level = Niveau
puzzle-easier = Leichter
puzzle-mine = Mein Niveau
puzzle-harder = Schwerer
puzzle-pieces = Figuren auf dem Brett
puzzle-pieces-any = Beliebig
puzzle-pieces-few = Höchstens 10
puzzle-none = Keines auf der Karte: Ändern Sie Thema, Niveau oder Figuren.
puzzle-set-up = Puzzle aufbauen
puzzle-another = Anderes
puzzle-white-played = Weiß zog
puzzle-black-played = Schwarz zog
puzzle-find = Finden Sie den besten Zug und spielen Sie ihn auf dem Brett.
puzzle-look = Sehen Sie sich diese Figur an.
puzzle-solution = Lösung
puzzle-wrong = Nicht dieser Zug
puzzle-wrong-text = Nehmen Sie ihn zurück.
puzzle-right = Richtig! Die Antwort
puzzle-solved = Gelöst
puzzle-over = Beendet
puzzle-rated = Wertung { $rating }
puzzle-streak = { $count } in Folge
puzzle-next = Weiter
theme-mate-in-1 = Matt in 1
theme-mate-in-1-about = Ein Zug genügt
theme-mate-in-2 = Matt in 2
theme-mate-in-2-about = Zwei Züge, was auch kommt
theme-mate-in-3 = Matt in 3
theme-mate-in-3-about = Drei Züge, was auch kommt
theme-mate-in-4 = Matt in 4
theme-mate-in-4-about = Vier Züge tief
theme-mate-in-5 = Matt in 5 oder mehr
theme-mate-in-5-about = Ein langes erzwungenes Matt
theme-back-rank-mate = Grundreihenmatt
theme-back-rank-mate-about = Der König sitzt hinten fest
theme-smothered-mate = Ersticktes Matt
theme-smothered-mate-about = Ein Springer setzt matt
theme-fork = Gabel
theme-fork-about = Eine Figur greift zwei an
theme-pin = Fesselung
theme-pin-about = Eine Figur darf nicht wegziehen
theme-skewer = Spieß
theme-skewer-about = Die bessere Figur steht vorn
theme-discovered-attack = Abzugsangriff
theme-discovered-attack-about = Eine Figur gibt die Linie frei
theme-double-check = Doppelschach
theme-double-check-about = Zwei Figuren geben Schach
theme-deflection = Ablenkung
theme-deflection-about = Locken Sie einen Verteidiger weg
theme-attraction = Hinlenkung
theme-attraction-about = Locken Sie eine Figur herbei
theme-sacrifice = Opfer
theme-sacrifice-about = Geben Sie Material für mehr
theme-hanging-piece = Hängende Figur
theme-hanging-piece-about = Eine ungedeckte Figur
theme-trapped-piece = Gefangene Figur
theme-trapped-piece-about = Eine Figur ohne Ausweg
theme-capturing-defender = Verteidiger schlagen
theme-capturing-defender-about = Beseitigen Sie die Deckung
theme-clearance = Räumung
theme-clearance-about = Machen Sie den Weg frei
theme-intermezzo = Zwischenzug
theme-intermezzo-about = Erst ein stärkerer Zug
theme-x-ray-attack = Röntgenangriff
theme-x-ray-attack-about = Angriff durch eine Figur hindurch
theme-advanced-pawn = Vorgerückter Bauer
theme-advanced-pawn-about = Ein Bauer kurz vor dem Ziel
theme-promotion = Umwandlung
theme-promotion-about = Ein Bauer wird zur Figur
theme-kingside-attack = Königsangriff
theme-kingside-attack-about = Gegen den rochierten König
theme-quiet-move = Stiller Zug
theme-quiet-move-about = Stark ohne Schach und Schlagen
theme-defensive-move = Verteidigungszug
theme-defensive-move-about = Der Zug, der hält
theme-zugzwang = Zugzwang
theme-zugzwang-about = Jeder Zug verschlechtert die Lage
theme-opening = Eröffnung
theme-opening-about = Die ersten Züge
theme-middlegame = Mittelspiel
theme-middlegame-about = Mit Damen und Figuren
theme-endgame = Endspiel
theme-endgame-about = Mit wenigen Figuren
theme-pawn-endgame = Bauernendspiel
theme-pawn-endgame-about = Nur Könige und Bauern
theme-knight-endgame = Springerendspiel
theme-knight-endgame-about = Springer und Bauern
theme-bishop-endgame = Läuferendspiel
theme-bishop-endgame-about = Läufer und Bauern
theme-rook-endgame = Turmendspiel
theme-rook-endgame-about = Türme und Bauern
theme-queen-endgame = Damenendspiel
theme-queen-endgame-about = Damen und Bauern

## The openings: a repertoire trained on the board, line by line

repertoire = Repertoire
repertoire-known =
    { $count ->
        [one] { $known } von { $count } Variante
       *[other] { $known } von { $count } Varianten
    }
repertoire-new = Neu
repertoire-books = Bücher
repertoire-no-files = Kopieren Sie PGN-Dateien in den Ordner „repertoires“ der Karte oder wählen Sie ein Eröffnungsbuch.
repertoire-no-line = Kein Zug für diese Seite.
repertoire-unreadable = Nicht lesbar: Wählen Sie ein anderes.
opening-side = Sie spielen
opening-moves = Ihre Züge
opening-from-memory = Auswendig
opening-show = Zeigen
opening-set-up = Figuren aufstellen
opening-next-set-up = Nächste Variante
opening-from-start = Die Variante beginnt mit dem ersten Zug.
opening-back-reply = Zurück zu Zug { $number }: eine andere Antwort.
opening-back-move = Zurück zu Zug { $number }: ein anderer Zug von Ihnen.
opening-your-move = Sie sind am Zug
opening-other = Diesmal nicht dieser: ein anderer Zug.
opening-wrong = Nicht im Repertoire
opening-leave = Variante verlassen
opening-done = Variante beendet
opening-missed = { $count } verfehlt
opening-again = Diese Variante kommt wieder.
opening-play-on = Weiterspielen
opening-next = Nächste

## The set-up screen (no game in progress), and a game a power cut interrupted

set-up-title = Figuren aufstellen
set-up-hint =
    Grundstellung: Sie spielen Weiß.
    Umgedreht: Sie spielen Schwarz.
board-disconnected = Brett getrennt
# The set-up screen while the link to the board is lost.
board-lost-set-up =
    Brett getrennt.
    Schließen Sie es zum Spielen an.
interrupted-title = Unterbrochene Partie
# In a narrow column beside the board: no long words.
interrupted-hint = Bauen Sie die Stellung auf und spielen Sie weiter, oder:
resume = Fortsetzen
# $move: the move's number; $side: white or black, the player's side.
interrupted-detail =
    Zug { $move } · Sie spielen { $side ->
        [white] Weiß
       *[black] Schwarz
    }
# The button that opens the position setup.
set-up-a-position-button = Stellung aufbauen

## New game

new-game-title = Neue Partie
human-like = Menschlich
strong = Stark
vintage = Vintage
elo = Elo
# Under Maia's Elo: the player's own rating.
you-rated = Sie: { $elo }
gaia-about = Die Engine von Jean-François Romang und David Rabel, mit voller Stärke
# A machine whose ROM is not on the card, in place of its description.
rom-missing = Das ROM fehlt auf der Karte: Ihres mit dem FemtoChess-Installer hinzufügen
# A vintage program's level: "Stufe 3 · 20 s pro Zug".
vintage-module = Modul · { $name }
vintage-no-module = Kein Modul
vintage-level = Stufe { $level } · { $pace }
# How long a vintage program's level thinks, on the original machine.
vintage-pace-seconds-a-move = { $seconds } s pro Zug
vintage-pace-minutes-a-move = { $minutes } min pro Zug
vintage-pace-minutes-a-game = { $minutes } min pro Partie
vintage-pace-moves-in-hours =
    { $moves ->
        [one] { $moves } Zug
       *[other] { $moves } Züge
    } in { $hours } h
vintage-pace-moves-in-minutes =
    { $moves ->
        [one] { $moves } Zug
       *[other] { $moves } Züge
    } in { $minutes } min

## The clock screen

clock = Bedenkzeit
# New game's tile for a time a move: "Zugzeit", then "10 s".
per-move = Zugzeit
depth = Tiefe
nodes = Knoten
# Under a time a move's tile: "10 s", then "pro Zug".
a-move = pro Zug
# Under a depth's and a nodes' tiles.
depth-unit = Tiefe
nodes-unit = Knoten
# The modes' tabs, short.
clock-mode-game = Partie
clock-mode-tournament = Turnier
clock-mode-move = Zug
clock-mode-depth = Tiefe
clock-mode-nodes = Knoten
# A clock by depth or nodes, in a line: "Maia 1500 · Tiefe 12", "Maia 1500 · 5000 Knoten".
cadence-depth = Tiefe { $depth }
cadence-nodes = { $nodes } Knoten

## The player's own time controls

custom = Eigene
custom-clock = Eigene Bedenkzeit
field-minutes = Minuten
field-increment = Zugabe
field-moves = Züge
field-then = Dann
unit-minutes = Min
unit-seconds = s
custom-exactly = Genau
custom-on-average = Im Schnitt
custom-game = Je { $minutes } Min, dazu { $increment } s pro Zug
custom-sudden = Je { $minutes } Min für die ganze Partie
custom-tournament = { $moves } Züge in { $minutes } Min, dann { $then } Min
custom-tournament-increment = { $moves } Züge in { $minutes } Min, dann { $then } Min, dazu { $increment } s pro Zug
custom-exact = { $seconds } s pro Zug, nie mehr
custom-average = Etwa { $seconds } s pro Zug: mehr, wenn es schwer ist, sonst weniger
custom-depth = Der Gegner rechnet { $depth } Halbzüge voraus, ohne Uhr
custom-nodes = Der Gegner prüft { $nodes } Stellungen pro Zug, ohne Uhr
custom-use = { $clock } wählen

## The vintage machines' picker

recent = Zuletzt
strength = Stärke
maker = Hersteller
# The Strength tab: "um 1900 Elo".
near = um
by-year = nach Jahr
# The Maker tab's group of the makers of a single program, and of the programs without one.
other-makers = Andere
# At the end of the Maker tab: the brands name groups of machines, no more.
not-affiliated = Namen und Marken gehören ihren Inhabern; FemtoChess steht in keiner Verbindung zu ihnen.
# The Recent tab before any machine was chosen.
no-recent = Hier erscheinen die Computer, die Sie wählen; mit einem Stern bleibt einer hier.
# A program's version the picker offers first: the strongest, then the newest.
recommended = empfohlen
# The picker's title line: the programs it offers.
on-card = { $count } auf der Karte
# A maker's line: "41 Programme · 22 auf der Karte".
maker-programs =
    { $count ->
        [one] { $count } Programm
       *[other] { $count } Programme
    }
maker-programs-on-card =
    { $count ->
        [0] keins auf der Karte
       *[other] { $count } auf der Karte
    }
# The heading of a maker's programs without their ROM: "Nicht auf der Karte · 19".
not-on-card = Nicht auf der Karte · { $count }

## The set-up screen: the link to the e-board

link-waiting-on-device = Warte auf das Brett am USB-A-Anschluss…
link-waiting-on-device-or-bluetooth = Warte auf das Brett am USB-A-Anschluss oder über Bluetooth…
# $port: a serial port of the PC, "/dev/ttyACM0".
link-waiting-on = Warte auf das Brett an { $port }…
# $name: what the board calls itself.
link-connected = Brett: { $name }
link-lost = Brett getrennt: { $why }
link-unplugged = Brett getrennt
link-unanswered = Das Brett antwortet noch nicht
link-not-supported = Dieses Brett wird noch nicht unterstützt

## The game

# Under the player's name, on their turn: "Sie", then "am Zug".
to-move = am Zug
you-play-white = Sie spielen Weiß
you-play-black = Sie spielen Schwarz
# The last move's caption: "Sie haben gezogen · Zug 12".
you-played = Sie haben gezogen · Zug { $move }
# $who: the opponent's name, "Maia 1500". The short past "zog" keeps long names on the line.
played = { $who } zog · Zug { $move }
thinking = { $who } denkt nach…
engine-lost = { $who } antwortet nicht…
engine-taking-up = { $who } geht die Partie durch…
engine-other-game = { $who } kann nicht weiter
note-taken-back =
    { $count ->
        [one] Ein Zug zurückgenommen
       *[other] { $count } Züge zurückgenommen
    }
note-other-move-accepted = Ihr Zug für die Engine gilt
note-board-fixed = Brett in Ordnung
note-board-back = Brett verbunden
note-game-resumed = Partie fortgesetzt
# The link to the board is lost: in a local game, the clock waits for it.
board-lost = Brett getrennt: Die Uhr wartet
# The link to the board is lost in an online game: the server's clock runs.
board-lost-online = Brett getrennt: Ihre Uhr läuft
# How a game ended, then its outcome: "Matt · Sie gewinnen".
game-end-checkmate = Matt
game-end-stalemate = Patt
game-end-insufficient-material = Zu wenig Material
game-end-timeout = Zeit abgelaufen
game-end-resignation = Aufgabe
game-end-abandoned = Partie verlassen
game-end-draw = Remis
game-end-aborted = Partie abgebrochen
outcome-draw = Remis
outcome-you-win = Sie gewinnen
outcome-you-lose = Sie verlieren
# The opponent's move, for the player to make on the board.
plays = { $who } zieht
clocks-paused = Uhren pausiert
undo-my-move = Meinen Zug zurücknehmen
# The board does not show the position: the pieces to put back or take away.
fix-the-board = Brett korrigieren
# A verb, then the piece and its square in their own column: "Setzen" "♞e4".
put = Setzen
# A verb, then the square in its own column: "Entfernen" "e4".
clear = Entfernen
fix-the-board-hint = Oder bauen Sie eine frühere Stellung auf, um Züge zurückzunehmen.

## The engine's move said in words: "Knight f6", "d takes e5", "Castles kingside"

piece-pawn = Bauer
piece-knight = Springer
piece-bishop = Läufer
piece-rook = Turm
piece-queen = Dame
piece-king = König
spoken-castles-kingside = Kurze Rochade
spoken-castles-queenside = Lange Rochade
# $file: the pawn's file, "d"; $square: "e5".
spoken-pawn-takes = { $file } schlägt { $square }
# $piece: the piece's name, as above.
spoken-piece-takes = { $piece } schlägt { $square }
spoken-piece-moves = { $piece } { $square }
# After the move: $piece is queen, rook, bishop or knight. "b8, wird Turm", as German players
# say a promotion aloud; short for the narrow column beside the board.
spoken-promotes =
    , wird { $piece ->
        [queen] Dame
        [rook] Turm
        [bishop] Läufer
       *[knight] Springer
    }
spoken-check = , Schach
spoken-checkmate = , Matt

## Position setup

set-up-position = Stellung aufbauen
to-move-label = Am Zug
castling = Rochade
flip = Brett drehen
# Two lines at most under the small board.
setup-hint = Figuren aufs Brett stellen.
position-empty-board = Das Brett ist leer
position-missing-king = Ein König fehlt
position-too-many-kings = Zu viele Könige
position-pawns-on-backrank = Ein Bauer auf Reihe 1 oder 8
position-opposite-check = Wer nicht zieht, steht im Schach
position-impossible-check = Dieses Schach ist unmöglich
position-too-much-material = Zu viele Figuren
position-illegal = Diese Stellung ist ungültig

## The game's other actions

move-now = Jetzt ziehen
switch-sides = Seiten tauschen
takes-white = { $who } nimmt Weiß
takes-black = { $who } nimmt Schwarz
switch-back = Zurücktauschen
now-white = Sie haben jetzt Weiß
now-black = Sie haben jetzt Schwarz
set-up-detail = Wie auf dem Brett
sides-switched-white = Der Spieler übernimmt ab hier Weiß.
sides-switched-black = Der Spieler übernimmt ab hier Schwarz.

## A phone app on the board

phone-app = Handy-App
phone-app-connected = Verbunden
# Then the move the app shows on the board's lights: "e2", "→ e4".
app-asks = Die App will
phone-hint = Spielen Sie auf dem Brett: Die App folgt.
phone-lights = Die LEDs des Bretts, hier angezeigt.

## Gaia watching, and the hint

hint = Tipp
# "Tipp: ♘f3".
hint-move = Tipp: { $move }
analysis = Analyse
# Back to a game against the engine, from a mode where Gaia watches.
play = Spielen
mode = Modus
best-move = Gaias bester Zug
white-to-move = Weiß am Zug
black-to-move = Schwarz am Zug
# Gaia's search, after its name: "Gaia · Tiefe 22".
depth-value = Tiefe { $depth }
thinking-short = denkt nach…
lichess-cloud = Lichess-Cloud
# The opening tree's section: "Spieler 1400–1599 · 12 345 Partien".
players = Spieler
games =
    { $count ->
        [one] { $count } Partie
       *[other] { $count } Partien
    }
# A move's share of the games: "38 %", with a no-break space.
percent = { $percent } %

## Lichess

signed-in = Angemeldet
signed-in-as = Angemeldet als { $user }
scan = Mit dem Handy scannen
scan-hint = Dann bei Lichess „Autorisieren“ tippen. Im selben WLAN wie das Brett.
checking = Verbindung zu Lichess…
not-signed-in = Nicht angemeldet
sign-in = Anmelden
sign-out = Abmelden
cannot-sign-in = Anmeldung fehlgeschlagen
ready-online = Dieses Brett kann auf Lichess spielen.
# The board's sign-in page, for a computer. One line with an address as long as
# 192.168.100.200:8645/K7QX2M.
or-open = PC: { $address }
lichess-denied = Der Zugriff wurde auf Lichess verweigert.
lichess-no-network = Das Brett ist mit keinem Netzwerk verbunden.
lichess-unreachable = Lichess ist nicht erreichbar.
lichess-limited = Zu viele Anfragen an Lichess. Erneut versuchen in { $minutes } min.
lichess-unexpected = Unerwartete Antwort von Lichess.
lichess-expired = Die Anmeldung ist nicht mehr gültig.
lichess-no-page = Die Anmeldeseite ließ sich nicht öffnen: { $detail }
lichess-not-kept = Die Anmeldung ließ sich nicht speichern: { $detail }
# $detail: Lichess's own words, in English.
lichess-refused = Lichess: { $detail }
lichess-ai = Lichess-KI
lichess-ai-level = Lichess-KI Stufe { $level }
# The AI on the game screens, where room is short.
ai-level = KI-Stufe { $level }
casual = Ungewertet
rated = Gewertet
no-engine-help = Keine Engine-Hilfe, während Sie online spielen.
looking = Suche nach einem Gegner
starting = Partie wird gestartet
anonymous = Anonym
offer-draw = Remis anbieten
accept-draw = Remis annehmen
draw-offered = Ihr Gegner bietet Remis an
opponent-gone = Ihr Gegner hat die Partie verlassen
resign = Aufgeben
confirm-resign = Aufgeben?
confirm-resign-hint = Zum Aufgeben erneut tippen
abort = Abbrechen
# Shares a row with "Remis anbieten" and "Aufgeben": "Sieg beanspruchen" would not fit.
claim-victory = Sieg fordern
claim-hint = Gegner ist weg: Sieg fordern möglich
reconnecting = Verbindung verloren, neuer Versuch…
challenge = Herausforderung
random-colours = Zufällige Farben
# The player's clock, while they make the opponent's move: "Ihre Uhr: 8:05".
your-clock = Ihre Uhr: { $clock }
# Lichess's names for a clock's speed. "Schnellschach" is too wide for the clock tiles: Rapid,
# which German players use too.
speed-ultra-bullet = UltraBullet
speed-bullet = Bullet
speed-blitz = Blitz
speed-rapid = Rapid
speed-classical = Klassisch

## Settings

playing-profiles = Spielprofile
playing-profile = Profil
profile-save = Als neues Profil speichern
profile-missing = Nicht verfügbar
profile-failed = Speichern auf Karte fehlgeschlagen
profile-edit = Einstellungen ändern
profile-rename = Umbenennen
profile-copy = Duplizieren
profile-use = Profil verwenden
profile-keep = Speichern
profile-engine = Gegner
profile-module = Modul
profile-auto = Automatisch
profile-colour = Farbe
profile-taken = Name schon vergeben
profile-space = Leertaste
profile-erase = Löschen
profile-letters = ABC
profile-digits = 123
profile-shift = Umsch.
settings = Einstellungen
maias-time = Maias Bedenkzeit
human-time = Wie ein Mensch, nach der Uhr
instant = Sofort
vintage-time = Vintage-Computer
vintage-live = Immer an, denkt in Ihrer Zeit mit
vintage-real = Echtzeit, in Ihrer Zeit aus
vintage-fast = So schnell wie möglich
your-rating = Ihre Wertung
# The player's rating from Lichess: "Lichess Rapid 1720".
rating-lichess =
    Lichess { $pool ->
        [bullet] Bullet
        [blitz] Blitz
        [classical] Klassisch
       *[rapid] Rapid
    } { $elo }
rating-maia = Maias Spielstärke
rating-from-lichess =
    Ihre Lichess-Wertung: { $pool ->
        [bullet] Bullet
        [blitz] Blitz
        [classical] Klassisch
       *[rapid] Rapid
    }
rating-settling =
    { $games ->
        [one] 1 Partie
       *[other] { $games } Partien
    } · noch unsicher
rating-games = Aus Ihren Partien: { $games }
rating-beside = Aus Ihren Partien: { $elo }
rating-set = Von Hand festgelegt
rating-none = Nach einer Partie gegen Maia
rating-start-over = Zurücksetzen
rating-sure = Löschen?
rating-from = Woher sie kommt
rating-automatic = Automatisch
rating-by-hand = Von Hand
maia-as-set = Fest
maia-follows = Folgt mir
your-level = Ihr Niveau
result-won = gewonnen
result-drawn = remis
result-lost = verloren
not-counted =
    Zählt nicht: { $why ->
        [guest] Gast
        [hint] Tipp
        [takeback] Rücknahme
        [sides] Seitentausch
        [now] Sofortzug
        [position] Stellung
       *[short] zu kurz
    }
guest = Gast
guest-plays = Ein Gast spielt
guest-detail = Zählt nicht für Sie
who-played = Wer hat gespielt?
who-played-detail = Partien von Gästen zählen nicht
who-me = Ich
who-guest = Ein Gast
# A choice kept that the device cannot use now: "Study PC · Kein WLAN auf diesem Gerät".
kept-unused = { $choice } · { $why }

## Settings › Language

language = Sprache
language-in-use = Aktiv
language-name-en = Englisch
language-name-fr = Französisch
language-name-de = Deutsch
language-name-nl = Niederländisch
language-name-es = Spanisch
language-name-it = Italienisch

## Settings › Mode (PicoChess's modes)

mode-normal = Normal
mode-pgn-replay = PGN-Wiedergabe
mode-analysis = Analyse
mode-kibitz = Kiebitz
mode-observe = Beobachten
mode-ponder = Ponder
mode-training = Training
mode-remote = Remote
mode-brain = Brain
# A mode that does not exist yet.
mode-unavailable = { $mode }: noch nicht verfügbar
# A mode that needs Gaia, without Gaia's file (its neural network) on the card.
mode-needs-gaia = { $mode }: Gaia fehlt auf der Karte

## Settings › Tutor, the tutor's screen, its news and its comments in the saved game (PicoChess's
## tutor: the player's mistakes caught as they are played, marked ?? ? ?! !! ! !? as chess books do)

# The settings' row, and its page.
tutor = Tutor
# The tutor's levels, on the row and on the page.
tutor-level-off = Aus
tutor-level-mistakes = Ihre Fehler
tutor-level-players = Fehler und Spieler
# On the page, under each level but the one in use: what it does.
tutor-about-off = Nichts gesagt, nichts notiert
tutor-about-mistakes = ? und ?? halten die Partie an
tutor-about-players = Und was Spieler Ihrer Stärke ziehen
# On the page, under the level in use.
tutor-in-use = Aktiv
# On the row, after the level, when the tutor lacks an engine.
tutor-row-no-gaia = braucht Gaia
tutor-row-no-room = zu wenig Speicher
tutor-row-tree-only = nur Eröffnungen
# The same, once in a game's news.
tutor-notice-no-gaia = Tutor: kein Urteil ohne Gaia
tutor-notice-no-room = Tutor: zu wenig Speicher
tutor-notice-tree-only = Tutor: Spielerzüge nur in der Eröffnung
# The marks' names: on the tutor's screen after the mark ("?? Patzer"); in the game's news.
tutor-blunder = Patzer
tutor-mistake = Fehler
tutor-dubious = Zweifelhafter Zug
# Why the move is bad, under it on the tutor's screen.
tutor-allows-mate = lässt Matt zu
tutor-misses-mate = verpasst ein Matt
tutor-loses-queen = verliert die Dame
tutor-loses-rook = verliert einen Turm
tutor-loses-exchange = verliert die Qualität
tutor-loses-piece = verliert eine Figur
tutor-loses-pawn = verliert einen Bauern
tutor-loses-advantage = verspielt Ihren Vorteil
tutor-better-move = es gab einen besseren Zug
# The opponent's answer to fear, or the better move, in figurines.
tutor-threat = Drohung { $move }
tutor-better = Besser { $move }
# What players of the player's rating play: "6 % der Spieler mit 1500 ziehen so".
tutor-players-share = { $percent } der Spieler mit { $rating } ziehen so
# The tutor's screen's buttons: the move taken back, or left as it is.
tutor-take-back = Zug zurück
tutor-keep = Behalten
# In the saved game's comments, after the evaluation: "Besser: Bb5 (+0.4)".
tutor-pgn-better = Besser: { $move } ({ $eval })

## Settings › Sound and voice

sound-and-voice = Töne und Stimme
sounds = Töne
sounds-off = Aus
voice-off = Aus
voice = Stimme
voice-in-use = Aktiv
no-voices = Keine dieser Sprache auf der Karte
moves-said = Züge ansagen
# The sounds: none, the essential ones, all.
essential = Wichtige
all = Alle
man = Mann
woman = Frau
# Whose moves the voice says: the opponent's, or both sides'.
opponents = Gegner
both-sides = Beide
try-voice = Anhören
no-voice = keine Stimme

## Settings › Opening book

opening-book = Eröffnungsbuch
no-book = Kein Buch
not-for-maia = nicht für Maia
no-books-on-card = Keine auf der Karte

## Settings › Computer engine

computer-engine = Engine am Computer
board-only = Nur dieses Brett
in-use = Aktiv
in-use-not-found = Aktiv · derzeit nicht gefunden
paired = Gekoppelt
tap-to-pair = Zum Koppeln tippen
tap-to-pair-again = Zum erneuten Koppeln tippen
pairing = Wird gekoppelt…
search-again = Erneut suchen
no-computer = femtochess-bridge am PC starten
# The pairing's code, as the computer shows it too: "Code 123 456".
pairing-code = Code { $code }
accept-on = Auf { $computer } annehmen
tap-to-cancel = Zum Abbrechen tippen
not-paired = Nicht gekoppelt: { $why }
pairing-cancelled = abgebrochen
pairing-not-in-time = nicht rechtzeitig
pairing-refused = am PC abgelehnt
pairing-busy = PC ist beschäftigt
pairing-not-found = nicht im Netz
pairing-no-answer = keine Antwort
pairing-not-a-bridge = falsche Antwort
pairing-old-bridge = femtochess-bridge aktualisieren
pairing-old-board = FemtoChess aktualisieren
pairing-not-kept = Speichern fehlgeschlagen

## Settings › Wi-Fi

wifi = WLAN
checking-wifi = Suche nach Ihrem Netzwerk…
not-set-up = Nicht eingerichtet
no-network-in-range = Kein Netzwerk in Reichweite
setting-up = Wird eingerichtet…
# After the network's name: "Zuhause · verbunden".
on-it = verbunden
connecting = Wird verbunden…
offline = Offline
wifi-connected = Verbunden
none-in-range = Keines Ihrer Netzwerke ist in Reichweite.
wifi-why = Richten Sie das WLAN mit Ihrem Handy ein, um danach ohne Handy auf Lichess zu spielen.
set-up-a-network = Netzwerk einrichten
another-network = Anderes Netzwerk
# "Es": the phone ("das Handy") of the line above.
scan-wifi-hint = Es verbindet sich mit dem Brett, dann öffnet sich eine Seite zur Wahl Ihres Netzwerks.
on-your-phone = Auf Ihrem Handy
choose-on-phone = Wählen Sie auf der Seite Ihr Netzwerk und geben Sie sein Passwort ein.
try-again-on-phone = Versuchen Sie es auf Ihrem Handy erneut.
wrong-password = falsches Passwort
not-in-range = nicht in Reichweite
no-address = keine Adresse vom Netzwerk
# A network that failed: "Zuhause: falsches Passwort".
wifi-failed = { $ssid }: { $why }
connecting-to = Verbindung mit „{ $ssid }“…
could-not-join = Verbindung mit „{ $ssid }“ fehlgeschlagen: { $why }.
# The board's own network, under the QR code.
own-network = { $network } · Passwort { $password }
# For a phone whose page did not open by itself.
page-address = Keine Seite? Öffnen Sie { $address }

## Settings › FemtoChess Web

web-enable = Aktivieren
web-allow = Zulassen
web-forget-network = WLAN vergessen? Die Webverbindung kann abbrechen.
web-sign-out = Dieses Lichess-Konto abmelden?
web-forget-engine = Kopplung mit diesem Computer löschen?
web-switch-engine = Diese Engine im nächsten Spiel verwenden?
web-disable = Deaktivieren
web-disable-pin = PIN ausschalten
web-stop = Web stoppen
web-pin-required = PIN erforderlich
web-require-pin = PIN verlangen
web-no-pin = PIN aus
web-pin-warning = Bei aktivem Webzugang kann jeder im Netzwerk FemtoChess steuern und auf Ihre Daten zugreifen.
web-pin-not-saved = Die PIN-Einstellung konnte nicht gespeichert werden.
web-trusted = Nur im vertrauten lokalen Netz
web-paired = Verbunden
web-restart = Zum Koppeln neu starten

## Settings › Date and time, the time zones, the time set by hand, the clock at rest

date-and-time = Datum und Uhrzeit
time-zone = Zeitzone
time = Uhrzeit
format-label = Format
screen-off = Bildschirm ausschalten
clock-at-rest = Uhr im Ruhemodus
in-the-top-bar = In der Kopfzeile
time-and-date = Uhrzeit und Datum
bar-off = Aus
# Where the time came from, after it: "14:32 · aus dem Netzwerk".
from-network = aus dem Netzwerk
set-by-hand = von Hand gestellt
not-set = noch nicht gestellt
time-not-set = Uhrzeit noch nicht gestellt
sets-itself = Wird mit WLAN automatisch gestellt
set-it-by-hand = Von Hand stellen
move-or-touch = Zum Start Figur ziehen oder tippen
set-the-time = Uhrzeit stellen
# Keeps the time set by hand.
set = Übernehmen
# The time set by hand's fields.
time-field-hour = Stunde
time-field-minute = Min.
time-field-day = Tag
time-field-month = Monat
time-field-year = Jahr
time-format-auto = 24 Stunden · nach Sprache
time-format-24 = 24 Stunden
time-format-12 = 12 Stunden
clock-at-rest-after = Nach { $minutes } min · außer in einer Partie
# The clock at rest's line: "Brett bereit · Maia 1500 · 15+10".
board-ready = Brett bereit · { $opponent } · { $cadence }
region-europe = Europa
region-americas = Amerika
region-asia = Asien
region-other = Andere
# The time on 12 hours: "2:32 PM".
time-am = AM
time-pm = PM
# Dates: "Mi., 16. Dez.", "Mittwoch, 16. Dezember", "Mittwoch, 16. Dezember 2026".
date-short = { $weekday }, { $day }. { $month }
date-long = { $weekday }, { $day }. { $month }
date-full = { $weekday }, { $day }. { $month } { $year }
weekday-sunday = Sonntag
weekday-monday = Montag
weekday-tuesday = Dienstag
weekday-wednesday = Mittwoch
weekday-thursday = Donnerstag
weekday-friday = Freitag
weekday-saturday = Samstag
weekday-short-sunday = So.
weekday-short-monday = Mo.
weekday-short-tuesday = Di.
weekday-short-wednesday = Mi.
weekday-short-thursday = Do.
weekday-short-friday = Fr.
weekday-short-saturday = Sa.
month-january = Januar
month-february = Februar
month-march = März
month-april = April
month-may = Mai
month-june = Juni
month-july = Juli
month-august = August
month-september = September
month-october = Oktober
month-november = November
month-december = Dezember
month-short-january = Jan.
month-short-february = Feb.
month-short-march = März
month-short-april = Apr.
month-short-may = Mai
month-short-june = Juni
month-short-july = Juli
month-short-august = Aug.
month-short-september = Sept.
month-short-october = Okt.
month-short-november = Nov.
month-short-december = Dez.

## The voice commands: what the player says, at a touch of the microphone, and their settings

voice-commands = Sprachbefehle
voice-commands-missing = Dateien fehlen auf der Karte
touch-to-speak = Tippen und sprechen
touch-to-speak-about = Hört nach jedem Tippen zu
after-femto = Nach „Femto“
always-listening = Hört immer zu
later = Später
voice-commands-off = Aus
voice-commands-off-about = Das Mikrofon bleibt aus
what-to-say = Was man sagen kann
say-a-move = Ein Zug
say-letters = Buchstaben, sicherer
say-a-question = Eine Frage
say-an-order = Ein Befehl
touch-and-speak = Tippen und sprechen
listening = Ich höre zu
may-say = „{ $one }“, „{ $two }“, „{ $three }“…
not-understood = Nicht verstanden
try-radio = Versuchen Sie „{ $phrase }“, mit den Funkwörtern
which-move = { $first } oder { $second }?
neither-move = Keiner von beiden
said-words = „{ $phrase }“
not-what-i-said = Nein, das nicht
resign-sure = Partie aufgeben?
resign-yes = Ja, aufgeben
draw-sure = Remis?
draw-yes = Ja, Remis
yes-or-no = Sagen Sie „{ $yes }“ oder „{ $no }“
time-left = Sie haben noch { $clock }
queens = Ihre Dame: { $yours } · die andere: { $theirs }

## Settings › Lend your voice, and the voice recorder's screens

voice-title = Stimme leihen
voice-summary = Helfen Sie, Sprache zu verstehen
voice-intro = FemtoChess lernt, gesprochene Züge zu verstehen. Lesen Sie 89 kurze Zeilen vor: Es dauert etwa zehn Minuten.
voice-restarts = Das Gerät startet zum Aufnehmen neu. Die Dateien bleiben auf der SD-Karte: Sie verschicken sie selbst.
voice-go-on = Weiter
voice-you = Sie
voice-native = Deutsch ist Ihre Muttersprache
voice-yes = Ja
voice-no = Nein
voice-age = Ihr Alter
voice-age-1 = < 13
voice-age-2 = 13-17
voice-age-3 = 18-59
voice-age-4 = Ab 60
voice-gender = Sie sind (freiwillig)
voice-woman = Frau
voice-man = Mann
voice-skip = Auslassen
voice-next = Weiter
voice-agreement = Ihre Einwilligung
voice-agree = Meine Aufnahmen dienen zum Trainieren und Testen der Spracherkennung von FemtoChess. Ich kann es mir anders überlegen: Dann werden sie gelöscht.
voice-parent = Als Elternteil bin ich einverstanden, dass diese Aufnahmen zum Trainieren und Testen der Spracherkennung von FemtoChess dienen. Ich kann es mir anders überlegen.
voice-publish = Sie dürfen auch veröffentlicht werden (CC BY 4.0)
voice-accept = Einverstanden
voice-table = Das Gerät auf den Tisch
voice-distance = 30 bis 50 cm entfernt. Nicht sprechen: Es hört dem Raum zu.
voice-quiet = Nicht sprechen, nicht bewegen
voice-hint-1 = Ein Wort nach dem anderen.
voice-hint-2 = Besondere Züge, dann Befehle, wie zu jemandem gegenüber.
voice-hint-3 = Züge. „Foxtrot 3“ heißt „Foxtrot drei“.
voice-hint-4 = „Femto“ soll das Gerät aufwecken.
voice-hint-5 = Lesen Sie den Text so, als würden Sie ihn einem Freund erzählen. Berühren Sie den Bildschirm für eine Pause.
voice-hint-6 = Zwanzig Sekunden Raum, ohne zu sprechen oder sich zu bewegen.
voice-redo = Noch mal
voice-pause = Pause
voice-paused = Pause
voice-paused-text = Sie können das Gerät ausschalten und später in den Einstellungen weitermachen.
voice-play = Schach
voice-erase = Löschen
voice-erase-sure = Löschen?
voice-carry-on = Weiter
voice-listen = Anhören
voice-reviewing = Misslungene antippen
voice-asked = Alles gut?
voice-stop = Anhalten
voice-again = Noch mal
voice-all-good = Alles gut
voice-redo-red = Rote neu ({ $n })
voice-faint = zu leise
voice-too-loud = zu laut
voice-short = sehr kurz
voice-thanks = Danke!
voice-on-card = { $size } MB, auf der SD-Karte
voice-send = Sagen Sie im Forum Hallo. Sie bekommen eine private Nachricht: Antworten Sie mit dieser Datei, von einem Computer aus.
voice-problem = Die SD-Karte konnte nicht beschrieben werden.

## Settings › Updates: the firmware's version, a new release, its download and its install

updates = Updates
updates-not-checked = { $version } · nicht geprüft
updates-checking = { $version } · wird geprüft…
updates-up-to-date = { $version } · aktuell
updates-available = Neu: { $release }
updates-downloading = Download { $percent }
updates-ready = { $release } bereit zur Installation
updates-ready-files = Neue Dateien bereit
updates-failed = { $version } · nicht aktualisiert
updates-notice = FemtoChess { $release } ist verfügbar: Einstellungen › Updates
updates-updated = Aktualisiert auf FemtoChess { $version }
# Home, at the start: a file of the player's on the card could not be read whole.
files-damaged = Beschädigt, Kopie behalten: { $files }

crash-error = Absturz beim letzten Start: { $message }
crash-frozen = Das Gerät reagierte nicht mehr und hat neu gestartet.
crash-unknown = Der letzte Start ist abgestürzt.
crash-report = Absturzbericht auf der Karte: { $path }
crash-card-left-out = Ohne Karteninhalt gestartet. Neustart liest ihn wieder.

updates-firmware = FemtoChess { $version }
updates-release = FemtoChess { $release } ist verfügbar
updates-text-not-checked = Noch nicht geprüft.
updates-text-checking = Suche nach einer neuen Version…
updates-text-up-to-date = Aktuell: Version { $release } ist die neueste.
updates-text-available = Sie haben { $version }. Bis zum Neustart ändert sich nichts.
updates-text-offered = Aktuell. Neu in Version { $release }: Kreuzen Sie an, was hinzukommen soll.
updates-downloading-release = FemtoChess { $release } wird geladen
updates-progress = { $done } von { $total }
updates-ready-headline = FemtoChess { $release } ist bereit
updates-text-ready = Es wird beim Neustart des Bretts installiert, in etwa einer Minute: Lassen Sie das Brett bis zum Ende eingeschaltet.
updates-ready-files-headline = Die neuen Dateien sind auf der Karte
updates-text-ready-files = Sie werden nach dem Neustart des Bretts verwendet.
updates-installing = FemtoChess { $release } wird installiert
updates-text-installing = Das Brett startet neu, um es zu installieren. Lassen Sie es bis zum Ende eingeschaltet.
updates-text-writing = Schalten Sie das Brett nicht aus. Es startet in etwa einer Minute von selbst neu.
updates-firmware-row = Firmware { $version }
updates-files =
    { $count ->
        [one] { $count } Datei
       *[other] { $count } Dateien
    }
updates-withdrawn = Entfernt
updates-removed =
    { $count ->
        [one] Eine Datei wird von der Karte entfernt
       *[other] { $count } Dateien werden von der Karte entfernt
    }
updates-check-now = Jetzt prüfen
updates-download = { $size } laden
updates-restart-to-install = Neu starten und installieren
updates-restart-to-use = Neu starten
updates-after-the-game = Updates warten bis zum Ende der Partie.
megabytes = { $size } MB
update-failed-offline = Der Update-Server ist nicht erreichbar: Hat das WLAN Internetzugang?
update-failed-server = Der Update-Server meldet einen Fehler ({ $status }).
update-failed-signature = Diese Version ist nicht von FemtoChess signiert: abgelehnt.
update-failed-manifest = Die Dateiliste dieser Version ist nicht lesbar.
update-failed-later = Diese Version braucht ein neueres FemtoChess: Installieren Sie sie mit dem FemtoChess-Installer.
update-failed-space = Zu wenig Platz auf der Karte: { $needed } nötig, { $free } frei.
update-failed-file = Eine Datei war nicht die richtige ({ $file }): Es wurde nichts geändert.
update-failed-cut = Die Verbindung wurde unterbrochen: Es wurde nichts geändert.
update-failed-card = Die Karte konnte nicht beschrieben werden.
update-failed-install = Die neue Firmware konnte nicht installiert werden.

## What the board asks on its squares, as notices

# A book chosen on the board.
book-chosen = Buch: { $name }
book-chosen-not-for-maia = Buch: { $name } ({ not-for-maia })
maia-level-chosen = Maia spielt mit { $elo } Elo
# A level asked of Gaia on the board.
full-strength = Gaia spielt mit voller Stärke
engine-chosen = Engine: { $name }
mode-chosen = Modus: { $mode }
switching-off = Wird ausgeschaltet
restarting = Wird neu gestartet

## Why what needs a part of the device is greyed: it has none, or the part did not start

part-absent-eboard = Kein E-Board-Port am Gerät
part-absent-card = Keine SD-Karte
part-absent-ble = Kein Bluetooth auf diesem Gerät
part-absent-wifi = Kein WLAN auf diesem Gerät
part-absent-audio-out = Kein Ton auf diesem Gerät
part-absent-microphone = Kein Mikrofon auf diesem Gerät
part-failed-eboard = Der E-Board-Port startete nicht
part-failed-card = Die SD-Karte ist nicht lesbar
part-failed-ble = Bluetooth startete nicht
part-failed-wifi = Das Funkmodul startete nicht
part-failed-audio-out = Der Audiochip startete nicht
part-failed-microphone = Die Mikrofone starteten nicht
# The same, short enough for a tile of Home.
part-absent-short-eboard = Kein E-Board
part-absent-short-card = Keine Karte
part-absent-short-ble = Kein Bluetooth
part-absent-short-wifi = Kein WLAN
part-absent-short-audio-out = Kein Ton
part-absent-short-microphone = Kein Mikrofon
part-failed-short-eboard = E-Board-Fehler
part-failed-short-card = Kartenfehler
part-failed-short-ble = Bluetooth-Fehler
part-failed-short-wifi = WLAN-Fehler
part-failed-short-audio-out = Audiofehler
part-failed-short-microphone = Mikrofonfehler

## The phone's page on the board's own network, to choose a network (Wi-Fi set-up)

wifi-page-title = FemtoChess-WLAN
wifi-page-choose = Wählen Sie das Netzwerk, das Ihr Brett nutzen soll, und geben Sie dann sein Passwort ein.
wifi-page-choose-one = Wählen Sie ein Netzwerk oder geben Sie seinen Namen ein.
wifi-page-none-seen = Das Brett sieht kein Netzwerk: Geben Sie seinen Namen unten ein.
wifi-page-other = Anderes Netzwerk
wifi-page-password = Passwort
wifi-page-show = Passwort anzeigen
wifi-page-join = Verbinden
wifi-page-keep-open = Lassen Sie diese Seite geöffnet.
wifi-page-done = Sie können diese Seite schließen: Ihr Handy kehrt in sein eigenes Netzwerk zurück.
wifi-page-joining = Verbindung mit „{ $ssid }“…
wifi-page-joined = Ihr Brett ist mit „{ $ssid }“ verbunden.
wifi-page-failed = Verbindung mit „{ $ssid }“ fehlgeschlagen: { $why }.
wifi-page-wrong-password = falsches Passwort
wifi-page-not-found = das Brett sieht es nicht
wifi-page-no-address = es hat dem Brett keine Adresse gegeben
# Read aloud by a phone's screen reader, for a network's bars.
wifi-page-signal = Signal { $percent } %

## The phone's page that signs in to Lichess

signin-page-outdated = Dieser Anmeldelink ist abgelaufen
signin-page-cancelled = Anmeldung abgebrochen
signin-page-failed = Anmeldung fehlgeschlagen
signin-page-scan-again = Scannen Sie den Code auf dem Brett erneut.
signin-page-done = Ihr Brett kann jetzt auf Lichess spielen. Sie können diese Seite schließen.
signin-page-signed-in-as = Angemeldet als { $user }
signin-page-not-found = Nicht gefunden

## The vintage programs: what each is, under its name (never translated), on New game for a program without levels.
## Names of people, makers, machines and places stay as they are.

# Patterns: "X's program for the M" is "Programm von X für den M" (a chess computer is masculine,
# "der Schachcomputer"; a module, a board neuter); "from your ROM" is always "aus Ihrem ROM";
# a ROM set "ROM-Satz", a dump "Dump"; units with a decimal comma, versions with their point.

vintage-about-microchess = KIM-1-Programm von Peter Jennings, das erste, das für einen Heimcomputer verkauft wurde
vintage-about-sargon25 = Sargon von Dan und Kathe Spracklen auf dem Auto Response Board von AVE, aus Ihrem ROM
vintage-about-gms30 = Sargon 3.0 der Spracklens, Modul der Grand Master Series von AVE für das Auto Response Board, aus Ihrem ROM
vintage-about-gms40 = Sargon 4.0 der Spracklens, Modul der Grand Master Series von AVE für das Auto Response Board, aus Ihrem ROM
vintage-about-sargon35 = Sargon 3.5 der Spracklens, ein Modul für das Auto Response Board, aus Ihrem ROM
vintage-about-arbv2 = Sargon 4.0 der Spracklens auf dem ARB V2 von Steve Braid (2012), aus Ihrem ROM
vintage-about-rebel5 = Programm von Ed Schröder für das modulare Mephisto-Brett, aus Ihrem ROM
vintage-about-mm4 = Programm von Ed Schröder für das modulare Mephisto-Brett, aus Ihrem ROM
vintage-about-mm5 = Programm von Ed Schröder für das modulare Mephisto-Brett, aus Ihrem ROM
vintage-about-ssensor4 = Erstes Programm von David Kittinger für das Drucksensorbrett von Novag, aus Ihrem ROM
vintage-about-const = Neues Programm von David Kittinger für das Drucksensorbrett von Novag, aus Ihrem ROM
vintage-about-const36 = Das verbesserte Programm des Constellation, auf einem 65C02 mit 3,6 MHz, aus Ihrem ROM
vintage-about-constq = Der letzte Constellation, auf einem 65C02 mit 4 MHz, aus Ihrem ROM
vintage-about-supercon = Taktisches Programm von David Kittinger für das Drucksensorbrett von Novag, aus Ihrem ROM
vintage-about-fexcel12a = Das erste Programm des Excellence, Modell EP12, aus Ihrem ROM
vintage-about-fexcel12 = Das andere Programm des Modells EP12, auf einem 65C02 mit 4 MHz, aus Ihrem ROM
vintage-about-fexcela = Programm von Dan und Kathe Spracklen für das Drucksensorbrett von Fidelity, aus Ihrem ROM
vintage-about-fexcel = Das spätere Programm des Excellence, auch das des Voice Excellence, aus Ihrem ROM
vintage-about-fexcelp = Programm von Dan und Kathe Spracklen für das Drucksensorbrett von Fidelity, aus Ihrem ROM
vintage-about-granits = Par Excellence von Peter Reckwitz auf einem 65C02 mit 8 MHz, hergestellt von Remote Control Systems, aus Ihrem ROM
vintage-about-glasgow = Mikrocomputer-Weltmeister 1984 von Thomas Nitsche und Elmar Henne, ein 68000-Mephisto, aus Ihrem ROM
vintage-about-amsterd = Mikrocomputer-Weltmeister 1985 von Richard Lang, ein 68000-Mephisto, aus Ihrem ROM
vintage-about-amsterdg = Amsterdam von Richard Lang auf der Platine des Glasgow, aus Ihrem ROM
vintage-about-dallas16 = Mikrocomputer-Weltmeister 1986 von Richard Lang, ein 68000-Mephisto, aus Ihrem ROM
vintage-about-dallas16g = Dallas von Richard Lang auf der Platine des Glasgow, aus Ihrem ROM
vintage-about-roma16 = Mikrocomputer-Weltmeister 1987 von Richard Lang, ein 68000-Mephisto, aus Ihrem ROM
vintage-about-roma16g = Roma von Richard Lang auf der Platine des Glasgow, aus Ihrem ROM
vintage-about-dallas32 = Dallas von Richard Lang auf einem 68020 mit 14 MHz, ein 32-Bit-Mephisto, aus Ihrem ROM
vintage-about-dallas32a = Eine weitere Version des Dallas 68020 von Richard Lang, aus Ihrem ROM
vintage-about-roma32 = Roma von Richard Lang auf einem 68020 mit 14 MHz, ein 32-Bit-Mephisto, aus Ihrem ROM
vintage-about-const36a = Quattro-Programm von David Kittinger für den Novag Constellation mit 3,6 MHz, aus Ihrem ROM
vintage-about-cexpert = Programm von David Kittinger für den Novag Constellation Expert, aus Ihrem ROM
vintage-about-cfortea = Programm von David Kittinger für den Novag Constellation Forte, Version A, aus Ihrem ROM
vintage-about-cfortea1 = Programm von David Kittinger für den Novag Constellation Forte, Version A (zweiter ROM-Satz), aus Ihrem ROM
vintage-about-cforteb = Programm von David Kittinger für den Novag Constellation Forte, Version B, aus Ihrem ROM
vintage-about-cforteb1 = Programm von David Kittinger für den Novag Constellation Forte, Version B (zweiter ROM-Satz), aus Ihrem ROM
vintage-about-sexperta = Programm von David Kittinger für den Novag Super Expert, Version A, aus Ihrem ROM
vintage-about-sexperta1 = Programm von David Kittinger für den Novag Super Expert, Version A (zweiter ROM-Satz), aus Ihrem ROM
vintage-about-sexperta2 = Programm von David Kittinger für den Novag Super Expert, Version A (dritter ROM-Satz), aus Ihrem ROM
vintage-about-sexpertb = Programm von David Kittinger für den Novag Super Expert, Version B, aus Ihrem ROM
vintage-about-sexpertc = Programm von David Kittinger für den Novag Super Expert, Version C 3.6, aus Ihrem ROM
vintage-about-sexpertc1 = Programm von David Kittinger für den Novag Super Expert, Version C 3.0, aus Ihrem ROM
vintage-about-sexpertc2 = Programm von David Kittinger für den Novag Super Expert, Version C 1.2, aus Ihrem ROM
vintage-about-sfortea = Programm von David Kittinger für den Novag Super Forte, Version A, aus Ihrem ROM
vintage-about-sfortea1 = Programm von David Kittinger für den Novag Super Forte, Version A (zweiter ROM-Satz), aus Ihrem ROM
vintage-about-sfortea2 = Programm von David Kittinger für den Novag Super Forte, Version A (dritter ROM-Satz), aus Ihrem ROM
vintage-about-sforteb = Programm von David Kittinger für den Novag Super Forte, Version B, aus Ihrem ROM
vintage-about-sfortec = Programm von David Kittinger für den Novag Super Forte, Version C 3.6, aus Ihrem ROM
vintage-about-sfortec1 = Programm von David Kittinger für den Novag Super Forte, Version C 1.2, aus Ihrem ROM
vintage-about-sgalaxyb = Programm von Frans Morsch für den CXG Sphinx Galaxy (Version 1.03), aus Ihrem ROM
vintage-about-sgalaxya = Programm von Frans Morsch für den CXG Sphinx Galaxy (Version 2.00), aus Ihrem ROM
vintage-about-sgalaxy = Programm von Frans Morsch für den CXG Sphinx Galaxy, aus Ihrem ROM
vintage-about-sdtora = Programm von Frans Morsch für den CXG Sphinx Dominator (Version 2.04), aus Ihrem ROM
vintage-about-sdtor = Programm von Frans Morsch für den CXG Sphinx Dominator, aus Ihrem ROM
vintage-about-scmder = Programm von Frans Morsch für den CXG Sphinx Commander, aus Ihrem ROM
vintage-about-y532xl = Programm von Ulf Rathsman für den Yeno 532 XL, aus Ihrem ROM
vintage-about-mondial = Nona von Frans Morsch für den Mephisto Mondial, aus Ihrem ROM
vintage-about-bup = Blitz- und Problemmodul von Ulf Rathsman für die modularen Mephisto-Bretter, aus Ihrem ROM
vintage-about-bupa = Blitz- und Problemmodul von Ulf Rathsman für die modularen Mephisto-Bretter, aus Ihrem ROM
vintage-about-bupb = Blitz- und Problemmodul von Ulf Rathsman für die modularen Mephisto-Bretter, aus Ihrem ROM
vintage-about-bupp = B&P-Prototyp von Ulf Rathsman mit 2 MHz, aus Ihrem ROM
vintage-about-mm2 = Programm von Ulf Rathsman für den Mephisto MM II (v4.00), aus Ihrem ROM
vintage-about-mm2a = Programm von Ulf Rathsman für den Mephisto MM II (v3.00), aus Ihrem ROM
vintage-about-mm2b = Programm von Ulf Rathsman für den Mephisto MM II (v2.00), aus Ihrem ROM
vintage-about-mm2c = Programm von Ulf Rathsman für den Mephisto MM II, ein älterer ROM-Satz, aus Ihrem ROM
vintage-about-mm2d = Programm von Ulf Rathsman für den Mephisto MM II, ein älterer ROM-Satz, aus Ihrem ROM
vintage-about-mm2e = Programm von Ulf Rathsman für den Mephisto MM II, ein älterer ROM-Satz, aus Ihrem ROM
vintage-about-mm2f = Programm von Ulf Rathsman für den Mephisto MM II, ein älterer ROM-Satz, aus Ihrem ROM
vintage-about-mm2nona = Nona von Frans Morsch auf der Platine des Mephisto MM II, niederländischer Meister 1985, aus Ihrem ROM
vintage-about-smondial = Programm von Frans Morsch für den Mephisto Super Mondial, aus Ihrem ROM
vintage-about-smondialab = Programm von Frans Morsch für den Mephisto Super Mondial (AB), aus Ihrem ROM
vintage-about-smondialb = Programm von Frans Morsch für den Mephisto Super Mondial (B), aus Ihrem ROM
vintage-about-rebel5a = Programm von Ed Schröder für den Mephisto Rebell 5,0, ein weiterer ROM-Satz, aus Ihrem ROM
vintage-about-rebel5b = Programm von Ed Schröder für den Mephisto Rebell 5,0, ein weiterer ROM-Satz, aus Ihrem ROM
vintage-about-mm4a = Programm von Ed Schröder für den Mephisto MM IV (v7.00), aus Ihrem ROM
vintage-about-mm4b = Programm von Ed Schröder für den Mephisto MM IV (v6.00), aus Ihrem ROM
vintage-about-mm4tk = MM-IV-Programm von Ed Schröder, gepatcht für das TurboKit mit 18 MHz, aus Ihrem ROM
vintage-about-montec = Programm von Frans Morsch für den Mephisto Monte Carlo, aus Ihrem ROM
vintage-about-monteca = Programm von Frans Morsch für den Mephisto Monte Carlo (MC2), aus Ihrem ROM
vintage-about-mondial2 = Programm von Frans Morsch für den Mephisto Mondial II, aus Ihrem ROM
vintage-about-mega4 = Programm von Ed Schröder für den Mephisto Mega IV, aus Ihrem ROM
vintage-about-mega4a = Programm von Ed Schröder für den Mephisto Mega IV, ein weiterer ROM-Satz, aus Ihrem ROM
vintage-about-smondial2 = Programm von Ed Schröder für den Mephisto Super Mondial II, aus Ihrem ROM
vintage-about-academy = Programm von Ed Schröder für den Mephisto Academy, aus Ihrem ROM
vintage-about-academyg = Programm von Ed Schröder für den Mephisto Academy, auf Deutsch, aus Ihrem ROM
vintage-about-academyga = Programm von Ed Schröder für den Mephisto Academy, auf Deutsch, aus Ihrem ROM
vintage-about-academygb = Programm von Ed Schröder für den Mephisto Academy, auf Deutsch, aus Ihrem ROM
vintage-about-academyd = Programm von Ed Schröder für den Mephisto Academy, auf Niederländisch, aus Ihrem ROM
vintage-about-academytt = Polgar-Programm von Ed Schröder auf dem Mephisto Academy (Prototyp), aus Ihrem ROM
vintage-about-mm4rebel = Polgar-Programm von Ed Schröder auf einem Mephisto-MM-IV-Modul, Weltmeister 1989, aus Ihrem ROM
vintage-about-montec4 = Programm von Ed Schröder für den Mephisto Monte Carlo IV, aus Ihrem ROM
vintage-about-polgara = Programm von Ed Schröder für den Mephisto Polgar (v1.10), aus Ihrem ROM
vintage-about-polgar = Programm von Ed Schröder für den Mephisto Polgar, aus Ihrem ROM
vintage-about-polgar10 = Programm von Ed Schröder für den Mephisto Polgar mit 10 MHz, aus Ihrem ROM
vintage-about-polgar101 = Programm von Ed Schröder für den Mephisto Polgar mit 10 MHz (v10.1), aus Ihrem ROM
vintage-about-montec4le = Programm von Ed Schröder für den Mephisto Monte Carlo IV Limited Edition, aus Ihrem ROM
vintage-about-mm5a = Programm von Ed Schröder für den Mephisto MM V (v5.0), aus Ihrem ROM
vintage-about-milano = Programm von Ed Schröder für den Mephisto Milano, aus Ihrem ROM
vintage-about-milano10 = Programm von Ed Schröder für den Mephisto Milano (v1.02, 10 MHz), aus Ihrem ROM
vintage-about-milanoa = Programm von Ed Schröder für den Mephisto Milano (v1.01), aus Ihrem ROM
vintage-about-milanoa10 = Programm von Ed Schröder für den Mephisto Milano (v1.01, 10 MHz), aus Ihrem ROM
vintage-about-modena = Programm von Frans Morsch für den Mephisto Modena, aus Ihrem ROM
vintage-about-modenaa = Programm von Frans Morsch für den Mephisto Modena, ein weiterer ROM-Satz, aus Ihrem ROM
vintage-about-modenab = Programm von Frans Morsch für den Mephisto Modena, ein weiterer ROM-Satz, aus Ihrem ROM
vintage-about-nshort = Programm von Ed Schröder für den Mephisto Nigel Short (Milano 2.00), aus Ihrem ROM
vintage-about-nshort20 = Programm von Ed Schröder für den Mephisto Nigel Short (Milano 2.00, 20 MHz), aus Ihrem ROM
vintage-about-nshort10 = Programm von Ed Schröder für den Mephisto Nigel Short (Milano 2.00, 10 MHz), aus Ihrem ROM
vintage-about-bup25 = Lars Hjorths Update (2025) des B&P-Moduls von Ulf Rathsman für die modularen Mephisto-Bretter, aus Ihrem ROM
vintage-about-mondl68k = Dallas-Programm von Richard Lang für den Mephisto Mondial 68000XL, aus Ihrem ROM
vintage-about-alm16 = Programm von Richard Lang für das Modul Mephisto Almeria 16 Bit (v0.13), aus Ihrem ROM
vintage-about-alm16a = Programm von Richard Lang für das Modul Mephisto Almeria 16 Bit (v0.121), aus Ihrem ROM
vintage-about-alm32 = Programm von Richard Lang für das Modul Mephisto Almeria 32 Bit (v0.12), aus Ihrem ROM
vintage-about-alm32_oc = Programm von Richard Lang für das Modul Mephisto Almeria 32 Bit (24 MHz, CB-Emu), aus Ihrem ROM
vintage-about-alm32_oc_alt = Programm von Richard Lang für das Modul Mephisto Almeria 32 Bit (24 MHz, MessChess), aus Ihrem ROM
vintage-about-roma2 = Roma-Programm von Richard Lang für das Modul Mephisto Roma II, aus Ihrem ROM
vintage-about-port16 = Programm von Richard Lang für das Modul Mephisto Portorose 16 Bit, aus Ihrem ROM
vintage-about-port32 = Programm von Richard Lang für das Modul Mephisto Portorose 32 Bit (v1.04), aus Ihrem ROM
vintage-about-port32_oc = Programm von Richard Lang für das Modul Mephisto Portorose 32 Bit (v1.04, 24 MHz), aus Ihrem ROM
vintage-about-port32a = Programm von Richard Lang für das Modul Mephisto Portorose 32 Bit (v1.03), aus Ihrem ROM
vintage-about-port32a_oc = Programm von Richard Lang für das Modul Mephisto Portorose 32 Bit (v1.03, 24 MHz), aus Ihrem ROM
vintage-about-port32b = Programm von Richard Lang für das Modul Mephisto Portorose 32 Bit (v1.01), aus Ihrem ROM
vintage-about-port32b_oc = Programm von Richard Lang für das Modul Mephisto Portorose 32 Bit (v1.01, 24 MHz), aus Ihrem ROM
vintage-about-port32t = Portorose-Programm von Richard Lang auf der Mephisto-68030-Turniermaschine (Heimversion, 36 MHz), aus Ihrem ROM
vintage-about-lyon16 = Programm von Richard Lang für das Modul Mephisto Lyon 16 Bit (v2.09), aus Ihrem ROM
vintage-about-lyon16a = Programm von Richard Lang für das Modul Mephisto Lyon 16 Bit (v2.07), aus Ihrem ROM
vintage-about-lyon32 = Programm von Richard Lang für das Modul Mephisto Lyon 32 Bit, aus Ihrem ROM
vintage-about-lyon32_oc = Programm von Richard Lang für das Modul Mephisto Lyon 32 Bit (24 MHz), aus Ihrem ROM
vintage-about-lyon32t = Lyon-Programm von Richard Lang auf der Mephisto-68030-Turniermaschine (Heimversion), aus Ihrem ROM
vintage-about-lyon32t8 = Lyon-Programm von Richard Lang auf der Mephisto-Turniermaschine (50 MHz, 8 MB), aus Ihrem ROM
vintage-about-van16 = Programm von Richard Lang für das Modul Mephisto Vancouver 16 Bit, aus Ihrem ROM
vintage-about-van32 = Programm von Richard Lang für das Modul Mephisto Vancouver 32 Bit, aus Ihrem ROM
vintage-about-van32_oc = Programm von Richard Lang für das Modul Mephisto Vancouver 32 Bit (24 MHz), aus Ihrem ROM
vintage-about-van32t = Vancouver-Programm von Richard Lang auf der Mephisto-68030-Turniermaschine (Heimversion), aus Ihrem ROM
vintage-about-van32t8 = Vancouver-Programm von Richard Lang auf der Mephisto-Turniermaschine (50 MHz, 8 MB), aus Ihrem ROM
vintage-about-berl32t8p = Unveröffentlichtes Programm TM Berlin von Richard Lang für die Mephisto-Turniermaschine, aus Ihrem ROM
vintage-about-berl16 = Programm von Richard Lang für den Mephisto Berlin 68000 (v0.03), aus Ihrem ROM
vintage-about-berl16_oc = Programm von Richard Lang für den Mephisto Berlin 68000 (v0.03, 24 MHz), aus Ihrem ROM
vintage-about-berl16a = Programm von Richard Lang für den Mephisto Berlin 68000 (v0.02), aus Ihrem ROM
vintage-about-berl16a_oc = Programm von Richard Lang für den Mephisto Berlin 68000 (v0.02, 24 MHz), aus Ihrem ROM
vintage-about-gen32 = Programm von Richard Lang für das Modul Mephisto Genius 68030 (v4.01), aus Ihrem ROM
vintage-about-gen32_oc = Programm von Richard Lang für das Modul Mephisto Genius 68030 (v4.01, 66 MHz), aus Ihrem ROM
vintage-about-gen32a = Programm von Richard Lang für das Modul Mephisto Genius 68030 (v4.00), aus Ihrem ROM
vintage-about-gen32a_oc = Programm von Richard Lang für das Modul Mephisto Genius 68030 (v4.00, 66 MHz), aus Ihrem ROM
vintage-about-montreal = Roma-Programm von Richard Lang für den Mephisto Montreal 68000, aus Ihrem ROM
vintage-about-berlinp = Programm von Richard Lang, das des Genius, für den Mephisto Berlin Professional 68020, aus Ihrem ROM
vintage-about-lond16 = London-Programm von Richard Lang, das Upgrade für die 16-Bit-Module von Mephisto, aus Ihrem ROM
vintage-about-lond32 = London-Programm von Richard Lang, das Upgrade für die 32-Bit-Module von Mephisto, aus Ihrem ROM
vintage-about-lond32_oc = London-Programm von Richard Lang, das Upgrade für die 32-Bit-Module von Mephisto (24 MHz), aus Ihrem ROM
vintage-about-lond32t = London-Programm von Richard Lang auf der Mephisto-68030-Turniermaschine (Heimversion), aus Ihrem ROM
vintage-about-lond32t8 = London-Programm von Richard Lang auf der Mephisto-Turniermaschine (50 MHz, 8 MB), aus Ihrem ROM
vintage-about-gen32l = London-Programm von Richard Lang, das Upgrade für das Modul Mephisto Genius 68030, aus Ihrem ROM
vintage-about-gen32l_oc = London-Programm von Richard Lang, das Upgrade für das Modul Mephisto Genius 68030 (66 MHz), aus Ihrem ROM
vintage-about-berl16l = London-Programm von Richard Lang, das Upgrade für den Mephisto Berlin 68000, aus Ihrem ROM
vintage-about-berl16l_oc = London-Programm von Richard Lang, das Upgrade für den Mephisto Berlin 68000 (24 MHz), aus Ihrem ROM
vintage-about-berlinpl = London-Programm von Richard Lang, das Upgrade für den Mephisto Berlin Professional, aus Ihrem ROM
vintage-about-fex68k = Programm von Dan und Kathe Spracklen für den Fidelity Excel 68000, aus Ihrem ROM
vintage-about-fex68ka = Weiterer Dump des Programms der Spracklens für den Fidelity Excel 68000, aus Ihrem ROM
vintage-about-fex68kb = Dritter Dump des Programms der Spracklens für den Fidelity Excel 68000, aus Ihrem ROM
vintage-about-fdes2000d = Programm von Dan und Kathe Spracklen für den Fidelity Designer 2000 Display, aus Ihrem ROM
vintage-about-fdes2100d = Programm von Dan und Kathe Spracklen für den Fidelity Designer 2100 Display, mit seinem Eröffnungsbuch, aus Ihrem ROM
vintage-about-fdes2100da = Programm von Dan und Kathe Spracklen für den Fidelity Designer 2100 Display, mit einem anderen Buch-ROM, aus Ihrem ROM
vintage-about-fex68km2 = Programm von Dan und Kathe Spracklen für den Fidelity Excel 68000 Mach II, aus Ihrem ROM
vintage-about-fex68km2a = Programm von Dan und Kathe Spracklen für den Fidelity Excel 68000 Mach II, ein weiterer Dump, aus Ihrem ROM
vintage-about-fex68km3 = Programm von Dan und Kathe Spracklen für den Fidelity Excel 68000 Mach III Master 2265, aus Ihrem ROM
vintage-about-fex68km3a = Programm von Dan und Kathe Spracklen für den Fidelity Excel 68000 Mach III Master 2265, ein weiterer Dump, aus Ihrem ROM
vintage-about-fex68km3b = Programm von Dan und Kathe Spracklen für den Fidelity Excel 68000 Mach III Master 2265, ein dritter Dump, aus Ihrem ROM
vintage-about-feagv2 = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde V2 (128 KiB), aus Ihrem ROM
vintage-about-feagv6 = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde V6 (20 MHz, 512 KiB), aus Ihrem ROM
vintage-about-feagv6_oc = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde V6 (25 MHz, 512 KiB), aus Ihrem ROM
vintage-about-feagv7a_oc = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde V7 (2) (28 MHz, 1024 KiB), aus Ihrem ROM
vintage-about-feagv7c_oc = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde V7 (4) (28 MHz, 1024 KiB), aus Ihrem ROM
vintage-about-feagv9 = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde V9 (1) 32 MHz (68030, 1024 KiB), aus Ihrem ROM
vintage-about-feagv9_oc = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde V9 (1) 40 MHz (68030, 1024 KiB), aus Ihrem ROM
vintage-about-feagv9a = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde V9 (2) 32 MHz (68030, 1024 KiB), aus Ihrem ROM
vintage-about-feagv9a_oc = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde V9 (2) 40 MHz (68030, 1024 KiB), aus Ihrem ROM
vintage-about-feagv9b = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde V9 (3) 32 MHz (68030, 1024 KiB), aus Ihrem ROM
vintage-about-feagv9b_oc = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde V9 (3) 40 MHz (68030, 1024 KiB), aus Ihrem ROM
vintage-about-feagv9c = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde V9 (4) 32 MHz (68030, 1024 KiB), aus Ihrem ROM
vintage-about-feagv9c_oc = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde V9 (4) 40 MHz (68030, 1024 KiB), aus Ihrem ROM
vintage-about-feagv3 = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde V3 (512 KiB), aus Ihrem ROM
vintage-about-feagv4 = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde 2265, aus Ihrem ROM
vintage-about-feagv4a = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde 2265, ein weiterer Dump, aus Ihrem ROM
vintage-about-feagv4b = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde 2265, ein dritter Dump, aus Ihrem ROM
vintage-about-feagv5 = Programm der Spracklens auf den zwei 68000-Prozessoren des Fidelity Elite Avant Garde V5, aus Ihrem ROM
vintage-about-feagv7 = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde 2325 auf einem 68020, aus Ihrem ROM
vintage-about-feagv7a = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde 2325, ein weiterer Dump, aus Ihrem ROM
vintage-about-feagv7b = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde 2325, ein dritter Dump, aus Ihrem ROM
vintage-about-feagv7c = Programm von Dan und Kathe Spracklen für den Fidelity Elite Avant Garde 2325, ein vierter Dump, aus Ihrem ROM
vintage-about-fdes2265 = Programm von Dan und Kathe Spracklen für den Fidelity Designer Mach III Master 2265, aus Ihrem ROM
vintage-about-fdes2265a = Programm von Dan und Kathe Spracklen für den Fidelity Designer Mach III Master 2265, ein weiterer Dump, aus Ihrem ROM
vintage-about-fex68km4 = Programm von Dan und Kathe Spracklen für den Fidelity Excel 68020 Mach IV Master 2325, aus Ihrem ROM
vintage-about-fex68km4a = Programm von Dan und Kathe Spracklen für den Fidelity Excel 68020 Mach IV Master 2325, ein weiterer Dump, aus Ihrem ROM
vintage-about-feagv10 = Programm der Spracklens für den Fidelity Elite Avant Garde V10 auf einem 68040, aus Ihrem ROM
vintage-about-fdes2325 = Programm von Dan und Kathe Spracklen für den Fidelity Designer Mach IV 68020 Master 2325, aus Ihrem ROM
vintage-about-premiere = Vancouver-Programm von Richard Lang für den Fidelity Elite Premiere, aus Ihrem ROM
vintage-about-feagv11 = Wilfried Buckes Fidelity Elite Avant Garde mit 68060 und dem V10-Programm der Spracklens, aus Ihrem ROM
vintage-about-diablo68 = Programm von David Kittinger für den Novag Diablo 68000, aus Ihrem ROM
vintage-about-diablo68a = Programm von David Kittinger für den Novag Diablo 68000, ein weiterer Dump, aus Ihrem ROM
vintage-about-diablo68b = Programm von David Kittinger für den Novag Diablo 68000, ein dritter Dump, aus Ihrem ROM
vintage-about-diablo68c = Programm von David Kittinger für den Novag Diablo 68000, ein vierter Dump, aus Ihrem ROM
vintage-about-scorpio68 = Programm von David Kittinger für den Novag Scorpio 68000, aus Ihrem ROM
vintage-about-sphinx40 = Cyrus 68K von Mark Taylor, mit Rat von David Levy, für den CXG Sphinx 40, aus Ihrem ROM
vintage-about-chmate = MicroChess von Peter Jennings, verbessert, für den Commodore Chessmate, aus Ihrem ROM
vintage-about-prodigy = Morphy, nach Sargon 2.5, für den Applied Concepts Destiny Prodigy, aus Ihrem ROM
vintage-about-ssystem3 = Programm von Mike Johnson (Philidor Software) für den SciSys Chess Champion Super System III, aus Ihrem ROM
vintage-about-ssystem4 = Programm von Mike Johnson (Philidor Software) für den SciSys Chess Champion Super System IV, aus Ihrem ROM
vintage-about-intchess = Programm von Intelligent Games für den eigenen Intelligent Chess, hergestellt von SciSys, aus Ihrem ROM
vintage-about-cncchess2 = Das Programm des Computer Chess von Conic (Modell 7012), aus Ihrem ROM
vintage-about-cncchess2x = Das Programm des Computer Chess von Conic (Modell 7012, modifizierte Version), aus Ihrem ROM
vintage-about-cncchess3 = Das Programm des Computer Chess von Conic (Modell 7013 Korchnoi), aus Ihrem ROM
vintage-about-schess = Programm von Julio Kaplan und Craig Barnes für den SciSys Sensor Chess, aus Ihrem ROM
vintage-about-ccmk5 = Programm von David Broughton und Mark Taylor (Philidor Software) für den SciSys Chess Champion Mark V, aus Ihrem ROM
vintage-about-prschess = Programm von Julio Kaplan und Craig Barnes für den SciSys President Chess, aus Ihrem ROM
vintage-about-compan = Programm von Julio Kaplan und Craig Barnes für den SciSys Chess Companion, aus Ihrem ROM
vintage-about-ccmk6 = Programm von David Broughton und Mark Taylor (Philidor Software) für den SciSys Chess Champion Mark VI, aus Ihrem ROM
vintage-about-conc = Programm von Ulf Rathsman für das Standardmodul des Conchess, aus Ihrem ROM
vintage-about-conca = Programm von Ulf Rathsman für das Standardmodul des Conchess, ein weiterer Dump, aus Ihrem ROM
vintage-about-sstar28k = Programm von Julio Kaplan und Craig Barnes für den SciSys Superstar 28K, aus Ihrem ROM
vintage-about-concgla = Glasgow von Ulf Rathsman für den Conchess Princhess, aus Ihrem ROM
vintage-about-concglap = Glasgow Plus von Ulf Rathsman für den Conchess Plymate, aus Ihrem ROM
vintage-about-concglapa = Glasgow Plus von Ulf Rathsman für den Conchess Plymate, ein weiterer Dump, aus Ihrem ROM
vintage-about-tstar432 = Programm von Julio Kaplan und Craig Barnes für den SciSys Kasparov Turbostar 432, aus Ihrem ROM
vintage-about-tstar432a = Programm von Julio Kaplan und Craig Barnes für den SciSys Kasparov Turbostar 432, aus einem Superstar 36K ausgelesen, aus Ihrem ROM
vintage-about-tstar432b = Programm von Julio Kaplan und Craig Barnes für den SciSys Kasparov Turbostar 432, ein weiterer Dump, aus Ihrem ROM
vintage-about-concams = Amsterdam von Ulf Rathsman für den Conchess Plymate, aus Ihrem ROM
vintage-about-concams5 = Amsterdam von Ulf Rathsman für den Conchess Plymate, sein Modul mit 5,5 MHz, aus Ihrem ROM
vintage-about-concams8 = Amsterdam von Ulf Rathsman für den Conchess Plymate A2/8, sein Modul mit 8 MHz, aus Ihrem ROM
vintage-about-stratos = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Stratos, aus Ihrem ROM
vintage-about-stratosa = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Stratos, eine weitere Revision, aus Ihrem ROM
vintage-about-tkinga = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Turbo King (Version B), aus Ihrem ROM
vintage-about-tkingb = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Turbo King (Version B, weitere Revision), aus Ihrem ROM
vintage-about-cc2150 = Programm von Julio Kaplan und Craig Barnes für den Chess Champion 2150, hergestellt von Saitek, aus Ihrem ROM
vintage-about-coronaa = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Corona (Version C), aus Ihrem ROM
vintage-about-coronab = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Corona (Version C, weitere Revision), aus Ihrem ROM
vintage-about-simultanoa = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Simultano (Version B), aus Ihrem ROM
vintage-about-simultano = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Simultano (Version C), aus Ihrem ROM
vintage-about-tking = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Turbo King (Version D), aus Ihrem ROM
vintage-about-tkingx = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Turbo King II (modifizierte Version D++), aus Ihrem ROM
vintage-about-corona = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Corona (Version D+), aus Ihrem ROM
vintage-about-coronax = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Corona II (modifizierte Version D++), aus Ihrem ROM
vintage-about-concvicp = Victoria von Ulf Rathsman für den Conchess Plymate (Prototyp), aus Ihrem ROM
vintage-about-csc = Programm von Dan und Kathe Spracklen für den Fidelity Champion Sensory Chess Challenger, aus Ihrem ROM
vintage-about-csce = Programm der Spracklens für den Fidelity Elite Champion Challenger, aus Ihrem ROM
vintage-about-cscet = Der Fidelity Elite Champion, der 1981 die Weltmeisterschaft in Travemünde gewann, aus Ihrem ROM
vintage-about-fpres = Programm von Dan und Kathe Spracklen für den Fidelity Prestige Challenger, aus Ihrem ROM
vintage-about-fpresa = Weiterer ROM-Satz des Originalprogramms von Dan und Kathe Spracklen für den Fidelity Prestige Challenger, aus Ihrem ROM
vintage-about-fpresb = Weiterer ROM-Satz des Originalprogramms von Dan und Kathe Spracklen für den Fidelity Prestige Challenger, aus Ihrem ROM
vintage-about-fpresc = Weiterer ROM-Satz des Originalprogramms von Dan und Kathe Spracklen für den Fidelity Prestige Challenger, aus Ihrem ROM
vintage-about-fpresd = Weiterer ROM-Satz des Originalprogramms von Dan und Kathe Spracklen für den Fidelity Prestige Challenger, aus Ihrem ROM
vintage-about-fprese = Weiterer ROM-Satz des Originalprogramms von Dan und Kathe Spracklen für den Fidelity Prestige Challenger, aus Ihrem ROM
vintage-about-fscc9b = Programm von Dan und Kathe Spracklen für den Fidelity Sensory Chess Challenger „9“, Revision B, aus Ihrem ROM
vintage-about-fscc9c = Programm von Dan und Kathe Spracklen für den Fidelity Sensory Chess Challenger „9“, Revision C, aus Ihrem ROM
vintage-about-fscc9 = Programm von Dan und Kathe Spracklen für den Fidelity Sensory Chess Challenger „9“ (Rev. D), aus Ihrem ROM
vintage-about-super9cc = Das Programm des Elite A/S auf dem Fidelity Super „9“ Sensory Chess Challenger, aus Ihrem ROM
vintage-about-feas = Programm von Dan und Kathe Spracklen für den Fidelity Elite A/S Challenger, aus Ihrem ROM
vintage-about-fpresbu = Budapest-Programm der Spracklens für den Fidelity Prestige Challenger, aus Ihrem ROM
vintage-about-feasbu = Budapest-Programm der Spracklens für den Fidelity Elite A/S Challenger, aus Ihrem ROM
vintage-about-feasbua = Das Budapest-Programm auf dem Fidelity Elite A/S, Modell EWC (3,58 MHz), aus Ihrem ROM
vintage-about-fscc9ps = Sensory 9 von Fidelity Deutschland auf einem Magnetbrett, aus Ihrem ROM
vintage-about-fpresgla = Glasgow-Programm der Spracklens für den Fidelity Prestige Challenger, aus Ihrem ROM
vintage-about-feasgla = Glasgow-Programm der Spracklens für den Fidelity Elite A/S Challenger, aus Ihrem ROM
vintage-about-feasglaa = Glasgow-Programm der Spracklens für den Fidelity Elite A/S Challenger, ein weiterer ROM-Satz, aus Ihrem ROM
vintage-about-feasglab = Glasgow-Programm der Spracklens für den Fidelity Elite A/S Challenger, ein dritter ROM-Satz, aus Ihrem ROM
vintage-about-fscc12a = Programm der Spracklens für den Fidelity Sensory Chess Challenger „12“, aus Ihrem ROM
vintage-about-felega = Programm der Spracklens für den Fidelity Elegance Chess Challenger (Modell AS12), aus Ihrem ROM
vintage-about-felega1 = Programm der Spracklens für den Fidelity Elegance Chess Challenger (Modell AS12), ein weiterer ROM-Satz, aus Ihrem ROM
vintage-about-felega2 = Programm der Spracklens für den Fidelity Elegance Chess Challenger (Modell AS12), ein dritter ROM-Satz, aus Ihrem ROM
vintage-about-felega3 = Programm der Spracklens für den Fidelity Elegance Chess Challenger (Modell AS12), ein vierter ROM-Satz, aus Ihrem ROM
vintage-about-feasx = Ein Prototyp des Fidelity Elite A/S mit 5 MHz, aus Ihrem ROM
vintage-about-fexceld = Das Excellence-Programm der Spracklens von 1987 im Fidelity Excel Display, aus Ihrem ROM
vintage-about-fexcelv = Das Excellence-Programm der Spracklens von 1987 im Fidelity Voice Excellence, aus Ihrem ROM
vintage-about-fexcelpa = Ein weiteres ROM des Fidelity Par Excellence, aus Ihrem ROM
vintage-about-feag = Programm der Spracklens für den Fidelity Elite Avant Garde (Modell 6081), aus Ihrem ROM
vintage-about-feagpriv = Umbau des Elite Avant Garde durch Fidelity Deutschland, aus Ihrem ROM
vintage-about-feag2100 = Programm der Spracklens für den Fidelity Elite Avant Garde 2100, aus Ihrem ROM
vintage-about-feag2100a = Programm der Spracklens für den Fidelity Elite Avant Garde 2100, ein weiterer ROM-Satz, aus Ihrem ROM
vintage-about-feleg = Programm der Spracklens für den Fidelity Elegance Chess Challenger (Modell 6085), aus Ihrem ROM
vintage-about-fscc12 = Programm der Spracklens für den Fidelity Sensory Chess Challenger „12 B“ (Modell 6086), aus Ihrem ROM
vintage-about-chesstera = Der sprechende Chesster Challenger von Fidelity, aus Ihrem ROM
vintage-about-chesster = Der sprechende Chesster Challenger von Fidelity, Version 1.3, aus Ihrem ROM
vintage-about-grandmas = Der Milton Bradley Grand Master bewegt seine Figuren mit einem Magneten unter dem Brett, aus Ihrem ROM
vintage-about-fphantom = Der Fidelity Phantom bewegt seine Figuren mit einem Magneten unter dem Brett, aus Ihrem ROM
vintage-about-cphantom = Der Fidelity Chesster Phantom bewegt seine Figuren mit einem Magneten unter dem Brett, aus Ihrem ROM
vintage-about-emirage = Der Excalibur Mirage bewegt seine Figuren mit einem Magneten unter dem Brett, aus Ihrem ROM
vintage-about-kishona = Der deutsche Kishon Chesster (Fidelity), Version 2.2, aus Ihrem ROM
vintage-about-kishon = Der deutsche Kishon Chesster (Fidelity), Version 2.3, aus Ihrem ROM
vintage-about-compan2 = LogiChess von Kaare Danielsen für den SciSys Chess Companion II, aus Ihrem ROM
vintage-about-expchess = LogiChess von Kaare Danielsen für den SciSys Explorer Chess, aus Ihrem ROM
vintage-about-turbo16k = Programm von Julio Kaplan und Craig Barnes für den SciSys Kasparov Turbo 16K, aus Ihrem ROM
vintage-about-t1850 = Programm mit 16 Stufen von Julio Kaplan und Craig Barnes für den 1850 Deluxe Table Chess von Tandy, hergestellt von SciSys, aus Ihrem ROM
vintage-about-leonardob = Programm von Julio Kaplan und Craig Barnes für den SciSys Kasparov Leonardo (Version 1.0), aus Ihrem ROM
vintage-about-leonardoa = Programm von Julio Kaplan und Craig Barnes für den SciSys Kasparov Leonardo (Version 1.2), aus Ihrem ROM
vintage-about-leonardo = Programm von Julio Kaplan und Craig Barnes für den SciSys Kasparov Leonardo, aus Ihrem ROM
vintage-about-turbos24k = Programm von Julio Kaplan und Craig Barnes für den SciSys Kasparov Turbo S-24K, aus Ihrem ROM
vintage-about-galileo = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Galileo, aus Ihrem ROM
vintage-about-conquist = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Conquistador, aus Ihrem ROM
vintage-about-renaissa = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Renaissance, aus Ihrem ROM
vintage-about-renaissaa = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Renaissance, zweites ROM, aus Ihrem ROM
vintage-about-renaissab = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Renaissance, drittes ROM, aus Ihrem ROM
vintage-about-constjr = Programm von David Kittinger für den Novag Constellation Junior, aus Ihrem ROM
vintage-about-nvip = Programm von David Kittinger für den Novag VIP mit Tastenfeld, aus Ihrem ROM
vintage-about-nprimo = Programm von David Kittinger für den Novag Primo, aus Ihrem ROM
vintage-about-accord = Programm von David Kittinger für den Novag Accord, aus Ihrem ROM
vintage-about-supremo = Programm von David Kittinger für den Novag Supremo, aus Ihrem ROM
vintage-about-nsvipc = Programm von David Kittinger für den Novag Super VIP (Version 1.01), aus Ihrem ROM
vintage-about-nsvipb = Programm von David Kittinger für den Novag Super VIP (Version 1.03), aus Ihrem ROM
vintage-about-nsvipa = Programm von David Kittinger für den Novag Super VIP (Version 3.6), aus Ihrem ROM
vintage-about-nsvip = Programm von David Kittinger für den Novag Super VIP, aus Ihrem ROM
vintage-about-mentor16 = Programm von David Kittinger für den Novag Mentor 16, aus Ihrem ROM
vintage-about-beluga = Programm von David Kittinger für den Novag Beluga, aus Ihrem ROM
vintage-about-nsnova = Programm von David Kittinger für den Novag Super Nova, aus Ihrem ROM
vintage-about-nsnovaa = Programm von David Kittinger für den Novag Super Nova, zweites ROM, aus Ihrem ROM
vintage-about-enterp = LogiChess von Kaare Danielsen für den CXG Enterprise „S“ von Newcrest, aus Ihrem ROM
vintage-about-senterp = Programm von Kaare Danielsen für den Super Enterprise von CXG (Modell 210), aus Ihrem ROM
vintage-about-senterpc = Programm von Kaare Danielsen für den Super Enterprise von CXG (Modell 210.C), aus Ihrem ROM
vintage-about-scprof = Programm von Frans Morsch für den Sphinx Chess Professor von CXG, aus Ihrem ROM
vintage-about-y301xl = Programm von Intelligent Chess Software für den Yeno 301 XL, aus Ihrem ROM
vintage-about-y416xl = Programm von Frans Morsch für den Yeno 416 XL, aus Ihrem ROM
vintage-about-europa = Ein-Chip-Programm von Frans Morsch für den Mephisto Europa, aus Ihrem ROM
vintage-about-triomphe = Programm von Intelligent Chess Software für den Chess King Triomphe, aus Ihrem ROM
vintage-about-cmpchess = Programm von DataCash Systems für den CompuChess, über seine Tasten gespielt, aus Ihrem ROM
vintage-about-ccmk1 = Das Programm des CompuChess im Chess Champion MK I von Novag, aus Ihrem ROM
vintage-about-cmpchess2 = Programm von DataCash Systems für den CompuChess Second Edition, aus Ihrem ROM
vintage-about-borisa = Erstes Programm von Applied Concepts für Boris, über seine Tasten gespielt, aus Ihrem ROM
vintage-about-boris = Programm von Applied Concepts für Boris (Rev. 01), über seine Tasten gespielt, aus Ihrem ROM
vintage-about-borisdpl = Programm von Applied Concepts für den Boris Diplomat, über seine Tasten gespielt, aus Ihrem ROM
vintage-about-cncchess = CompuChess Second Edition, von Conic überarbeitet für den eigenen Computer Chess (Modell 7011), aus Ihrem ROM
vintage-about-chesstrv = Programm von Philidor Software für den Chess Traveler von SciSys (Novag Pocket Chess), aus Ihrem ROM
vintage-about-ccdelta1 = Überarbeitung des Boris Master durch SciSys für den Chess Champion Delta-1, aus Ihrem ROM
vintage-about-cp2000 = Programm von Philidor Software für den Chess Partner 2000 von SciSys, aus Ihrem ROM
vintage-about-mchess = Programm von Julio Kaplan (Teletape Productions) für den Computer Chess von Mattel, aus Ihrem ROM
vintage-about-exechess = Programm von Philidor Software für den Executive Chess von SciSys, aus Ihrem ROM
vintage-about-tchess = Das Programm des Electronic Chess von Tryom, aus Ihrem ROM
vintage-about-chesstrvi = Programm von Philidor Software für den Chess Intercontinental Traveler von SciSys, aus Ihrem ROM
vintage-about-nmicro = Das Programm des Micro Chess von Novag, aus Ihrem ROM
vintage-about-nmicro2 = Programm von Heuristic Software für den Novag Micro II, aus Ihrem ROM
vintage-about-mephisto = Programm von Thomas Nitsche und Elmar Henne für den ersten Mephisto, aus Ihrem ROM
vintage-about-mephistoa = Programm von Thomas Nitsche und Elmar Henne für den ersten Mephisto, zweiter ROM-Satz, aus Ihrem ROM
vintage-about-mephisto1x = Programm von Thomas Nitsche und Elmar Henne für den Mephisto 1X, aus Ihrem ROM
vintage-about-mephisto2 = Programm von Thomas Nitsche und Elmar Henne für den Mephisto II, aus Ihrem ROM
vintage-about-mephisto2a = Programm von Thomas Nitsche und Elmar Henne für den Mephisto II, ROM-Satz 2, aus Ihrem ROM
vintage-about-mephisto2b = Programm von Thomas Nitsche und Elmar Henne für den Mephisto II, ROM-Satz 3, aus Ihrem ROM
vintage-about-mephistoe2o = Programm von Thomas Nitsche und Elmar Henne für den ersten Mephisto ESB II, aus Ihrem ROM
vintage-about-mephistoe2 = Programm von Thomas Nitsche und Elmar Henne für den Mephisto ESB II (Brett ESB 6000), aus Ihrem ROM
vintage-about-mephistoe2a = Programm von Thomas Nitsche und Elmar Henne für den Mephisto ESB II, ROM-Satz 2, aus Ihrem ROM
vintage-about-mephistoj = Programm von Thomas Nitsche und Elmar Henne für den Mephisto Junior, aus Ihrem ROM
vintage-about-mephisto3 = Programm von Thomas Nitsche und Elmar Henne für den Mephisto III, auf seinem Brett ESB 6000, aus Ihrem ROM
vintage-about-mephisto3a = Programm von Thomas Nitsche und Elmar Henne für den Mephisto III, ROM-Satz 2, aus Ihrem ROM
vintage-about-mephisto3b = Programm von Thomas Nitsche und Elmar Henne für den Mephisto III, ROM-Satz 3, aus Ihrem ROM
vintage-about-mephisto3c = Programm von Thomas Nitsche und Elmar Henne für den Mephisto III, ROM-Satz 4, aus Ihrem ROM
vintage-about-mephisto3d = Programm von Thomas Nitsche und Elmar Henne für den Mephisto III, ROM-Satz 5, aus Ihrem ROM
vintage-about-mm1 = Programm von Thomas Nitsche und Elmar Henne für den modularen Mephisto MM I, aus Ihrem ROM
vintage-about-mm1a = Programm von Thomas Nitsche und Elmar Henne für den modularen Mephisto MM I, Version A, aus Ihrem ROM
vintage-about-mmirage = Programm von Thomas Nitsche und Elmar Henne für den Mephisto Mirage, aus Ihrem ROM
vintage-about-miniscc = Programm von Ron Nelson für den Fidelity Mini Sensory Chess Challenger (MCS-48-Version), aus Ihrem ROM
vintage-about-miniscco = Programm von Ron Nelson für den Fidelity Mini Sensory Chess Challenger (Z8-Version), aus Ihrem ROM
vintage-about-cac_z8 = Programm von Ron Nelson für den Fidelity Mini Sensory · Challenger Advanced Chess (Z8-Version), aus Ihrem ROM
vintage-about-cbo_z8 = Programm von Ron Nelson für den Fidelity Mini Sensory · Challenger Book Openings (Z8-Version), aus Ihrem ROM
vintage-about-classica = Programm von Ron Nelson für den Fidelity Classic (Modell CC8), aus Ihrem ROM
vintage-about-classic = Programm von Ron Nelson für den Fidelity Classic (Modell 6079), auch das des Gambit, aus Ihrem ROM
vintage-about-gambitv = Programm von Ron Nelson für den Fidelity Gambit Voice, aus Ihrem ROM
vintage-about-feldo = Programm von Ron Nelson für den Fidelity Eldorado Chess Challenger, hergestellt von CXG, aus Ihrem ROM
vintage-about-im01 = Das Programm des sowjetischen Elektronika IM-01 von Svetlana, aus Ihrem ROM
vintage-about-im01t = Das verbesserte Programm des Elektronika IM-01T von Svetlana, aus Ihrem ROM
vintage-about-im05 = Das Programm des Elektronika IM-05 von Svetlana, aus Ihrem ROM
vintage-about-debutm = Mirage-Programm von Vladimir Rybinkin für den Debut-M von Energopribor, aus Ihrem ROM
vintage-about-diogenes501 = DOS-Programm von Jörg Burwitz mit Eröffnungsbuch aus Ihrem Archiv
vintage-about-rex230 = DOS-Programm von Larry Kaufman und Don Dailey aus Ihrem Archiv
vintage-about-zarkov304 = DOS-Programm von John Stanback aus Ihrem Archiv
vintage-about-psion213 = DOS-Programm von Richard Lang aus Ihrem Archiv
vintage-about-sargon5 = DOS-Programm von Dan und Kathe Spracklen aus Ihrem Archiv
vintage-about-battle = DOS-Programm von Interplay aus Ihrem Archiv
vintage-about-battle4000 = { vintage-about-battle }
vintage-about-kgambit = DOS-Programm von Heuristic Software aus Ihrem Archiv
vintage-about-cm3000 = { vintage-about-cm2100 }
vintage-about-cm2000 = { vintage-about-cm2100 }
vintage-about-cc2175 = { vintage-about-cstal }
vintage-about-gmchess = { vintage-about-cstal }
vintage-about-cp2150 = { vintage-about-cstal }
vintage-about-ccs = { vintage-about-cstal }
vintage-about-sargon4 = { vintage-about-sargon5 }
vintage-about-sargon3 = { vintage-about-sargon5 }
vintage-about-genius2 = { vintage-about-genius3 }
vintage-about-genius4 = { vintage-about-genius5 }
vintage-about-hiarcs2 = { vintage-about-hiarcs3 }
vintage-about-hiarcs4 = { vintage-about-hiarcs3 }
vintage-about-mcp6 = { vintage-about-mcp5 }
vintage-about-mcp7 = { vintage-about-mcp5 }
vintage-about-decade3 = { vintage-about-rebel12 }
vintage-about-century12 = { vintage-about-rebel12 }
vintage-about-mcp4 = { vintage-about-mcp5 }
vintage-about-mcp8 = { vintage-about-mcp5 }
vintage-about-rebel7 = { vintage-about-rebel12 }
vintage-about-rebel8 = { vintage-about-rebel12 }
vintage-about-rebel9 = { vintage-about-rebel12 }
vintage-about-rebel10 = { vintage-about-rebel12 }
vintage-about-rebel12 = DOS-Programm von Ed Schröder aus Ihrem Archiv
vintage-about-cstal = DOS-Programm von Chris Whittington aus Ihrem Archiv
vintage-about-tascbase = DOS-Programm von Johan de Koning aus Ihrem Archiv
vintage-about-gideon = DOS-Programm von Ed Schröder aus Ihrem Archiv
vintage-about-mchess171 = DOS-Programm von Marty Hirsch aus Ihrem Archiv
vintage-about-cm2100 = DOS-Programm von The Software Toolworks aus Ihrem Archiv
vintage-about-mcp5 = DOS-Programm von Marty Hirsch aus Ihrem Archiv
vintage-about-tiger10 = DOS-Programm von Christophe Théron aus Ihrem Archiv
vintage-about-nimzo35 = DOS-Programm von Chrilly Donninger aus Ihrem Archiv
vintage-about-zeus31 = DOS-Programm von Gerardo Castaño aus Ihrem Archiv
vintage-about-wchess105 = DOS-Programm von David Kittinger aus Ihrem Archiv
vintage-about-comet = DOS-Programm von Ulrich Türke aus Ihrem Archiv
vintage-about-kallisto2 = DOS-Programm von Bart Weststrate aus Ihrem Archiv
vintage-about-socrates95 = DOS-Programm von Don Dailey & Larry Kaufman aus Ihrem Archiv
vintage-about-fritz2 = DOS-Programm von Frans Morsch aus Ihrem Archiv
vintage-about-fritz3 = DOS-Programm von Frans Morsch aus Ihrem Archiv
vintage-about-kchess12 = Ark Angles vertrieb Rob McDonells K-Chess in Australien als Shareware. Diese DOS-Ausgaben spielen mit einer Sekunde pro Zug ohne das optionale Eröffnungsbuch.
vintage-about-kchess15 = { vintage-about-kchess12 }
vintage-about-kchess20 = { vintage-about-kchess12 }
vintage-about-kchess22 = { vintage-about-kchess12 }
vintage-about-siberian106 = Eugene Nalimov veröffentlichte Siberian Chess als Shareware. FemtoChess wählt 60 Züge in fünf Minuten und schaltet Zufallszüge und das Rechnen während Ihres Zuges ab.
vintage-about-siberian201 = { vintage-about-siberian106 }
vintage-about-siberian215 = { vintage-about-siberian106 }
vintage-about-wappler = Thomas Mally entwickelte Wappler für DOS in Österreich. FemtoChess verwendet die deutsche Ausgabe und fordert nach zwei Sekunden emulierter Zeit mit der Escape-Taste einen Zug an.
vintage-about-chess88 = Bei Don Bergs Chess88 bewegen die Pfeiltasten den Cursor vom König aus. Entf nimmt eine Figur auf und Einfg setzt sie ab. FemtoChess sendet diese Tasten auf Stufe eins.
vintage-about-mychess = David Kittinger schrieb MyChess. Roy Gillogly gestaltete die Anzeige für diese IBM-PC-Ausgabe. FemtoChess nutzt die hochauflösende Version auf Stufe eins.
vintage-about-power53 = PowerChess erschien als Shareware für DOS. In Version 5.3 dienen die Funktionstasten zum Seitenwechsel und zum Einstellen der Bedenkzeit pro Zug. Version 6.0 bietet diese Funktionen im Menü Play.
vintage-about-power60 = { vintage-about-power53 }
vintage-about-ychess108 = Roman Antonczyk veröffentlichte YChess für DOS 1995 als Postcardware. Die Spieler konnten ihm eine Postkarte schicken. Die Züge lassen sich als Koordinaten eintippen oder mit dem Cursor auswählen.
vintage-about-ychess109 = { vintage-about-ychess108 }
vintage-about-ychess110 = { vintage-about-ychess108 }
vintage-about-chessfiz14 = Andreas Herrmann schrieb ChessFiz in Turbo Pascal. Es sucht zwei Halbzüge tief ohne Eröffnungsbuch.
vintage-about-chessfiz16 = { vintage-about-chessfiz14 }
vintage-about-now100 = Das DOS-Sharewareprogramm von Mark Lefler spielt ohne Eröffnungsbuch mit einer Suchtiefe von zwei Halbzügen.
vintage-about-nova100 = In Nova Chess von Thomas Starke bedient man das Brett und die Menüs mit der Maus. FemtoChess wählt zwei Halbzüge Suchtiefe.
vintage-about-nova111 = { vintage-about-nova100 }
vintage-about-nova112 = { vintage-about-nova100 }
vintage-about-edchess202 = EdChess nutzt sein Eröffnungsbuch und benötigt im Durchschnitt fünf Sekunden pro Zug. Während der Gegner am Zug ist, rechnet das Programm nicht.
vintage-about-edchess230 = { vintage-about-edchess202 }
vintage-about-edchess3 = { vintage-about-edchess202 }
vintage-about-bluebush = Bluebush spielt auf der ersten von acht Stufen, Novice.
vintage-about-cyrus = Cyrus spielt auf Stufe 1 mit seinen Eröffnungsbüchern.
vintage-about-kstalker = KnightStalker ist die amerikanische Ausgabe von Fritz 1 von Frans Morsch.
vintage-about-mephadv = Mephisto Advantage verwendet die Engine von Ed Schröder und das Eröffnungsbuch MEPH.
vintage-about-patzer = Roland Pfisters Patzer verwendet sein Eröffnungsbuch und Endspieldatenbanken.
vintage-about-spoc = SPOC spielt auf Stufe 1. Im Original wählt man beide Felder mit den Pfeiltasten.
vintage-about-bftc = Spielen Sie gegen Richard Langs BFTC Trainer, das Schachprogramm zum Kurs.
vintage-about-mirage174 = Mirage 17.40 spielt auf der Drei-Minuten-Stufe mit seinem eigenen Eröffnungsbuch.
vintage-about-gandalf21 = Steen Suurballes Gandalf 2.1 für DOS enthält eine Partiedatenbank.
vintage-about-diep140 = Vincent Diepeveen trat mit dieser Version von Diep bei der offenen niederländischen Computerschachmeisterschaft an.
vintage-about-vchess = Virtua Chess von Titus, die DOS-Ausgabe von 1995. Der Computer kann mit Weiß oder Schwarz spielen.
vintage-about-phil1360 = Philidor von David Broughton spielt im Blitzmodus mit einer Sekunde pro Zug. Während der Gegner am Zug ist, rechnet das Programm nicht.
vintage-about-phil1420 = { vintage-about-phil1360 }
vintage-about-phil1502 = { vintage-about-phil1360 }
vintage-about-wcc87 = World Class Chess von Softcorp Software erschien 1987. Das Brett dreht sich so, dass die eigenen Figuren unten stehen.
vintage-about-quest31 = { vintage-about-fritz3 }
vintage-about-hiarcs71 = DOS-Programm von Mark Uniacke aus Ihrem Archiv
vintage-about-hiarcs6 = DOS-Programm von Mark Uniacke aus Ihrem Archiv
vintage-about-hiarcs3 = DOS-Programm von Mark Uniacke aus Ihrem Archiv
vintage-about-isichess25 = DOS-Programm von Gerd Isenberg aus Ihrem Archiv
vintage-about-genius1 = DOS-Programm von Richard Lang aus Ihrem Archiv
vintage-about-genius5 = DOS-Programm von Richard Lang aus Ihrem Archiv
vintage-about-genius3 = DOS-Programm von Richard Lang aus Ihrem Archiv
vintage-about-centaur3 = DOS-Programm von Viktor Vikhrev aus Ihrem Archiv
vintage-about-colossus = DOS-Programm von Martin Bryant aus Ihrem Archiv
vintage-about-hiarcs1 = DOS-Programm von Mark Uniacke aus Ihrem Archiv
vintage-about-nero53 = DOS-Programm von Jari Huikari aus Ihrem Archiv
vintage-about-chesskng = Das Schachprogramm des Handhelds Chess King von I-Star, aus Ihrem ROM
vintage-about-cc1 = Programm von Ron Nelson für den Fidelity Chess Challenger, den ersten verkauften Schachcomputer, aus Ihrem ROM
vintage-about-cc1x = Programm von Ron Nelson für den Fidelity Chess Challenger 1 (geänderte Koordinatenanzeige), aus Ihrem ROM
vintage-about-cc3 = Programm von Ron Nelson für den aufgerüsteten Fidelity Chess Challenger (3 Stufen), aus Ihrem ROM
vintage-about-cc10a = Erstes Programm von Ron Nelson für den Fidelity Chess Challenger „10“, aus Ihrem ROM
vintage-about-cc10 = Programm von Ron Nelson für den Fidelity Chess Challenger „10“ (Modell CCX, Rev. B), aus Ihrem ROM
vintage-about-cc10c = Programm von Ron Nelson für den Fidelity Chess Challenger UCC10 (10 Stufen), aus Ihrem ROM
vintage-about-cc7a = Programm von Ron Nelson für den Fidelity Chess Challenger „7“ (Revision B), aus Ihrem ROM
vintage-about-vcca = Programm von Ron Nelson für den Fidelity Voice Chess Challenger, sein erstes ROM (ohne Sprachausgabe), aus Ihrem ROM
vintage-about-vcc = Programm von Ron Nelson für den Fidelity Voice Chess Challenger (ohne Sprachausgabe), aus Ihrem ROM
vintage-about-cc7 = Programm von Ron Nelson für den Fidelity Chess Challenger „7“, aus Ihrem ROM
vintage-about-avcc = Programm von Ron Nelson für den Fidelity Advanced Voice Chess Challenger (ohne Sprachausgabe), aus Ihrem ROM
vintage-about-fscc8 = Programm von Ron Nelson für den Fidelity Sensory Chess Challenger „8“, das erste Sensorbrett, aus Ihrem ROM
vintage-about-vsc = Programm von Ron Nelson für den Fidelity Voice Sensory Chess Challenger (ohne Sprachausgabe), aus Ihrem ROM
vintage-about-sc2a = Das Programm des Chess Challenger 10 C von Fidelity, gepatcht für den Schachcomputer SC 2 der DDR, sein erstes ROM, aus Ihrem ROM
vintage-about-sc2 = Das Programm des Chess Challenger 10 C von Fidelity, gepatcht für den Schachcomputer SC 2 der DDR (Rev. E), aus Ihrem ROM
vintage-about-regence = Cyrus von Richard Lang für La Régence von France Double R, aus Ihrem ROM
vintage-about-chessmsta = Programm von Rüdiger Worbs und Dieter Schultze für den Chess-Master der DDR, auf seinem ersten Modell (2,46 MHz), aus Ihrem ROM
vintage-about-chessmst = Programm von Rüdiger Worbs und Dieter Schultze für den Chess-Master der DDR, aus Ihrem ROM
vintage-about-chessmstdm = Programm von Rüdiger Worbs und Dieter Schultze für den Chess-Master Diamond der DDR, aus Ihrem ROM
vintage-about-lc80e = SC-80 auf der Exportversion des Lerncomputers LC 80
vintage-about-poly880s = Schachprogramm SC 1 für den Poly-Computer 880
vintage-about-slc1a = SC 1 v2, das zweite Programm für den Bausatz SLC 1
vintage-about-slc1 = Bausatz Schach- und Lerncomputer SLC 1 von Dieter Scheuschner, mit dem Programm des Sensory Chess Challenger 8, aus Ihrem ROM
vintage-about-ch2001 = Cyrus von Richard Lang für den Newcrest (CXG) Chess 2001, aus Ihrem ROM
vintage-about-savant = MyChess von David Kittinger für den Novag Savant, aus Ihrem ROM
vintage-about-savant2 = MyChess von David Kittinger für den Novag Savant II, mit größerem Eröffnungsbuch, aus Ihrem ROM
vintage-about-robotadv = MyChess von David Kittinger für den Novag Chess Robot Adversary, dessen Roboterarm die Züge ausführt, aus Ihrem ROM
vintage-about-avrmax = micro-Max von H.G. Muller auf dem AVR-Max Chess Computer von Elektor, aus Ihrem ROM
vintage-about-avrmaxg = micro-Max von H.G. Muller auf dem AVR-Max-Schachzwerg von Elektor (deutsche Ausgabe), aus Ihrem ROM
vintage-about-atm18mcc = micro-Max von H.G. Muller auf dem ATM18 Mini Chess Computer von Elektor, aus Ihrem ROM
vintage-about-cc2schach = micro-Max von H.G. Muller auf dem CC2-Schachzwerg von Elektor (deutsche Ausgabe), aus Ihrem ROM
vintage-about-smchess = Programm von Mark Taylor für den SciSys Mini Chess, aus Ihrem ROM
vintage-about-tschess = Programm von Mark Taylor für den SciSys Travel Sensor Chess, aus Ihrem ROM
vintage-about-strong = Programm von Julio Kaplan und Craig Barnes für den SciSys Sensor Chess (Strong Play), aus Ihrem ROM
vintage-about-csss = Programm von Julio Kaplan und Craig Barnes für den SciSys Sensor Chess (Classical Style Super Strong), aus Ihrem ROM
vintage-about-hmss = Programm von Julio Kaplan und Craig Barnes für den SciSys Sensor Chess (Hyper Modern Super Strong), aus Ihrem ROM
vintage-about-fscc6 = Programm von Ron Nelson für den Fidelity Sensory Chess Challenger 6, aus Ihrem ROM
vintage-about-cac = Programm von Ron Nelson für den Fidelity Mini Sensory II (Challenger Advanced Chess), aus Ihrem ROM
vintage-about-compan3 = Programm von Julio Kaplan und Craig Barnes für den SciSys Kasparov Companion III, aus Ihrem ROM
vintage-about-tmate = Programm von Julio Kaplan und Craig Barnes für den Saitek Kasparov Team-Mate, aus Ihrem ROM
vintage-about-scpchess = CXG Sensor Computachess, aus Ihrem ROM
vintage-about-scpchessa = CXG Sensor Computachess, aus Ihrem ROM
vintage-about-ch3008 = CXG Chess 3008, aus Ihrem ROM
vintage-about-master = Chess King Master, aus Ihrem ROM
vintage-about-excal = Mephisto Excalibur, aus Ihrem ROM
vintage-about-excaltm = Mephisto Excalibur WCCC, aus Ihrem ROM
vintage-about-boris25 = Applied Concepts GGM Boris 2.5, aus Ihrem ROM
vintage-about-morphy = Applied Concepts GGM Morphy, aus Ihrem ROM
vintage-about-sandy = Applied Concepts GGM Sandy, aus Ihrem ROM
vintage-about-steinitz = Applied Concepts GGM Steinitz, aus Ihrem ROM
vintage-about-chess = BREA Intellect-02 (3 Stufen), aus Ihrem ROM
vintage-about-chess2 = BREA Intellect-02 (4 Stufen), aus Ihrem ROM
vintage-about-kblitz = Saitek Kasparov Blitz, aus Ihrem ROM
vintage-about-kblitza = Saitek Kasparov Blitz (frühe Version), aus Ihrem ROM
vintage-about-kblitzx = Saitek Kasparov Blitz X, aus Ihrem ROM
vintage-about-kblitzxa = Saitek Kasparov Blitz X (frühe Version), aus Ihrem ROM
vintage-about-prisma = Saitek Kasparov Prisma, aus Ihrem ROM
vintage-about-gk2000a = Saitek Kasparov GK 2000, aus Ihrem ROM
vintage-about-gk2100 = Saitek Kasparov GK 2100, aus Ihrem ROM
vintage-about-gk2000 = Saitek Kasparov GK 2000, aus Ihrem ROM
vintage-about-centurion = Saitek Kasparov Centurion, aus Ihrem ROM
vintage-about-cougar = Saitek Kasparov Cougar, aus Ihrem ROM
vintage-about-tatraina = Saitek Turbo Advanced Trainer, aus Ihrem ROM
vintage-about-tatrain = Saitek Turbo Advanced Trainer, aus Ihrem ROM
vintage-about-chessac = Saitek Kasparov Chess Academy, aus Ihrem ROM
vintage-about-schachak = Mephisto Schachakademie, aus Ihrem ROM
vintage-about-mm6 = Mephisto MM VI, aus Ihrem ROM
vintage-about-sapphire = Novag Sapphire, aus Ihrem ROM
vintage-about-sapphire2 = Novag Sapphire II, aus Ihrem ROM
vintage-about-diamond = Novag Diamond, aus Ihrem ROM
vintage-about-diamond2 = Novag Diamond II, aus Ihrem ROM
vintage-about-zircon2 = Novag Zircon II, aus Ihrem ROM
vintage-about-emerclp = Novag Emerald Classic Plus, aus Ihrem ROM
vintage-about-obsidian = Novag Obsidian, aus Ihrem ROM
vintage-about-ivanto = Excalibur Ivan the Terrible, aus Ihrem ROM
vintage-about-ivant = Excalibur Ivan the Terrible, aus Ihrem ROM
vintage-about-igor = Excalibur Igor, aus Ihrem ROM
vintage-about-egrandmas = Excalibur Grandmaster, aus Ihrem ROM
vintage-about-slegend = CXG Sphinx Legend, aus Ihrem ROM
vintage-about-kchala = Krypton Challenge, aus Ihrem ROM
vintage-about-kchal = Krypton Challenge, aus Ihrem ROM
vintage-about-regency = Krypton Regency, aus Ihrem ROM
vintage-about-cpchess2 = CXG Computachess II, aus Ihrem ROM
vintage-about-pchess = CXG Pocketchess, aus Ihrem ROM
vintage-about-electrio = SciSys Electronic Trio, aus Ihrem ROM
vintage-about-mk12 = SciSys Kasparov Mk 12, aus Ihrem ROM
vintage-about-pmicrodx = Chess King Pocket Micro De-Luxe, aus Ihrem ROM
vintage-about-sdiamond = Novag Star Diamond, aus Ihrem ROM
vintage-about-ssapphire = Novag Star Sapphire, aus Ihrem ROM
vintage-about-fcc20 = Tasc The Final ChessCard 2.0 (G65SC02, 5 MHz), aus Ihrem ROM
vintage-about-fcc36 = Tasc The Final ChessCard 3.6 (G65SC02, 5 MHz), aus Ihrem ROM
vintage-about-fcc10 = Tasc The Final ChessCard 1.0 (G65SC02, 5 MHz), aus Ihrem ROM
vintage-about-fcc15 = Tasc The Final ChessCard 1.5 (G65SC02, 5 MHz), aus Ihrem ROM
vintage-about-sjunior = CXG Sphinx Junior, aus Ihrem ROM
vintage-about-sroyal = CXG Sphinx Royal, aus Ihrem ROM
vintage-about-granada = CXG Sphinx Granada, aus Ihrem ROM
vintage-about-supra = CXG Sphinx Supra, aus Ihrem ROM
vintage-about-osa_maestroa = Saitek Maestro A1 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_maestro = Saitek Maestro D1 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_maestroa2 = Saitek Maestro A2 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_maestrob1 = Saitek Maestro B1 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_maestrob2 = Saitek Maestro B2 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_maestrob3 = Saitek Maestro B3 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_maestroc1 = Saitek Maestro C1 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_maestroc2 = Saitek Maestro C2 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_maestroc3 = Saitek Maestro C3 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_maestrod2 = Saitek Maestro D2 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_maestrodp = Saitek Maestro D+ (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_maestrodpp = Saitek Maestro D++ (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_analystb = Saitek Analyst B (Renaissance, OSA), aus Ihrem ROM
vintage-about-osa_analystc1 = Saitek Analyst C1 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_analystc2 = Saitek Analyst C2 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_analystc3 = Saitek Analyst C3 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_analystd1 = Saitek Analyst D1 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_analyst = Saitek Analyst D2 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_analystdp = Saitek Analyst D+ (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_analystdpp = Saitek Analyst D++ (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_bforce = Saitek Brute Force (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_sparc = Saitek Kasparov SPARC 518 (Galileo, OSA), aus Ihrem ROM
vintage-about-osa_sparc512a = Saitek Kasparov SPARC 512A (Galileo, OSA), aus Ihrem ROM
vintage-about-risc2500 = Saitek RISC 2500 1.04 (ARM2), aus Ihrem ROM
vintage-about-risc2500a = Saitek RISC 2500 1.03 (ARM2), aus Ihrem ROM
vintage-about-montreux = Mephisto Montreux (ARM2), aus Ihrem ROM
vintage-about-chessm31 = Tasc ChessMachine DR (ARM2), The King 2.2, von Ihrer Diskette
vintage-about-tascr30 = Tasc R30 King 2.50 (ARM60), aus Ihrem ROM
vintage-about-tascr30a = Tasc R30 King 2.20 (ARM60), aus Ihrem ROM
vintage-about-tascr30b = Tasc R30 King 2.23 (ARM60), aus Ihrem ROM
vintage-about-tascr30g = Tasc R30 Gideon (ARM60), aus Ihrem ROM
vintage-about-tascr40 = Tasc R40 King 2.50 (ARM60, 40 MHz), aus Ihrem ROM
vintage-about-tascr40a = Tasc R40 King 2.20 (ARM60, 40 MHz), aus Ihrem ROM
vintage-about-tascr40b = Tasc R40 King 2.23 (ARM60, 40 MHz), aus Ihrem ROM
vintage-about-tascr40g = Tasc R40 Gideon (ARM60, 40 MHz), aus Ihrem ROM
vintage-about-mrisc = Mephisto RISC 1.2 (ARM2), aus Ihrem ROM
vintage-about-mrisca = Mephisto RISC 1.0 (ARM2), aus Ihrem ROM
vintage-about-mrisc2 = Mephisto RISC II (ARM2), aus Ihrem ROM
vintage-about-turochamp = Die Papiermaschine von Turing und Champernowne: für Anfänger

## The time zones' cities, by their IANA names (Europe/Paris: city-europe-paris).
## A language may use its own names for them: Munich, München; Vienna, Vienne, Wien.

# German names where German has its own (Wien, Moskau, Kyjiw); the city's own name otherwise.

city-europe-amsterdam = Amsterdam
city-europe-andorra = Andorra
city-europe-athens = Athen
city-atlantic-azores = Azoren
city-europe-belgrade = Belgrad
city-europe-berlin = Berlin
city-europe-bratislava = Bratislava
city-europe-brussels = Brüssel
city-europe-bucharest = Bukarest
city-europe-budapest = Budapest
city-atlantic-canary = Kanarische Inseln
city-europe-chisinau = Chişinău
city-europe-copenhagen = Kopenhagen
city-europe-dublin = Dublin
city-europe-gibraltar = Gibraltar
city-europe-helsinki = Helsinki
city-europe-istanbul = Istanbul
city-europe-kaliningrad = Kaliningrad
city-europe-kyiv = Kyjiw
city-europe-lisbon = Lissabon
city-europe-ljubljana = Ljubljana
city-europe-london = London
city-europe-luxembourg = Luxemburg
city-europe-madrid = Madrid
city-europe-malta = Malta
city-europe-minsk = Minsk
city-europe-monaco = Monaco
city-europe-moscow = Moskau
city-asia-nicosia = Nikosia
city-europe-oslo = Oslo
city-europe-paris = Paris
city-europe-podgorica = Podgorica
city-europe-prague = Prag
city-atlantic-reykjavik = Reykjavík
city-europe-riga = Riga
city-europe-rome = Rom
city-europe-samara = Samara
city-europe-sarajevo = Sarajevo
city-europe-skopje = Skopje
city-europe-sofia = Sofia
city-europe-stockholm = Stockholm
city-europe-tallinn = Tallinn
city-europe-tirane = Tirana
city-europe-vienna = Wien
city-europe-vilnius = Vilnius
city-europe-warsaw = Warschau
city-europe-zagreb = Zagreb
city-europe-zurich = Zürich
city-america-anchorage = Anchorage
city-america-asuncion = Asunción
city-america-bogota = Bogotá
city-america-argentina-buenos-aires = Buenos Aires
city-america-cancun = Cancún
city-america-caracas = Caracas
city-america-chicago = Chicago
city-america-costa-rica = Costa Rica
city-america-denver = Denver
city-america-edmonton = Edmonton
city-america-guatemala = Guatemala
city-america-guayaquil = Guayaquil
city-america-halifax = Halifax
city-america-havana = Havanna
city-america-jamaica = Jamaika
city-america-la-paz = La Paz
city-america-lima = Lima
city-america-los-angeles = Los Angeles
city-america-mexico-city = Mexiko-Stadt
city-america-montevideo = Montevideo
city-america-new-york = New York
city-america-panama = Panama
city-america-phoenix = Phoenix
city-america-puerto-rico = Puerto Rico
city-america-regina = Regina
city-america-santiago = Santiago
city-america-santo-domingo = Santo Domingo
city-america-sao-paulo = São Paulo
city-america-st-johns = St. John's
city-america-tijuana = Tijuana
city-america-toronto = Toronto
city-america-vancouver = Vancouver
city-america-winnipeg = Winnipeg
city-asia-almaty = Almaty
city-asia-amman = Amman
city-asia-baghdad = Bagdad
city-asia-baku = Baku
city-asia-bangkok = Bangkok
city-asia-beirut = Beirut
city-asia-colombo = Colombo
city-asia-dhaka = Dhaka
city-asia-dubai = Dubai
city-asia-ho-chi-minh = Ho-Chi-Minh-Stadt
city-asia-hong-kong = Hongkong
city-asia-jakarta = Jakarta
city-asia-jerusalem = Jerusalem
city-asia-kabul = Kabul
city-asia-karachi = Karatschi
city-asia-kathmandu = Kathmandu
city-asia-kolkata = Kolkata
city-asia-kuala-lumpur = Kuala Lumpur
city-asia-manila = Manila
city-asia-novosibirsk = Nowosibirsk
city-asia-qatar = Katar
city-asia-riyadh = Riad
city-asia-seoul = Seoul
city-asia-shanghai = Shanghai
city-asia-singapore = Singapur
city-asia-taipei = Taipeh
city-asia-tashkent = Taschkent
city-asia-tbilisi = Tiflis
city-asia-tehran = Teheran
city-asia-tokyo = Tokio
city-asia-ulaanbaatar = Ulaanbaatar
city-asia-vladivostok = Wladiwostok
city-asia-yangon = Rangun
city-asia-yekaterinburg = Jekaterinburg
city-asia-yerevan = Jerewan
city-africa-abidjan = Abidjan
city-africa-accra = Accra
city-australia-adelaide = Adelaide
city-africa-algiers = Algier
city-pacific-auckland = Auckland
city-australia-brisbane = Brisbane
city-africa-cairo = Kairo
city-africa-casablanca = Casablanca
city-africa-dakar = Dakar
city-australia-darwin = Darwin
city-pacific-fiji = Fidschi
city-australia-hobart = Hobart
city-pacific-honolulu = Honolulu
city-africa-johannesburg = Johannesburg
city-africa-lagos = Lagos
city-indian-mauritius = Mauritius
city-australia-melbourne = Melbourne
city-africa-nairobi = Nairobi
city-pacific-noumea = Nouméa
city-australia-perth = Perth
city-indian-reunion = Réunion
city-australia-sydney = Sydney
city-pacific-tahiti = Tahiti
city-africa-tunis = Tunis
city-etc-utc = UTC

palette-green = Grün
palette-slate = Schiefer
palette-walnut = Walnuss

local-player = Lokaler Spieler
player-locked = Erst beenden
temporary-guest = Ohne Speichern
player-active = Aktiv
player-loading = Lädt…

share-title = An Lichess senden
share-ask = Am Ende fragen
share-always = Immer
broadcast-sign-in = Übertragung erlauben
broadcast-scope = Erneut anmelden und das Bearbeiten von Lichess-Studien erlauben?
broadcast-live = Lichess-Übertragung
broadcast-warning = Alle mit dem Link sehen Namen und Züge.
broadcast-start = Übertragen
broadcast-stop = Übertragung beenden
share-includes = Mit Namen und Trainerkommentaren
share-enable = Künftige Partien automatisch senden?
share-warning = Alle mit dem Link können Namen und Trainerkommentare lesen.
share-confirm = Partie senden?
share-send = Senden
share-sending = Sende…
share-sent = Partie gesendet
share-invalid = Wähle eine beendete lokale Partie.
share-unavailable = Partie konnte nicht gelesen werden.
share-not-saved = Sendeeinstellung konnte nicht gespeichert werden.
share-moves = { $n } Züge
vintage-about-cmking05o = ChessMachine DR The King 0.5 (June) (ARM), aus Ihrem ROM
vintage-about-cmking05 = ChessMachine DR The King 0.5 (ARM), aus Ihrem ROM
vintage-about-cmking10 = ChessMachine DR The King 1.0 (ARM), aus Ihrem ROM
vintage-about-cmking20 = ChessMachine DR The King 2.0 (ARM), aus Ihrem ROM
vintage-about-cmking220 = ChessMachine DR The King 2.20 (ARM), aus Ihrem ROM
vintage-about-cmking254 = ChessMachine DR The King 2.54 (ARM), aus Ihrem ROM
vintage-about-cmtking220 = ChessMachine DR The King 2.20 Tasc R30 (ARM), aus Ihrem ROM
vintage-about-cmtking223 = ChessMachine DR The King 2.23 Tasc R30 (ARM), aus Ihrem ROM
vintage-about-cmtking250 = ChessMachine DR The King 2.50 Tasc R30 (ARM), aus Ihrem ROM
vintage-about-cmsrisc103 = ChessMachine DR The King 1.99 Saitek RISC 2500 1.03 (ARM), aus Ihrem ROM
vintage-about-cmsrisc104 = ChessMachine DR The King 1.99 Saitek RISC 2500 1.04 (ARM), aus Ihrem ROM
vintage-about-cmmontreux = ChessMachine DR The King 2.1 Mephisto Montreux (ARM), aus Ihrem ROM
vintage-about-cmmrisc0 = ChessMachine DR Rebel 0.20 Mephisto RISC 1.0 (ARM), aus Ihrem ROM
vintage-about-cmmrisc1 = ChessMachine DR Rebel 0.21 Mephisto RISC 1.2 (ARM), aus Ihrem ROM
vintage-about-cmmrisc2 = ChessMachine DR Rebel 2.31 Mephisto RISC II (ARM), aus Ihrem ROM
vintage-about-cmgideon17 = ChessMachine DR Gideon 1.7 (ARM), aus Ihrem ROM
vintage-about-cmgideon21 = ChessMachine DR Gideon 2.1 (ARM), aus Ihrem ROM
vintage-about-cmgide21n = ChessMachine DR Gideon 2.1+ (1 MiB) (ARM), aus Ihrem ROM
vintage-about-cmgideon30 = ChessMachine DR Gideon 3.0 (ARM), aus Ihrem ROM
vintage-about-cmgideon31 = ChessMachine DR Gideon 3.1 Madrid (ARM), aus Ihrem ROM
vintage-about-c7010 = Videopac C7010 Chess Module (Z80), aus Ihrem ROM
vintage-about-vicsarg2 = VIC-20 Sargon II (6502), aus Ihrem ROM
vintage-about-a8chess = Atari 800 Chess (6502), aus Ihrem ROM
vintage-about-a8comp = Atari 800 Computer Chess (6502), aus Ihrem ROM
vintage-about-schach = Channel F Schach (F8), aus Ihrem ROM
vintage-about-zx1k = ZX81 1K ZX Chess (Z80), aus Ihrem ROM
vintage-about-zx1ks = ZX81 1K ZX Chess (Sinclair) (Z80), aus Ihrem ROM
vintage-about-supchesss = ZX81 Super Chess (Softsync) (Z80), aus Ihrem ROM
vintage-about-supchess = ZX81 Super Chess (Z80), aus Ihrem ROM
vintage-about-aqchess = Aquarius Chess (Z80), aus Ihrem ROM
vintage-about-zxchess1 = ZX81 ZX Chess I (Z80), aus Ihrem ROM
vintage-about-zxchess2i = ZX81 ZX Chess II (I.P.S.) (Z80), aus Ihrem ROM
vintage-about-zxchess2im = ZX81 ZX Chess II (Improved) (Z80), aus Ihrem ROM
vintage-about-zxchess2 = ZX81 ZX Chess II (Z80), aus Ihrem ROM
vintage-about-zxchess = ZX81 Chess (Z80), aus Ihrem ROM
vintage-about-zxchessmg = ZX81 Chess (Mikro-Gen) (Z80), aus Ihrem ROM
vintage-about-zxchessmgo = ZX81 Chess (Orange) (Z80), aus Ihrem ROM
vintage-about-zxchesstx = ZX81 Chess (Timex) (Z80), aus Ihrem ROM
vintage-about-zxchessty = ZX81 Chess (Typed) (Z80), aus Ihrem ROM
vintage-about-spechess = ZX Spectrum Chess (Z80), aus Ihrem ROM
vintage-about-m5chess = Sord M5 Masterchess (Z80), aus Ihrem ROM
vintage-about-msxchess = MSX Computer Chess (Z80), aus Ihrem ROM
vintage-about-segachss = Master System Sega Chess (Z80), aus Ihrem ROM
vintage-about-comchess = Atari 2600 Computer Chess (prototype) (6502), aus Ihrem ROM
vintage-about-videochs = Atari 2600 Video Chess (6502), aus Ihrem ROM
vintage-about-videochse = Atari 2600 Video Chess (PAL) (6502), aus Ihrem ROM
vintage-about-videochse1 = Atari 2600 Video Chess (PAL, set 2) (6502), aus Ihrem ROM
