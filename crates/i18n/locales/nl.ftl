### FemtoChess's texts in Dutch (nl), translated from the English reference (en.ftl).
###
### Register: the formal "u" and "uw" everywhere ("Kies uw netwerk"); imperatives in the plain
### stem form, as Dutch formal speech writes them ("Scan met uw telefoon").
### Quotation marks: “…”. No space before ":", "?", "!" nor "%"; dates and months in lower case
### ("wo 16 dec", "woensdag 16 december"), as Dutch writes them.
### Chess terms: partij, zet, bedenktijd (the clock setting), klok (the clock itself),
### openingsboek, remise, mat, pat, schaak, opgeven/opgave, rokade (korte/lange), en passant,
### promotie (promoveren tot), stelling, beginstelling, aan zet; Koning, Dame, Toren, Loper,
### Paard, Pion; wit/zwart in lower case inside sentences. Tip for a hint; Instellingen.
### Other terms: engine (a chess program), bord (the e-board), SD-kaart and "kaart" for short,
### niveau (a level), rating (a player's), knopen (search nodes), diepte (search depth),
### Met rating / Zonder rating (Lichess rated / casual), Lichess-AI, uit uw ROM (vintage).
### PicoChess's mode names stay as PicoChess's Dutch users know them (Kibitz, Ponder, Remote,
### Brain, Training).

## Startup

boot-tables = Eindspeldatabases lezen
boot-engine = Engine starten
boot-openings = Openingen laden
boot-roms = ROM’s controleren

## Words used on many screens

# The player's name on the game screen, opposite the opponent's: a lone formal "U" reads oddly
# as a name.
you = Speler
white = Wit
black = Zwart
random = Willekeurig
start = Start
cancel = Annuleren
panel-open = Bedieningspaneel
panel-local = Lokale bediening
panel-web = Webbediening
panel-guided = Begeleid spel
panel-confirm = Kopie resetten?
panel-more = Meer toetsen
panel-yes = Bevestigen
panel-reset = Resetten
panel-starting = Starten…
panel-failed = Niet beschikbaar
key-info = Info
key-level = Niveau
key-sound = Geluid
key-go = Start
key-back = Terug
key-forward = Verder
key-restore = Herstellen
key-colour = Kleur
key-verify = Controle
key-easy = Eenvoudig
key-mate = Mat
key-referee = Arbiter
key-sound-info = Info / Geluid
key-display = Scherm
key-left = −
key-right = +
key-yes = Ja
key-no = Nee
key-best = Beste zet
key-priority = Prioriteit
key-duo = Duo
key-book = Boek
key-moves = Zetten
key-list = Lijst
key-board = Bord
pair-tab = Duo
pair-game = Twee spelers
pair-detail = Speel beide kleuren op het bord.
cast-off = Uitzenden
cast-on = Live aan
rom-import = ROM-import
rom-fetch = Downloaden naar SD-kaart
rom-install = Programma’s installeren
rom-cancelled = Import geannuleerd
rom-invalid = Geen geldige volledige set
rom-large = Archieflimiet overschreden
rom-failed = Download onderbroken
rom-finished = Import voltooid
rom-existing = al aanwezig
rom-hide = Verbergen
close = Sluiten
# Takes the last move back: PicoChess's "zet terug".
undo = Zet terug
set-up = Opzetten
try-again = Opnieuw proberen
new-game = Nieuwe partij
accept = Accepteren
decline = Weigeren
forget = Vergeten
never = Nooit
setting-chosen = { $name }: { $value }
level = Niveau { $level }

## Home

home = Home
play-card = Spelen
or-set-up = of zet de stukken op
analyse = Analyseren
online = Online
puzzles = Puzzels
openings = Openingen
openings-detail = Om te leren
settings-tile = Opties
settings-detail = Wi-Fi, stem…
no-gaia = Geen Gaia

## The recorded games of the card, replayed on the screen and on the board

games-title = Partijen
games-detail = Naspelen
games-played = Hier gespeeld
games-files = PGN-bestanden
several-games = Meerdere partijen
unreadable-game = Onleesbaar
more-games = Meer tonen
no-games-played = Nog geen partij op de kaart bewaard.
no-games-files = Kopieer PGN-bestanden naar de map “games” van de kaart om ze hier te vinden.
replay = Naspelen
replay-cut = De rest van de partij is onleesbaar.
replay-set-up = Zet deze stelling op
replay-set-up-note = Het naspelen begint zodra de stukken goed staan.
replay-play = Speel deze zet
replay-end = Einde van de partij
take-over = Vanaf hier verder spelen
game-date = { $day } { $month } { $year }

## The puzzles (Lichess's, from the card)

puzzles-missing = Ontbreken
puzzle-theme = Thema
puzzle-any = Van alles wat
puzzle-any-about = Alle thema's, zoals ze komen
puzzle-mates = Mats
puzzle-tactics = Tactiek
puzzle-stages = Fasen van de partij
puzzle-level = Niveau
puzzle-easier = Lichter
puzzle-mine = Mijn niveau
puzzle-harder = Zwaarder
puzzle-pieces = Stukken op het bord
puzzle-pieces-any = Onbeperkt
puzzle-pieces-few = Hooguit 10
puzzle-none = Geen op de kaart: wijzig thema, niveau of stukken.
puzzle-set-up = Zet de puzzel op
puzzle-another = Een andere
puzzle-white-played = Wit speelde
puzzle-black-played = Zwart speelde
puzzle-find = Vind de beste zet en speel hem op het bord.
puzzle-look = Kijk naar dit stuk.
puzzle-solution = Oplossing
puzzle-wrong = Niet deze zet
puzzle-wrong-text = Neem hem terug en zoek verder.
puzzle-right = Goed! Het antwoord
puzzle-solved = Opgelost
puzzle-over = Klaar
puzzle-rated = Rating { $rating }
puzzle-streak = { $count } op rij
puzzle-next = Volgende
theme-mate-in-1 = Mat in 1
theme-mate-in-1-about = Eén zet is genoeg
theme-mate-in-2 = Mat in 2
theme-mate-in-2-about = Twee zetten, wat er ook komt
theme-mate-in-3 = Mat in 3
theme-mate-in-3-about = Drie zetten, wat er ook komt
theme-mate-in-4 = Mat in 4
theme-mate-in-4-about = Vier zetten diep
theme-mate-in-5 = Mat in 5 of meer
theme-mate-in-5-about = Een lang gedwongen mat
theme-back-rank-mate = Mat op de onderste rij
theme-back-rank-mate-about = De koning zit op zijn rij vast
theme-smothered-mate = Stikmat
theme-smothered-mate-about = Een paard geeft mat
theme-fork = Vork
theme-fork-about = Eén stuk valt er twee aan
theme-pin = Penning
theme-pin-about = Een stuk dat niet weg kan
theme-skewer = Spies
theme-skewer-about = Het betere stuk staat vooraan
theme-discovered-attack = Aftrekaanval
theme-discovered-attack-about = Een stuk maakt de lijn vrij
theme-double-check = Dubbelschaak
theme-double-check-about = Twee stukken geven schaak
theme-deflection = Afleiding
theme-deflection-about = Lok een verdediger weg
theme-attraction = Lokzet
theme-attraction-about = Lok een stuk naar een slecht veld
theme-sacrifice = Offer
theme-sacrifice-about = Geef materiaal en win meer
theme-hanging-piece = Ongedekt stuk
theme-hanging-piece-about = Een stuk zonder dekking
theme-trapped-piece = Ingesloten stuk
theme-trapped-piece-about = Een stuk zonder uitweg
theme-capturing-defender = Verdediger slaan
theme-capturing-defender-about = Haal de dekking weg
theme-clearance = Ontruiming
theme-clearance-about = Maak een veld of lijn vrij
theme-intermezzo = Tussenzet
theme-intermezzo-about = Eerst een sterkere zet
theme-x-ray-attack = Röntgenaanval
theme-x-ray-attack-about = Aanval door een stuk heen
theme-advanced-pawn = Ver opgerukte pion
theme-advanced-pawn-about = Een pion dicht bij promotie
theme-promotion = Promotie
theme-promotion-about = Een pion wordt een stuk
theme-kingside-attack = Koningsaanval
theme-kingside-attack-about = Tegen de gerokeerde koning
theme-quiet-move = Stille zet
theme-quiet-move-about = Geen schaak of slag, toch sterk
theme-defensive-move = Verdedigende zet
theme-defensive-move-about = De zet die standhoudt
theme-zugzwang = Zetdwang
theme-zugzwang-about = Elke zet maakt het erger
theme-opening = Opening
theme-opening-about = De eerste zetten
theme-middlegame = Middenspel
theme-middlegame-about = Met dames en stukken
theme-endgame = Eindspel
theme-endgame-about = Met weinig stukken
theme-pawn-endgame = Pionneneindspel
theme-pawn-endgame-about = Alleen koningen en pionnen
theme-knight-endgame = Paardeneindspel
theme-knight-endgame-about = Paarden en pionnen
theme-bishop-endgame = Lopereindspel
theme-bishop-endgame-about = Lopers en pionnen
theme-rook-endgame = Toreneindspel
theme-rook-endgame-about = Torens en pionnen
theme-queen-endgame = Dame-eindspel
theme-queen-endgame-about = Dames en pionnen

## The openings: a repertoire trained on the board, line by line

repertoire = Repertoire
repertoire-known =
    { $count ->
        [one] { $known } van { $count } variant
       *[other] { $known } van { $count } varianten
    }
repertoire-new = Nieuw
repertoire-books = Boeken
repertoire-no-files = Kopieer PGN-bestanden naar de map ‘repertoires’ op de kaart, of kies een openingsboek.
repertoire-no-line = Geen zet voor deze kant.
repertoire-unreadable = Onleesbaar: kies een ander.
opening-side = U speelt
opening-moves = Uw zetten
opening-from-memory = Uit het hoofd
opening-show = Tonen
opening-set-up = Zet de stukken op
opening-next-set-up = Volgende variant
opening-from-start = De variant begint bij de eerste zet.
opening-back-reply = Terug naar zet { $number }: een ander antwoord.
opening-back-move = Terug naar zet { $number }: een andere zet van u.
opening-your-move = U bent aan zet
opening-other = Deze keer niet deze: een andere zet.
opening-wrong = Niet in het repertoire
opening-leave = Variant verlaten
opening-done = Variant klaar
opening-missed = { $count } gemist
opening-again = Deze variant komt terug.
opening-play-on = Doorspelen
opening-next = Volgende

## The set-up screen (no game in progress), and a game a power cut interrupted

set-up-title = Zet de stukken op
set-up-hint =
    Beginstelling: u speelt met wit.
    Omgedraaid: u speelt met zwart.
board-disconnected = Bord losgekoppeld
board-lost-set-up =
    Bord losgekoppeld.
    Sluit het aan om te spelen.
interrupted-title = Onderbroken partij
interrupted-hint = Zet deze stelling op om verder te spelen, of:
resume = Hervatten
interrupted-detail =
    Zet { $move } · u speelt met { $side ->
        [white] wit
       *[black] zwart
    }
set-up-a-position-button = Stelling opzetten

## New game

# "Nieuwe partij" does not fit the title's room (about 190 px); "Nieuw spel" does.
new-game-title = Nieuw spel
human-like = Menselijk
strong = Sterk
vintage = Vintage
elo = Elo
# Under Maia's Elo, in about 100 px at 20 px: the player's own rating ("Uw rating 1720" does
# not fit).
you-rated = uw { $elo }
gaia-about = De engine van Jean-François Romang en David Rabel, op volle sterkte
rom-missing = De ROM staat niet op de kaart: voeg de uwe toe met de FemtoChess-installer
vintage-module = Module · { $name }
vintage-no-module = Geen module
vintage-level = Niveau { $level } · { $pace }
vintage-pace-seconds-a-move = { $seconds } s per zet
vintage-pace-minutes-a-move = { $minutes } min per zet
vintage-pace-minutes-a-game = { $minutes } min per partij
vintage-pace-moves-in-hours =
    { $moves ->
        [one] { $moves } zet
       *[other] { $moves } zetten
    } in { $hours } uur
vintage-pace-moves-in-minutes =
    { $moves ->
        [one] { $moves } zet
       *[other] { $moves } zetten
    } in { $minutes } min

## The clock screen

clock = Bedenktijd
per-move = Per zet
depth = Diepte
nodes = Knopen
a-move = per zet
depth-unit = diepte
nodes-unit = knopen
clock-mode-game = Partij
clock-mode-tournament = Toern.
clock-mode-move = Per zet
clock-mode-depth = Diepte
clock-mode-nodes = Knopen
cadence-depth = diepte { $depth }
cadence-nodes = knopen { $nodes }

## The player's own time controls

custom = Eigen
custom-clock = Eigen speeltempo
field-minutes = Minuten
field-increment = Toeslag
field-moves = Zetten
field-then = Dan
unit-minutes = min
unit-seconds = s
custom-exactly = Precies
custom-on-average = Gemiddeld
custom-game = Elk { $minutes } min, plus { $increment } s per zet
custom-sudden = Elk { $minutes } min voor de hele partij
custom-tournament = { $moves } zetten in { $minutes } min, dan { $then } min
custom-tournament-increment = { $moves } zetten in { $minutes } min, dan { $then } min, plus { $increment } s per zet
custom-exact = { $seconds } s per zet, nooit meer
custom-average = Ongeveer { $seconds } s per zet: meer als het moeilijk is, anders minder
custom-depth = De tegenstander kijkt { $depth } halve zetten vooruit, zonder klok
custom-nodes = De tegenstander bekijkt { $nodes } stellingen per zet, zonder klok
custom-use = Kies { $clock }

## The vintage machines' picker

recent = Recent
strength = Sterkte
maker = Fabrikant
near = rond
by-year = per jaar
other-makers = Overige
not-affiliated = Namen en merken behoren toe aan hun eigenaren; FemtoChess is niet aan hen verbonden.
no-recent = Hier verschijnen de computers die u kiest; met een ster blijft er een staan.
recommended = aanbevolen
on-card = { $count } op de kaart
maker-programs =
    { $count ->
        [one] { $count } programma
       *[other] { $count } programma's
    }
maker-programs-on-card =
    { $count ->
        [0] geen op de kaart
       *[other] { $count } op de kaart
    }
not-on-card = Niet op de kaart · { $count }

## The set-up screen: the link to the e-board

link-waiting-on-device = Wachten op het bord aan de USB-A-poort…
link-waiting-on-device-or-bluetooth = Wachten op het bord aan de USB-A-poort of via Bluetooth…
link-waiting-on = Wachten op het bord via { $port }…
link-connected = Bord: { $name }
link-lost = Bord losgekoppeld: { $why }
link-unplugged = Bord losgekoppeld
link-unanswered = Het bord antwoordt nog niet
link-not-supported = Dit bord wordt nog niet ondersteund

## The game

to-move = aan zet
you-play-white = U speelt met wit
you-play-black = U speelt met zwart
you-played = U speelde · zet { $move }
played = { $who } speelde · zet { $move }
thinking = { $who } denkt na…
engine-lost = { $who } antwoordt niet…
engine-taking-up = { $who } neemt de partij door…
engine-other-game = { $who } kan niet verder
note-taken-back =
    { $count ->
        [one] Eén zet teruggenomen
       *[other] { $count } zetten teruggenomen
    }
note-other-move-accepted = Uw zet voor de engine is aangenomen
note-board-fixed = Bord in orde
note-board-back = Bord verbonden
note-game-resumed = Partij hervat
board-lost = Bord losgekoppeld: de klok wacht
board-lost-online = Bord losgekoppeld: uw klok loopt
game-end-checkmate = Mat
game-end-stalemate = Pat
game-end-insufficient-material = Onvoldoende materiaal
game-end-timeout = Tijdoverschrijding
game-end-resignation = Opgave
game-end-abandoned = Verlaten
game-end-draw = Remise
game-end-aborted = Partij afgebroken
outcome-draw = remise
outcome-you-win = u wint
outcome-you-lose = u verliest
plays = { $who } speelt
clocks-paused = Klokken staan stil
undo-my-move = Mijn zet terugnemen
fix-the-board = Corrigeer het bord
put = Plaats
clear = Verwijder
fix-the-board-hint = Of zet een eerdere stelling van de partij op om zetten terug te nemen.

## The engine's move said in words: "Knight f6", "d takes e5", "Castles kingside"

piece-pawn = Pion
piece-knight = Paard
piece-bishop = Loper
piece-rook = Toren
piece-queen = Dame
piece-king = Koning
spoken-castles-kingside = Korte rokade
spoken-castles-queenside = Lange rokade
spoken-pawn-takes = { $file } slaat { $square }
spoken-piece-takes = { $piece } slaat { $square }
spoken-piece-moves = { $piece } { $square }
spoken-promotes =
    , promoveert tot { $piece ->
        [queen] dame
        [rook] toren
        [bishop] loper
       *[knight] paard
    }
spoken-check = , schaak
spoken-checkmate = , mat

## Position setup

set-up-position = Stelling opzetten
to-move-label = Aan zet
castling = Rokade
flip = Bord draaien
setup-hint = Zet de stukken op het bord.
position-empty-board = Het bord is leeg
position-missing-king = Er ontbreekt een koning
position-too-many-kings = Te veel koningen
position-pawns-on-backrank = Er staat een pion op de eerste of laatste rij
position-opposite-check = De kant die niet aan zet is, staat schaak
position-impossible-check = Dit schaak is onmogelijk
position-too-much-material = Te veel stukken
position-illegal = Deze stelling is niet legaal

## The game's other actions

move-now = Nu zetten
switch-sides = Van kant wisselen
takes-white = { $who } neemt wit
takes-black = { $who } neemt zwart
switch-back = Terugwisselen
now-white = U hebt nu wit
now-black = U hebt nu zwart
set-up-detail = Zoals op het bord
sides-switched-white = De speler neemt vanaf hier wit.
sides-switched-black = De speler neemt vanaf hier zwart.

## A phone app on the board

phone-app = Telefoonapp
phone-app-connected = Verbonden
app-asks = De app vraagt
phone-hint = Speel op het bord: de app volgt.
phone-lights = De lampjes van het bord, hier weergegeven.

## Gaia watching, and the hint

hint = Tip
hint-move = Tip: { $move }
analysis = Analyse
play = Spelen
mode = Modus
best-move = Beste zet van Gaia
white-to-move = Wit aan zet
black-to-move = Zwart aan zet
depth-value = diepte { $depth }
thinking-short = denkt na…
lichess-cloud = Lichess-cloud
players = Spelers
games =
    { $count ->
        [one] { $count } partij
       *[other] { $count } partijen
    }
percent = { $percent }%

## Lichess

signed-in = Aangemeld
signed-in-as = Aangemeld als { $user }
scan = Scan met uw telefoon
scan-hint = Geef daarna toestemming op Lichess. Zelfde Wi-Fi als het bord.
checking = Verbinden met Lichess…
not-signed-in = Niet aangemeld
sign-in = Aanmelden
sign-out = Afmelden
cannot-sign-in = Aanmelden mislukt
ready-online = Dit bord kan op Lichess spelen.
or-open = PC: { $address }
lichess-denied = Toegang geweigerd op Lichess.
lichess-no-network = Het bord heeft geen netwerk.
lichess-unreachable = Lichess is niet bereikbaar.
lichess-limited = Te veel verzoeken aan Lichess. Probeer het over { $minutes } min opnieuw.
lichess-unexpected = Onverwacht antwoord van Lichess.
lichess-expired = De aanmelding is niet meer geldig.
lichess-no-page = De aanmeldpagina kon niet openen: { $detail }
lichess-not-kept = De aanmelding kon niet bewaard worden: { $detail }
lichess-refused = Lichess: { $detail }
lichess-ai = Lichess-AI
lichess-ai-level = Lichess-AI niveau { $level }
ai-level = AI-niveau { $level }
casual = Zonder rating
rated = Met rating
no-engine-help = Geen hulp van engines als u online speelt.
looking = Op zoek naar een tegenstander
starting = De partij begint
anonymous = Anoniem
offer-draw = Remise aanbieden
accept-draw = Remise aannemen
draw-offered = Uw tegenstander biedt remise aan
opponent-gone = Uw tegenstander is vertrokken
resign = Opgeven
confirm-resign = Opgeven?
confirm-resign-hint = Tik nogmaals om op te geven
abort = Afbreken
claim-victory = Winst opeisen
claim-hint = Tegenstander weg: eis de winst op
reconnecting = Verbinding verbroken, herstellen…
# The title of a challenge received: a noun.
challenge = Uitdaging
random-colours = Willekeurige kleuren
your-clock = Uw klok: { $clock }
speed-ultra-bullet = UltraBullet
speed-bullet = Bullet
speed-blitz = Blitz
speed-rapid = Rapid
speed-classical = Klassiek

## Settings

playing-profiles = Speelprofielen
playing-profile = Profiel
profile-save = Als nieuw profiel opslaan
profile-missing = Niet beschikbaar
profile-failed = Opslaan op kaart mislukt
profile-edit = Instellingen wijzigen
profile-rename = Hernoemen
profile-copy = Dupliceren
profile-use = Profiel gebruiken
profile-keep = Opslaan
profile-engine = Tegenstander
profile-module = Module
profile-auto = Automatisch
profile-colour = Kleur
profile-taken = Naam al in gebruik
profile-space = Spatie
profile-erase = Wis
profile-letters = ABC
profile-digits = 123
profile-shift = Shift
settings = Instellingen
maias-time = Bedenktijd van Maia
human-time = Zoals een mens, naar de klok
instant = Direct
vintage-time = Vintage computers
vintage-live = Altijd aan, denkt ook in uw tijd
vintage-real = Originele snelheid, uit in uw tijd
vintage-fast = Zo snel mogelijk
your-rating = Uw rating
rating-lichess =
    Lichess { $pool ->
        [bullet] Bullet
        [blitz] Blitz
        [classical] Klassiek
       *[rapid] Rapid
    } { $elo }
rating-maia = Niveau van Maia
rating-from-lichess =
    Uw Lichess-rating: { $pool ->
        [bullet] Bullet
        [blitz] Blitz
        [classical] Klassiek
       *[rapid] Rapid
    }
rating-settling =
    { $games ->
        [one] 1 partij
       *[other] { $games } partijen
    } · nog onzeker
rating-games = Uit uw partijen: { $games }
rating-beside = Uit uw partijen: { $elo }
rating-set = Met de hand ingesteld
rating-none = Na een partij tegen Maia
rating-start-over = Opnieuw
rating-sure = Wissen?
rating-from = Waar hij vandaan komt
rating-automatic = Automatisch
rating-by-hand = Met de hand
maia-as-set = Vast
maia-follows = Volgt mij
your-level = uw niveau
result-won = gewonnen
result-drawn = remise
result-lost = verloren
not-counted =
    Telt niet: { $why ->
        [guest] gast
        [hint] tip
        [takeback] teruggenomen
        [sides] kant gewisseld
        [now] directe zet
        [position] stelling
       *[short] te kort
    }
guest = Gast
guest-plays = Een gast speelt
guest-detail = Uw rating blijft gelijk
who-played = Wie speelde deze partij?
who-played-detail = Die van een gast telt niet mee
who-me = Ik
who-guest = Een gast
kept-unused = { $choice } · { $why }

## Settings › Language

language = Taal
language-in-use = In gebruik
language-name-en = Engels
language-name-fr = Frans
language-name-de = Duits
language-name-nl = Nederlands
language-name-es = Spaans
language-name-it = Italiaans

## Settings › Mode (PicoChess's modes)

mode-normal = Normaal
mode-pgn-replay = PGN naspelen
mode-analysis = Analyse
mode-kibitz = Kibitz
mode-observe = Observeren
mode-ponder = Ponder
mode-training = Training
mode-remote = Remote
mode-brain = Brain
mode-unavailable = { $mode }: nog niet beschikbaar
mode-needs-gaia = { $mode }: vereist Gaia op de kaart

## Settings › Tutor, the tutor's screen, its news and its comments in the saved game

tutor = Tutor
tutor-level-off = Uit
tutor-level-mistakes = Uw fouten
tutor-level-players = Fouten en spelers
tutor-about-off = Niets gezegd, niets genoteerd
tutor-about-mistakes = ? en ?? stoppen de partij
tutor-about-players = En wat spelers van uw rating spelen
tutor-in-use = In gebruik
tutor-row-no-gaia = vereist Gaia
tutor-row-no-room = onvoldoende geheugen
tutor-row-tree-only = alleen openingen
tutor-notice-no-gaia = Tutor: geen oordeel zonder Gaia
tutor-notice-no-room = Tutor: onvoldoende geheugen
tutor-notice-tree-only = Tutor: spelers alleen in de opening
tutor-blunder = Blunder
tutor-mistake = Fout
tutor-dubious = Twijfelachtige zet
tutor-allows-mate = laat mat toe
tutor-misses-mate = mist een mat
tutor-loses-queen = verliest de dame
tutor-loses-rook = verliest een toren
tutor-loses-exchange = verliest de kwaliteit
tutor-loses-piece = verliest een stuk
tutor-loses-pawn = verliest een pion
tutor-loses-advantage = geeft uw voordeel weg
tutor-better-move = er was een betere zet
tutor-threat = Dreiging { $move }
tutor-better = Beter { $move }
tutor-players-share = { $percent } van de { $rating }-spelers speelt dit
tutor-take-back = Zet terug
tutor-keep = Houden
tutor-pgn-better = Beter: { $move } ({ $eval })

## Settings › Sound and voice

sound-and-voice = Geluid en stem
sounds = Geluiden
sounds-off = Uit
voice-off = Uit
voice = Stem
voice-in-use = In gebruik
no-voices = Geen in deze taal op de kaart
moves-said = Zetten uitspreken
essential = Essentieel
all = Alle
man = Man
woman = Vrouw
opponents = Tegenstander
both-sides = Beide
try-voice = Luister
no-voice = geen stem

## Settings › Opening book

opening-book = Openingsboek
no-book = Geen boek
not-for-maia = niet voor Maia
no-books-on-card = Geen boeken op de kaart

## Settings › Computer engine

computer-engine = Engine op computer
board-only = Alleen dit bord
in-use = In gebruik
in-use-not-found = In gebruik · nu niet gevonden
paired = Gekoppeld
tap-to-pair = Tik om te koppelen
tap-to-pair-again = Tik om opnieuw te koppelen
pairing = Koppelen…
search-again = Opnieuw zoeken
no-computer = Start femtochess-bridge op een pc
pairing-code = Code { $code }
accept-on = Bevestig op { $computer }
tap-to-cancel = Tik om te annuleren
not-paired = Niet gekoppeld: { $why }
pairing-cancelled = geannuleerd
pairing-not-in-time = niet op tijd
pairing-refused = op de pc geweigerd
pairing-busy = de pc is bezet
pairing-not-found = niet gevonden
pairing-no-answer = geen antwoord
pairing-not-a-bridge = onbekend antwoord
pairing-old-bridge = werk femtochess-bridge bij
pairing-old-board = werk FemtoChess bij
pairing-not-kept = opslaan mislukt

## Settings › Wi-Fi

wifi = Wi-Fi
checking-wifi = Zoeken naar uw netwerk…
not-set-up = Niet ingesteld
no-network-in-range = Geen netwerk binnen bereik
setting-up = Instellen…
on-it = verbonden
connecting = Verbinden…
offline = Offline
wifi-connected = Verbonden
none-in-range = Geen van uw netwerken is binnen bereik.
wifi-why = Stel Wi-Fi in met uw telefoon om daarna zonder telefoon op Lichess te spelen.
set-up-a-network = Netwerk instellen
another-network = Ander netwerk
# "Hij": the phone of the line above.
scan-wifi-hint = Hij verbindt met het netwerk van het bord; daarna opent een pagina om het uwe te kiezen.
on-your-phone = Op uw telefoon
choose-on-phone = Kies uw netwerk op de pagina en typ het wachtwoord.
try-again-on-phone = Probeer het opnieuw op uw telefoon.
wrong-password = verkeerd wachtwoord
not-in-range = niet binnen bereik
no-address = geen adres van het netwerk
wifi-failed = { $ssid }: { $why }
connecting-to = Verbinden met “{ $ssid }”…
could-not-join = Verbinden met “{ $ssid }” mislukt: { $why }.
own-network = { $network } · wachtwoord { $password }
page-address = Geen pagina? Open { $address }

## Settings › FemtoChess Web

web-enable = Aan
web-allow = Toestaan
web-forget-network = Dit wifinetwerk vergeten? De webverbinding kan wegvallen.
web-sign-out = Afmelden bij dit Lichess-account?
web-forget-engine = Koppeling met deze computer verwijderen?
web-switch-engine = Deze engine in de volgende partij gebruiken?
web-disable = Uit
web-disable-pin = Pincode uit
web-stop = Web stoppen
web-pin-required = Pincode vereist
web-require-pin = Pincode vereisen
web-no-pin = Zonder pincode
web-pin-warning = Als Web aanstaat, kan iedereen op dit netwerk FemtoChess bedienen en je gegevens bekijken.
web-pin-not-saved = De instelling voor de pincode kon niet worden opgeslagen.
web-trusted = Alleen op een vertrouwd lokaal netwerk
web-paired = Gekoppeld
web-restart = Herstart om te koppelen

## Settings › Date and time, the time zones, the time set by hand, the clock at rest

date-and-time = Datum en tijd
time-zone = Tijdzone
time = Tijd
format-label = Notatie
# The big clock shown when the board is left alone.
screen-off = Scherm uitschakelen
clock-at-rest = Klokscherm
in-the-top-bar = In de bovenbalk
time-and-date = Tijd en datum
bar-off = Uit
from-network = via het netwerk
set-by-hand = handmatig ingesteld
not-set = nog niet ingesteld
time-not-set = Tijd nog niet ingesteld
sets-itself = Wordt ingesteld zodra Wi-Fi aan is
set-it-by-hand = Handmatig instellen
move-or-touch = Verzet een stuk of tik om te starten
set-the-time = Tijd instellen
set = Instellen
time-field-hour = Uur
time-field-minute = Min
time-field-day = Dag
time-field-month = Maand
time-field-year = Jaar
time-format-auto = 24 uur · volgens de taal
time-format-24 = 24 uur
time-format-12 = 12 uur
clock-at-rest-after = Na { $minutes } min · niet tijdens een partij
board-ready = Bord klaar · { $opponent } · { $cadence }
region-europe = Europa
region-americas = Amerika
region-asia = Azië
region-other = Overig
time-am = a.m.
time-pm = p.m.
# Same order as English: "wo 16 dec", "woensdag 16 december", "woensdag 16 december 2026".
date-short = { $weekday } { $day } { $month }
date-long = { $weekday } { $day } { $month }
date-full = { $weekday } { $day } { $month } { $year }
weekday-sunday = zondag
weekday-monday = maandag
weekday-tuesday = dinsdag
weekday-wednesday = woensdag
weekday-thursday = donderdag
weekday-friday = vrijdag
weekday-saturday = zaterdag
weekday-short-sunday = zo
weekday-short-monday = ma
weekday-short-tuesday = di
weekday-short-wednesday = wo
weekday-short-thursday = do
weekday-short-friday = vr
weekday-short-saturday = za
month-january = januari
month-february = februari
month-march = maart
month-april = april
month-may = mei
month-june = juni
month-july = juli
month-august = augustus
month-september = september
month-october = oktober
month-november = november
month-december = december
month-short-january = jan
month-short-february = feb
month-short-march = mrt
month-short-april = apr
month-short-may = mei
month-short-june = jun
month-short-july = jul
month-short-august = aug
month-short-september = sep
month-short-october = okt
month-short-november = nov
month-short-december = dec

## The voice commands: what the player says, at a touch of the microphone, and their settings

voice-commands = Spraakopdrachten
voice-commands-missing = Bestanden staan niet op de kaart
touch-to-speak = Tikken en spreken
touch-to-speak-about = De microfoon luistert na elke tik
after-femto = Na ‘Femto’
always-listening = Luistert altijd
later = Later
voice-commands-off = Uit
voice-commands-off-about = De microfoon blijft uit
what-to-say = Wat u kunt zeggen
say-a-move = Een zet
say-letters = De letters, zekerder
say-a-question = Een vraag
say-an-order = Een opdracht
touch-and-speak = Tikken en spreken
listening = Ik luister
may-say = ‘{ $one }’, ‘{ $two }’, ‘{ $three }’…
not-understood = Niet begrepen
try-radio = Probeer ‘{ $phrase }’, met de radiowoorden
which-move = { $first } of { $second }?
neither-move = Geen van beide
said-words = ‘{ $phrase }’
not-what-i-said = Nee, dat niet
resign-sure = De partij opgeven?
resign-yes = Ja, opgeven
draw-sure = Remise?
draw-yes = Ja, remise
yes-or-no = Zeg ‘{ $yes }’ of ‘{ $no }’
time-left = U hebt nog { $clock }
queens = Uw dame: { $yours } · de andere: { $theirs }

## Settings › Lend your voice, and the voice recorder's screens

voice-title = Uw stem uitlenen
voice-summary = Help FemtoChess spraak te begrijpen
voice-intro = FemtoChess leert gesproken zetten te begrijpen. Lees 89 korte regels voor: het duurt ongeveer tien minuten.
voice-restarts = Het apparaat herstart om op te nemen. De bestanden blijven op de SD-kaart: u stuurt ze zelf op.
voice-go-on = Doorgaan
voice-you = U
voice-native = Nederlands is uw moedertaal
voice-yes = Ja
voice-no = Nee
voice-age = Uw leeftijd
voice-age-1 = < 13
voice-age-2 = 13-17
voice-age-3 = 18-59
voice-age-4 = 60+
voice-gender = U bent (niet verplicht)
voice-woman = Vrouw
voice-man = Man
voice-skip = Overslaan
voice-next = Volgende
voice-agreement = Uw toestemming
voice-agree = Mijn opnamen worden gebruikt om de spraakherkenning van FemtoChess te trainen en te testen. Ik kan me bedenken: dan worden ze gewist.
voice-parent = Als ouder van wie voorleest ga ik akkoord dat deze opnamen worden gebruikt om de spraakherkenning van FemtoChess te trainen en te testen. Ik kan me bedenken.
voice-publish = Ze mogen ook worden gepubliceerd (CC BY 4.0)
voice-accept = Akkoord
voice-table = Het apparaat op tafel
voice-distance = Op 30 tot 50 cm afstand. Niet praten: het luistert naar de kamer.
voice-quiet = Niet praten, niet bewegen
voice-hint-1 = Eén woord tegelijk.
voice-hint-2 = Bijzondere zetten, dan opdrachten, zoals tegen iemand tegenover u.
voice-hint-3 = Zetten. "Foxtrot 3" is "foxtrot drie".
voice-hint-4 = Met "Femto" wordt het apparaat wakker.
voice-hint-5 = Lees deze tekst alsof u hem aan een vriend vertelt. Raak het scherm aan voor een pauze.
voice-hint-6 = Twintig seconden de kamer, zonder te praten of te bewegen.
voice-redo = Overdoen
voice-pause = Pauze
voice-paused = Pauze
voice-paused-text = U kunt het apparaat uitzetten en later verdergaan, via de instellingen.
voice-play = Schaken
voice-erase = Wissen
voice-erase-sure = Wissen?
voice-carry-on = Verder
voice-listen = Luisteren
voice-reviewing = Tik op een mislukte
voice-asked = Alles goed?
voice-stop = Stoppen
voice-again = Opnieuw
voice-all-good = Alles goed
voice-redo-red = Overdoen ({ $n })
voice-faint = te zacht
voice-too-loud = te hard
voice-short = erg kort
voice-thanks = Bedankt!
voice-on-card = { $size } MB, op de SD-kaart
voice-send = Zeg hallo op het forum. U krijgt een privébericht: antwoord met dit bestand, vanaf een computer.
voice-problem = De SD-kaart kon niet worden beschreven.

## Settings › Updates: the firmware's version, a new release, its download and its install

updates = Updates
updates-not-checked = { $version } · niet gecontroleerd
updates-checking = { $version } · controleren…
updates-up-to-date = { $version } · bijgewerkt
updates-available = Nieuw: { $release }
updates-downloading = Downloaden { $percent }
updates-ready = { $release } klaar om te installeren
updates-ready-files = Nieuwe bestanden klaar
updates-failed = { $version } · niet bijgewerkt
updates-notice = FemtoChess { $release } beschikbaar: Instellingen › Updates
updates-updated = Bijgewerkt naar FemtoChess { $version }
# Home, at the start: a file of the player's on the card could not be read whole.
files-damaged = Beschadigd, kopie bewaard: { $files }

crash-error = Crash bij de vorige start: { $message }
crash-frozen = Het apparaat reageerde niet meer en is herstart.
crash-unknown = De vorige start is gecrasht.
crash-report = Het crashrapport staat op de kaart: { $path }
crash-card-left-out = Gestart zonder de kaart te lezen. Herstart om te lezen.

updates-firmware = FemtoChess { $version }
updates-release = FemtoChess { $release } is beschikbaar
updates-text-not-checked = Nog niet gecontroleerd.
updates-text-checking = Zoeken naar een nieuwe versie…
updates-text-up-to-date = Bijgewerkt: versie { $release } is de nieuwste.
updates-text-available = U hebt { $version }. Er verandert niets tot u herstart.
updates-text-offered = Bijgewerkt. Nieuw in versie { $release }: vink aan wat u wilt toevoegen.
updates-downloading-release = FemtoChess { $release } downloaden
updates-progress = { $done } van { $total }
updates-ready-headline = FemtoChess { $release } is klaar
updates-text-ready = Het wordt geïnstalleerd als het bord herstart, in ongeveer een minuut: laat het bord aan tot het klaar is.
updates-ready-files-headline = De nieuwe bestanden staan op de kaart
updates-text-ready-files = Ze worden gebruikt zodra het bord herstart.
updates-installing = FemtoChess { $release } installeren
updates-text-installing = Het bord herstart om het te installeren. Laat het aan tot het klaar is.
updates-text-writing = Zet het bord niet uit. Het herstart vanzelf over ongeveer een minuut.
updates-firmware-row = Firmware { $version }
updates-files =
    { $count ->
        [one] { $count } bestand
       *[other] { $count } bestanden
    }
updates-withdrawn = Verwijderd
updates-removed =
    { $count ->
        [one] Eén bestand gaat van de kaart
       *[other] { $count } bestanden gaan van de kaart
    }
updates-check-now = Nu controleren
updates-download = { $size } downloaden
updates-restart-to-install = Herstarten en installeren
updates-restart-to-use = Herstarten
updates-after-the-game = Updates wachten tot de partij voorbij is.
megabytes = { $size } MB
update-failed-offline = De updateserver is niet bereikbaar: heeft de Wi-Fi toegang tot internet?
update-failed-server = De updateserver gaf een fout ({ $status }).
update-failed-signature = Deze versie is niet door FemtoChess ondertekend: geweigerd.
update-failed-manifest = De lijst met bestanden van deze versie is onleesbaar.
update-failed-later = Deze versie vraagt een nieuwere FemtoChess: installeer haar met de FemtoChess-installer.
update-failed-space = Te weinig ruimte op de kaart: { $needed } nodig, { $free } vrij.
update-failed-file = Een bestand was niet het juiste ({ $file }): er is niets veranderd.
update-failed-cut = De verbinding werd verbroken: er is niets veranderd.
update-failed-card = Er kon niet op de kaart worden geschreven.
update-failed-install = De nieuwe firmware kon niet worden geïnstalleerd.

## What the board asks on its squares, as notices

book-chosen = Boek: { $name }
book-chosen-not-for-maia = Boek: { $name } ({ not-for-maia })
maia-level-chosen = Maia speelt op { $elo } Elo
full-strength = Gaia speelt op volle sterkte
engine-chosen = Engine: { $name }
mode-chosen = Modus: { $mode }
switching-off = Uitschakelen
restarting = Herstarten

## Why what needs a part of the device is greyed: it has none, or the part did not start

part-absent-eboard = Geen bordaansluiting hier
part-absent-card = Geen SD-kaart
part-absent-ble = Geen Bluetooth op dit apparaat
part-absent-wifi = Geen Wi-Fi op dit apparaat
part-absent-audio-out = Geen geluid op dit apparaat
part-absent-microphone = Geen microfoon op dit apparaat
part-failed-eboard = Bordaansluiting niet gestart
part-failed-card = De SD-kaart kon niet worden gelezen
part-failed-ble = Bluetooth is niet gestart
part-failed-wifi = De radiomodule is niet gestart
part-failed-audio-out = De geluidschip is niet gestart
part-failed-microphone = De microfoons zijn niet gestart
part-absent-short-eboard = Geen bordaansluiting
part-absent-short-card = Geen kaart
part-absent-short-ble = Geen Bluetooth
part-absent-short-wifi = Geen Wi-Fi
part-absent-short-audio-out = Geen geluid
part-absent-short-microphone = Geen microfoon
part-failed-short-eboard = Bordpoort werkt niet
part-failed-short-card = Kaartfout
part-failed-short-ble = Bluetooth werkt niet
part-failed-short-wifi = Wi-Fi-fout
part-failed-short-audio-out = Geluid werkt niet
part-failed-short-microphone = Microfoons werken niet

## The phone's page on the board's own network, to choose a network (Wi-Fi set-up)

wifi-page-title = FemtoChess Wi-Fi
wifi-page-choose = Kies het netwerk dat uw bord moet gebruiken en typ daarna het wachtwoord.
wifi-page-choose-one = Kies een netwerk of typ de naam ervan.
wifi-page-none-seen = Het bord ziet geen netwerk: typ hieronder de naam ervan.
wifi-page-other = Ander netwerk
wifi-page-password = Wachtwoord
wifi-page-show = Wachtwoord tonen
wifi-page-join = Verbinden
wifi-page-keep-open = Houd deze pagina open.
wifi-page-done = U kunt deze pagina sluiten: uw telefoon gaat terug naar zijn eigen netwerk.
wifi-page-joining = Verbinden met “{ $ssid }”…
wifi-page-joined = Uw bord is verbonden met “{ $ssid }”.
wifi-page-failed = Verbinden met “{ $ssid }” mislukt: { $why }.
wifi-page-wrong-password = verkeerd wachtwoord
wifi-page-not-found = het bord ziet het niet
wifi-page-no-address = het gaf het bord geen adres
wifi-page-signal = signaal { $percent }%

## The phone's page that signs in to Lichess

signin-page-outdated = Deze aanmeldlink is verlopen
signin-page-cancelled = Aanmelden geannuleerd
signin-page-failed = Aanmelden mislukt
signin-page-scan-again = Scan de code op het bord opnieuw.
signin-page-done = Uw bord kan nu op Lichess spelen. U kunt deze pagina sluiten.
signin-page-signed-in-as = Aangemeld als { $user }
signin-page-not-found = Niet gevonden

## The vintage programs: what each is, under its name (never translated), on New game for a program without levels.
## Names of people, makers, machines and places stay as they are.

vintage-about-microchess = Het KIM-1-programma van Peter Jennings, het eerste dat voor een thuiscomputer werd verkocht
vintage-about-sargon25 = Sargon van Dan en Kathe Spracklen op het Auto Response Board van AVE, uit uw ROM
vintage-about-gms30 = Sargon 3.0 van de Spracklens, de module Grand Master Series van AVE voor het Auto Response Board, uit uw ROM
vintage-about-gms40 = Sargon 4.0 van de Spracklens, de module Grand Master Series van AVE voor het Auto Response Board, uit uw ROM
vintage-about-sargon35 = Sargon 3.5 van de Spracklens, een module voor het Auto Response Board, uit uw ROM
vintage-about-arbv2 = Sargon 4.0 van de Spracklens op de ARB V2 van Steve Braid (2012), uit uw ROM
vintage-about-rebel5 = Programma van Ed Schröder voor het modulaire bord van Mephisto, uit uw ROM
vintage-about-mm4 = Programma van Ed Schröder voor het modulaire bord van Mephisto, uit uw ROM
vintage-about-mm5 = Programma van Ed Schröder voor het modulaire bord van Mephisto, uit uw ROM
vintage-about-ssensor4 = Het eerste programma van David Kittinger voor het drukgevoelige bord van Novag, uit uw ROM
vintage-about-const = Het nieuwe programma van David Kittinger voor het drukgevoelige bord van Novag, uit uw ROM
vintage-about-const36 = Het verbeterde programma van de Constellation, op een 65C02 van 3,6 MHz, uit uw ROM
vintage-about-constq = De laatste Constellation, op een 65C02 van 4 MHz, uit uw ROM
vintage-about-supercon = Het tactische programma van David Kittinger voor het drukgevoelige bord van Novag, uit uw ROM
vintage-about-fexcel12a = Het eerste programma van de Excellence, model EP12, uit uw ROM
vintage-about-fexcel12 = Het andere programma van model EP12, op een 65C02 van 4 MHz, uit uw ROM
vintage-about-fexcela = Programma van Dan en Kathe Spracklen voor het drukgevoelige bord van Fidelity, uit uw ROM
vintage-about-fexcel = Het latere programma van de Excellence, ook dat van de Voice Excellence, uit uw ROM
vintage-about-fexcelp = Programma van Dan en Kathe Spracklen voor het drukgevoelige bord van Fidelity, uit uw ROM
vintage-about-granits = De Par Excellence van Peter Reckwitz op een 65C02 van 8 MHz, door Remote Control Systems, uit uw ROM
vintage-about-glasgow = Wereldkampioen microcomputers van 1984 door Thomas Nitsche en Elmar Henne, een Mephisto met een 68000, uit uw ROM
vintage-about-amsterd = Wereldkampioen microcomputers van 1985 door Richard Lang, een Mephisto met een 68000, uit uw ROM
vintage-about-amsterdg = Amsterdam van Richard Lang op het bord van de Glasgow, uit uw ROM
vintage-about-dallas16 = Wereldkampioen microcomputers van 1986 door Richard Lang, een Mephisto met een 68000, uit uw ROM
vintage-about-dallas16g = Dallas van Richard Lang op het bord van de Glasgow, uit uw ROM
vintage-about-roma16 = Wereldkampioen microcomputers van 1987 door Richard Lang, een Mephisto met een 68000, uit uw ROM
vintage-about-roma16g = Roma van Richard Lang op het bord van de Glasgow, uit uw ROM
vintage-about-dallas32 = Dallas van Richard Lang op een 68020 van 14 MHz, een 32-bits Mephisto, uit uw ROM
vintage-about-dallas32a = Een andere versie van de Dallas 68020 van Richard Lang, uit uw ROM
vintage-about-roma32 = Roma van Richard Lang op een 68020 van 14 MHz, een 32-bits Mephisto, uit uw ROM
vintage-about-const36a = Programma Quattro van David Kittinger voor de Novag Constellation 3,6 MHz, uit uw ROM
vintage-about-cexpert = Programma van David Kittinger voor de Novag Constellation Expert, uit uw ROM
vintage-about-cfortea = Programma van David Kittinger voor de Novag Constellation Forte, versie A, uit uw ROM
vintage-about-cfortea1 = Programma van David Kittinger voor de Novag Constellation Forte, versie A (tweede set), uit uw ROM
vintage-about-cforteb = Programma van David Kittinger voor de Novag Constellation Forte, versie B, uit uw ROM
vintage-about-cforteb1 = Programma van David Kittinger voor de Novag Constellation Forte, versie B (tweede set), uit uw ROM
vintage-about-sexperta = Programma van David Kittinger voor de Novag Super Expert, versie A, uit uw ROM
vintage-about-sexperta1 = Programma van David Kittinger voor de Novag Super Expert, versie A (tweede set), uit uw ROM
vintage-about-sexperta2 = Programma van David Kittinger voor de Novag Super Expert, versie A (derde set), uit uw ROM
vintage-about-sexpertb = Programma van David Kittinger voor de Novag Super Expert, versie B, uit uw ROM
vintage-about-sexpertc = Programma van David Kittinger voor de Novag Super Expert, versie C 3.6, uit uw ROM
vintage-about-sexpertc1 = Programma van David Kittinger voor de Novag Super Expert, versie C 3.0, uit uw ROM
vintage-about-sexpertc2 = Programma van David Kittinger voor de Novag Super Expert, versie C 1.2, uit uw ROM
vintage-about-sfortea = Programma van David Kittinger voor de Novag Super Forte, versie A, uit uw ROM
vintage-about-sfortea1 = Programma van David Kittinger voor de Novag Super Forte, versie A (tweede set), uit uw ROM
vintage-about-sfortea2 = Programma van David Kittinger voor de Novag Super Forte, versie A (derde set), uit uw ROM
vintage-about-sforteb = Programma van David Kittinger voor de Novag Super Forte, versie B, uit uw ROM
vintage-about-sfortec = Programma van David Kittinger voor de Novag Super Forte, versie C 3.6, uit uw ROM
vintage-about-sfortec1 = Programma van David Kittinger voor de Novag Super Forte, versie C 1.2, uit uw ROM
vintage-about-sgalaxyb = Programma van Frans Morsch voor de CXG Sphinx Galaxy (versie 1.03), uit uw ROM
vintage-about-sgalaxya = Programma van Frans Morsch voor de CXG Sphinx Galaxy (versie 2.00), uit uw ROM
vintage-about-sgalaxy = Programma van Frans Morsch voor de CXG Sphinx Galaxy, uit uw ROM
vintage-about-sdtora = Programma van Frans Morsch voor de CXG Sphinx Dominator (versie 2.04), uit uw ROM
vintage-about-sdtor = Programma van Frans Morsch voor de CXG Sphinx Dominator, uit uw ROM
vintage-about-scmder = Programma van Frans Morsch voor de CXG Sphinx Commander, uit uw ROM
vintage-about-y532xl = Programma van Ulf Rathsman voor de Yeno 532 XL, uit uw ROM
vintage-about-mondial = Nona van Frans Morsch voor de Mephisto Mondial, uit uw ROM
vintage-about-bup = Blitz- en probleemmodule van Ulf Rathsman voor de modulaire borden van Mephisto, uit uw ROM
vintage-about-bupa = Blitz- en probleemmodule van Ulf Rathsman voor de modulaire borden van Mephisto, uit uw ROM
vintage-about-bupb = Blitz- en probleemmodule van Ulf Rathsman voor de modulaire borden van Mephisto, uit uw ROM
vintage-about-bupp = Prototype van de B&P van Ulf Rathsman op 2 MHz, uit uw ROM
vintage-about-mm2 = Programma van Ulf Rathsman voor de Mephisto MM II (v4.00), uit uw ROM
vintage-about-mm2a = Programma van Ulf Rathsman voor de Mephisto MM II (v3.00), uit uw ROM
vintage-about-mm2b = Programma van Ulf Rathsman voor de Mephisto MM II (v2.00), uit uw ROM
vintage-about-mm2c = Programma van Ulf Rathsman voor de Mephisto MM II, een eerdere set, uit uw ROM
vintage-about-mm2d = Programma van Ulf Rathsman voor de Mephisto MM II, een eerdere set, uit uw ROM
vintage-about-mm2e = Programma van Ulf Rathsman voor de Mephisto MM II, een eerdere set, uit uw ROM
vintage-about-mm2f = Programma van Ulf Rathsman voor de Mephisto MM II, een eerdere set, uit uw ROM
vintage-about-mm2nona = Nona van Frans Morsch op het bord van de Mephisto MM II, Nederlands kampioen van 1985, uit uw ROM
vintage-about-smondial = Programma van Frans Morsch voor de Mephisto Super Mondial, uit uw ROM
vintage-about-smondialab = Programma van Frans Morsch voor de Mephisto Super Mondial (AB), uit uw ROM
vintage-about-smondialb = Programma van Frans Morsch voor de Mephisto Super Mondial (B), uit uw ROM
vintage-about-rebel5a = Programma van Ed Schröder voor de Mephisto Rebell 5,0, een andere set, uit uw ROM
vintage-about-rebel5b = Programma van Ed Schröder voor de Mephisto Rebell 5,0, een andere set, uit uw ROM
vintage-about-mm4a = Programma van Ed Schröder voor de Mephisto MM IV (v7.00), uit uw ROM
vintage-about-mm4b = Programma van Ed Schröder voor de Mephisto MM IV (v6.00), uit uw ROM
vintage-about-mm4tk = Het programma MM IV van Ed Schröder, gehackt voor de TurboKit van 18 MHz, uit uw ROM
vintage-about-montec = Programma van Frans Morsch voor de Mephisto Monte Carlo, uit uw ROM
vintage-about-monteca = Programma van Frans Morsch voor de Mephisto Monte Carlo (MC2), uit uw ROM
vintage-about-mondial2 = Programma van Frans Morsch voor de Mephisto Mondial II, uit uw ROM
vintage-about-mega4 = Programma van Ed Schröder voor de Mephisto Mega IV, uit uw ROM
vintage-about-mega4a = Programma van Ed Schröder voor de Mephisto Mega IV, een andere set, uit uw ROM
vintage-about-smondial2 = Programma van Ed Schröder voor de Mephisto Super Mondial II, uit uw ROM
vintage-about-academy = Programma van Ed Schröder voor de Mephisto Academy, uit uw ROM
vintage-about-academyg = Programma van Ed Schröder voor de Mephisto Academy, in het Duits, uit uw ROM
vintage-about-academyga = Programma van Ed Schröder voor de Mephisto Academy, in het Duits, uit uw ROM
vintage-about-academygb = Programma van Ed Schröder voor de Mephisto Academy, in het Duits, uit uw ROM
vintage-about-academyd = Programma van Ed Schröder voor de Mephisto Academy, in het Nederlands, uit uw ROM
vintage-about-academytt = Programma Polgar van Ed Schröder op de Mephisto Academy (prototype), uit uw ROM
vintage-about-mm4rebel = Programma Polgar van Ed Schröder op een module Mephisto MM IV, wereldkampioen van 1989, uit uw ROM
vintage-about-montec4 = Programma van Ed Schröder voor de Mephisto Monte Carlo IV, uit uw ROM
vintage-about-polgara = Programma van Ed Schröder voor de Mephisto Polgar (v1.10), uit uw ROM
vintage-about-polgar = Programma van Ed Schröder voor de Mephisto Polgar, uit uw ROM
vintage-about-polgar10 = Programma van Ed Schröder voor de Mephisto Polgar 10 MHz, uit uw ROM
vintage-about-polgar101 = Programma van Ed Schröder voor de Mephisto Polgar 10 MHz (v10.1), uit uw ROM
vintage-about-montec4le = Programma van Ed Schröder voor de Mephisto Monte Carlo IV Limited Edition, uit uw ROM
vintage-about-mm5a = Programma van Ed Schröder voor de Mephisto MM V (v5.0), uit uw ROM
vintage-about-milano = Programma van Ed Schröder voor de Mephisto Milano, uit uw ROM
vintage-about-milano10 = Programma van Ed Schröder voor de Mephisto Milano (v1.02, 10 MHz), uit uw ROM
vintage-about-milanoa = Programma van Ed Schröder voor de Mephisto Milano (v1.01), uit uw ROM
vintage-about-milanoa10 = Programma van Ed Schröder voor de Mephisto Milano (v1.01, 10 MHz), uit uw ROM
vintage-about-modena = Programma van Frans Morsch voor de Mephisto Modena, uit uw ROM
vintage-about-modenaa = Programma van Frans Morsch voor de Mephisto Modena, een andere set, uit uw ROM
vintage-about-modenab = Programma van Frans Morsch voor de Mephisto Modena, een andere set, uit uw ROM
vintage-about-nshort = Programma van Ed Schröder voor de Mephisto Nigel Short (Milano 2.00), uit uw ROM
vintage-about-nshort20 = Programma van Ed Schröder voor de Mephisto Nigel Short (Milano 2.00, 20 MHz), uit uw ROM
vintage-about-nshort10 = Programma van Ed Schröder voor de Mephisto Nigel Short (Milano 2.00, 10 MHz), uit uw ROM
vintage-about-bup25 = Update uit 2025 door Lars Hjorth van de B&P-module van Ulf Rathsman voor de modulaire borden van Mephisto, uit uw ROM
vintage-about-mondl68k = Programma Dallas van Richard Lang voor de Mephisto Mondial 68000XL, uit uw ROM
vintage-about-alm16 = Programma van Richard Lang voor de module Mephisto Almeria 16 Bit (v0.13), uit uw ROM
vintage-about-alm16a = Programma van Richard Lang voor de module Mephisto Almeria 16 Bit (v0.121), uit uw ROM
vintage-about-alm32 = Programma van Richard Lang voor de module Mephisto Almeria 32 Bit (v0.12), uit uw ROM
vintage-about-alm32_oc = Programma van Richard Lang voor de module Mephisto Almeria 32 Bit (24 MHz, CB-Emu), uit uw ROM
vintage-about-alm32_oc_alt = Programma van Richard Lang voor de module Mephisto Almeria 32 Bit (24 MHz, MessChess), uit uw ROM
vintage-about-roma2 = Programma Roma van Richard Lang voor de module Mephisto Roma II, uit uw ROM
vintage-about-port16 = Programma van Richard Lang voor de module Mephisto Portorose 16 Bit, uit uw ROM
vintage-about-port32 = Programma van Richard Lang voor de module Mephisto Portorose 32 Bit (v1.04), uit uw ROM
vintage-about-port32_oc = Programma van Richard Lang voor de module Mephisto Portorose 32 Bit (v1.04, 24 MHz), uit uw ROM
vintage-about-port32a = Programma van Richard Lang voor de module Mephisto Portorose 32 Bit (v1.03), uit uw ROM
vintage-about-port32a_oc = Programma van Richard Lang voor de module Mephisto Portorose 32 Bit (v1.03, 24 MHz), uit uw ROM
vintage-about-port32b = Programma van Richard Lang voor de module Mephisto Portorose 32 Bit (v1.01), uit uw ROM
vintage-about-port32b_oc = Programma van Richard Lang voor de module Mephisto Portorose 32 Bit (v1.01, 24 MHz), uit uw ROM
vintage-about-port32t = Programma Portorose van Richard Lang op de toernooimachine van Mephisto met een 68030 (thuisversie, 36 MHz), uit uw ROM
vintage-about-lyon16 = Programma van Richard Lang voor de module Mephisto Lyon 16 Bit (v2.09), uit uw ROM
vintage-about-lyon16a = Programma van Richard Lang voor de module Mephisto Lyon 16 Bit (v2.07), uit uw ROM
vintage-about-lyon32 = Programma van Richard Lang voor de module Mephisto Lyon 32 Bit, uit uw ROM
vintage-about-lyon32_oc = Programma van Richard Lang voor de module Mephisto Lyon 32 Bit (24 MHz), uit uw ROM
vintage-about-lyon32t = Programma Lyon van Richard Lang op de toernooimachine van Mephisto met een 68030 (thuisversie), uit uw ROM
vintage-about-lyon32t8 = Programma Lyon van Richard Lang op de toernooimachine van Mephisto (50 MHz, 8 MB), uit uw ROM
vintage-about-van16 = Programma van Richard Lang voor de module Mephisto Vancouver 16 Bit, uit uw ROM
vintage-about-van32 = Programma van Richard Lang voor de module Mephisto Vancouver 32 Bit, uit uw ROM
vintage-about-van32_oc = Programma van Richard Lang voor de module Mephisto Vancouver 32 Bit (24 MHz), uit uw ROM
vintage-about-van32t = Programma Vancouver van Richard Lang op de toernooimachine van Mephisto met een 68030 (thuisversie), uit uw ROM
vintage-about-van32t8 = Programma Vancouver van Richard Lang op de toernooimachine van Mephisto (50 MHz, 8 MB), uit uw ROM
vintage-about-berl32t8p = Het nooit uitgebrachte programma TM Berlin van Richard Lang voor de toernooimachine van Mephisto, uit uw ROM
vintage-about-berl16 = Programma van Richard Lang voor de Mephisto Berlin 68000 (v0.03), uit uw ROM
vintage-about-berl16_oc = Programma van Richard Lang voor de Mephisto Berlin 68000 (v0.03, 24 MHz), uit uw ROM
vintage-about-berl16a = Programma van Richard Lang voor de Mephisto Berlin 68000 (v0.02), uit uw ROM
vintage-about-berl16a_oc = Programma van Richard Lang voor de Mephisto Berlin 68000 (v0.02, 24 MHz), uit uw ROM
vintage-about-gen32 = Programma van Richard Lang voor de module Mephisto Genius 68030 (v4.01), uit uw ROM
vintage-about-gen32_oc = Programma van Richard Lang voor de module Mephisto Genius 68030 (v4.01, 66 MHz), uit uw ROM
vintage-about-gen32a = Programma van Richard Lang voor de module Mephisto Genius 68030 (v4.00), uit uw ROM
vintage-about-gen32a_oc = Programma van Richard Lang voor de module Mephisto Genius 68030 (v4.00, 66 MHz), uit uw ROM
vintage-about-montreal = Programma Roma van Richard Lang voor de Mephisto Montreal 68000, uit uw ROM
vintage-about-berlinp = Programma van Richard Lang, dat van de Genius, voor de Mephisto Berlin Professional 68020, uit uw ROM
vintage-about-lond16 = Programma London van Richard Lang, de upgrade voor de 16-bitsmodules van Mephisto, uit uw ROM
vintage-about-lond32 = Programma London van Richard Lang, de upgrade voor de 32-bitsmodules van Mephisto, uit uw ROM
vintage-about-lond32_oc = Programma London van Richard Lang, de upgrade voor de 32-bitsmodules van Mephisto (24 MHz), uit uw ROM
vintage-about-lond32t = Programma London van Richard Lang op de toernooimachine van Mephisto met een 68030 (thuisversie), uit uw ROM
vintage-about-lond32t8 = Programma London van Richard Lang op de toernooimachine van Mephisto (50 MHz, 8 MB), uit uw ROM
vintage-about-gen32l = Programma London van Richard Lang, de upgrade voor de module Mephisto Genius 68030, uit uw ROM
vintage-about-gen32l_oc = Programma London van Richard Lang, de upgrade voor de module Mephisto Genius 68030 (66 MHz), uit uw ROM
vintage-about-berl16l = Programma London van Richard Lang, de upgrade voor de Mephisto Berlin 68000, uit uw ROM
vintage-about-berl16l_oc = Programma London van Richard Lang, de upgrade voor de Mephisto Berlin 68000 (24 MHz), uit uw ROM
vintage-about-berlinpl = Programma London van Richard Lang, de upgrade voor de Mephisto Berlin Professional, uit uw ROM
vintage-about-fex68k = Programma van Dan en Kathe Spracklen voor de Fidelity Excel 68000, uit uw ROM
vintage-about-fex68ka = Een andere dump van het programma van de Spracklens voor de Fidelity Excel 68000, uit uw ROM
vintage-about-fex68kb = Een derde dump van het programma van de Spracklens voor de Fidelity Excel 68000, uit uw ROM
vintage-about-fdes2000d = Programma van Dan en Kathe Spracklen voor de Fidelity Designer 2000 Display, uit uw ROM
vintage-about-fdes2100d = Programma van Dan en Kathe Spracklen voor de Fidelity Designer 2100 Display, met zijn openingsboek, uit uw ROM
vintage-about-fdes2100da = Programma van Dan en Kathe Spracklen voor de Fidelity Designer 2100 Display, met een andere boek-ROM, uit uw ROM
vintage-about-fex68km2 = Programma van Dan en Kathe Spracklen voor de Fidelity Excel 68000 Mach II, uit uw ROM
vintage-about-fex68km2a = Programma van Dan en Kathe Spracklen voor de Fidelity Excel 68000 Mach II, een andere dump, uit uw ROM
vintage-about-fex68km3 = Programma van Dan en Kathe Spracklen voor de Fidelity Excel 68000 Mach III Master 2265, uit uw ROM
vintage-about-fex68km3a = Programma van Dan en Kathe Spracklen voor de Fidelity Excel 68000 Mach III Master 2265, een andere dump, uit uw ROM
vintage-about-fex68km3b = Programma van Dan en Kathe Spracklen voor de Fidelity Excel 68000 Mach III Master 2265, een derde dump, uit uw ROM
vintage-about-feagv2 = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde V2 (128 KiB), uit uw ROM
vintage-about-feagv6 = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde V6 (20 MHz, 512 KiB), uit uw ROM
vintage-about-feagv6_oc = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde V6 (25 MHz, 512 KiB), uit uw ROM
vintage-about-feagv7a_oc = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde V7 (2) (28 MHz, 1024 KiB), uit uw ROM
vintage-about-feagv7c_oc = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde V7 (4) (28 MHz, 1024 KiB), uit uw ROM
vintage-about-feagv9 = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde V9 (1) 32 MHz (68030, 1024 KiB), uit uw ROM
vintage-about-feagv9_oc = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde V9 (1) 40 MHz (68030, 1024 KiB), uit uw ROM
vintage-about-feagv9a = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde V9 (2) 32 MHz (68030, 1024 KiB), uit uw ROM
vintage-about-feagv9a_oc = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde V9 (2) 40 MHz (68030, 1024 KiB), uit uw ROM
vintage-about-feagv9b = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde V9 (3) 32 MHz (68030, 1024 KiB), uit uw ROM
vintage-about-feagv9b_oc = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde V9 (3) 40 MHz (68030, 1024 KiB), uit uw ROM
vintage-about-feagv9c = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde V9 (4) 32 MHz (68030, 1024 KiB), uit uw ROM
vintage-about-feagv9c_oc = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde V9 (4) 40 MHz (68030, 1024 KiB), uit uw ROM
vintage-about-feagv3 = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde V3 (512 KiB), uit uw ROM
vintage-about-feagv4 = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde 2265, uit uw ROM
vintage-about-feagv4a = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde 2265, een andere dump, uit uw ROM
vintage-about-feagv4b = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde 2265, een derde dump, uit uw ROM
vintage-about-feagv5 = Programma van de Spracklens op de twee 68000's van de Fidelity Elite Avant Garde V5, uit uw ROM
vintage-about-feagv7 = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde 2325 op een 68020, uit uw ROM
vintage-about-feagv7a = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde 2325, een andere dump, uit uw ROM
vintage-about-feagv7b = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde 2325, een derde dump, uit uw ROM
vintage-about-feagv7c = Programma van Dan en Kathe Spracklen voor de Fidelity Elite Avant Garde 2325, een vierde dump, uit uw ROM
vintage-about-fdes2265 = Programma van Dan en Kathe Spracklen voor de Fidelity Designer Mach III Master 2265, uit uw ROM
vintage-about-fdes2265a = Programma van Dan en Kathe Spracklen voor de Fidelity Designer Mach III Master 2265, een andere dump, uit uw ROM
vintage-about-fex68km4 = Programma van Dan en Kathe Spracklen voor de Fidelity Excel 68020 Mach IV Master 2325, uit uw ROM
vintage-about-fex68km4a = Programma van Dan en Kathe Spracklen voor de Fidelity Excel 68020 Mach IV Master 2325, een andere dump, uit uw ROM
vintage-about-feagv10 = Programma van de Spracklens voor de Fidelity Elite Avant Garde V10 op een 68040, uit uw ROM
vintage-about-fdes2325 = Programma van Dan en Kathe Spracklen voor de Fidelity Designer Mach IV 68020 Master 2325, uit uw ROM
vintage-about-premiere = Programma Vancouver van Richard Lang voor de Fidelity Elite Premiere, uit uw ROM
vintage-about-feagv11 = De Fidelity Elite Avant Garde op een 68060 van Wilfried Bucke, met het V10-programma van de Spracklens, uit uw ROM
vintage-about-diablo68 = Programma van David Kittinger voor de Novag Diablo 68000, uit uw ROM
vintage-about-diablo68a = Programma van David Kittinger voor de Novag Diablo 68000, een andere dump, uit uw ROM
vintage-about-diablo68b = Programma van David Kittinger voor de Novag Diablo 68000, een derde dump, uit uw ROM
vintage-about-diablo68c = Programma van David Kittinger voor de Novag Diablo 68000, een vierde dump, uit uw ROM
vintage-about-scorpio68 = Programma van David Kittinger voor de Novag Scorpio 68000, uit uw ROM
vintage-about-sphinx40 = Cyrus 68K van Mark Taylor, met advies van David Levy, voor de CXG Sphinx 40, uit uw ROM
vintage-about-chmate = MicroChess van Peter Jennings, verbeterd, voor de Commodore Chessmate, uit uw ROM
vintage-about-prodigy = Morphy, afgeleid van Sargon 2.5, voor de Applied Concepts Destiny Prodigy, uit uw ROM
vintage-about-ssystem3 = Programma van Mike Johnson (Philidor Software) voor de SciSys Chess Champion Super System III, uit uw ROM
vintage-about-ssystem4 = Programma van Mike Johnson (Philidor Software) voor de SciSys Chess Champion Super System IV, uit uw ROM
vintage-about-intchess = Programma van Intelligent Games voor hun Intelligent Chess, gemaakt door SciSys, uit uw ROM
vintage-about-cncchess2 = Het programma van de Computer Chess van Conic (model 7012), uit uw ROM
vintage-about-cncchess2x = Het programma van de Computer Chess van Conic (model 7012, aangepaste versie), uit uw ROM
vintage-about-cncchess3 = Het programma van de Computer Chess van Conic (model 7013 Korchnoi), uit uw ROM
vintage-about-schess = Programma van Julio Kaplan en Craig Barnes voor de SciSys Sensor Chess, uit uw ROM
vintage-about-ccmk5 = Programma van David Broughton en Mark Taylor (Philidor Software) voor de SciSys Chess Champion Mark V, uit uw ROM
vintage-about-prschess = Programma van Julio Kaplan en Craig Barnes voor de SciSys President Chess, uit uw ROM
vintage-about-compan = Programma van Julio Kaplan en Craig Barnes voor de SciSys Chess Companion, uit uw ROM
vintage-about-ccmk6 = Programma van David Broughton en Mark Taylor (Philidor Software) voor de SciSys Chess Champion Mark VI, uit uw ROM
vintage-about-conc = Programma van Ulf Rathsman voor de standaardmodule van Conchess, uit uw ROM
vintage-about-conca = Programma van Ulf Rathsman voor de standaardmodule van Conchess, een andere dump, uit uw ROM
vintage-about-sstar28k = Programma van Julio Kaplan en Craig Barnes voor de SciSys Superstar 28K, uit uw ROM
vintage-about-concgla = Glasgow van Ulf Rathsman voor de Conchess Princhess, uit uw ROM
vintage-about-concglap = Glasgow Plus van Ulf Rathsman voor de Conchess Plymate, uit uw ROM
vintage-about-concglapa = Glasgow Plus van Ulf Rathsman voor de Conchess Plymate, een andere dump, uit uw ROM
vintage-about-tstar432 = Programma van Julio Kaplan en Craig Barnes voor de SciSys Kasparov Turbostar 432, uit uw ROM
vintage-about-tstar432a = Programma van Julio Kaplan en Craig Barnes voor de SciSys Kasparov Turbostar 432, gedumpt uit een Superstar 36K, uit uw ROM
vintage-about-tstar432b = Programma van Julio Kaplan en Craig Barnes voor de SciSys Kasparov Turbostar 432, een andere dump, uit uw ROM
vintage-about-concams = Amsterdam van Ulf Rathsman voor de Conchess Plymate, uit uw ROM
vintage-about-concams5 = Amsterdam van Ulf Rathsman voor de Conchess Plymate, de module van 5,5 MHz, uit uw ROM
vintage-about-concams8 = Amsterdam van Ulf Rathsman voor de Conchess Plymate A2/8, de module van 8 MHz, uit uw ROM
vintage-about-stratos = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Stratos, uit uw ROM
vintage-about-stratosa = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Stratos, een andere revisie, uit uw ROM
vintage-about-tkinga = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Turbo King (versie B), uit uw ROM
vintage-about-tkingb = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Turbo King (versie B, andere revisie), uit uw ROM
vintage-about-cc2150 = Programma van Julio Kaplan en Craig Barnes voor de Chess Champion 2150, gemaakt door Saitek, uit uw ROM
vintage-about-coronaa = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Corona (versie C), uit uw ROM
vintage-about-coronab = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Corona (versie C, andere revisie), uit uw ROM
vintage-about-simultanoa = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Simultano (versie B), uit uw ROM
vintage-about-simultano = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Simultano (versie C), uit uw ROM
vintage-about-tking = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Turbo King (versie D), uit uw ROM
vintage-about-tkingx = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Turbo King II (aangepaste D++-versie), uit uw ROM
vintage-about-corona = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Corona (versie D+), uit uw ROM
vintage-about-coronax = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Corona II (aangepaste D++-versie), uit uw ROM
vintage-about-concvicp = Victoria van Ulf Rathsman voor de Conchess Plymate (prototype), uit uw ROM
vintage-about-csc = Programma van Dan en Kathe Spracklen voor de Fidelity Champion Sensory Chess Challenger, uit uw ROM
vintage-about-csce = Programma van de Spracklens voor de Fidelity Elite Champion Challenger, uit uw ROM
vintage-about-cscet = De Fidelity Elite Champion die in 1981 in Travemünde het wereldkampioenschap won, uit uw ROM
vintage-about-fpres = Programma van Dan en Kathe Spracklen voor de Fidelity Prestige Challenger, uit uw ROM
vintage-about-fpresa = Een andere set van het oorspronkelijke programma van Dan en Kathe Spracklen voor de Fidelity Prestige Challenger, uit uw ROM
vintage-about-fpresb = Een andere set van het oorspronkelijke programma van Dan en Kathe Spracklen voor de Fidelity Prestige Challenger, uit uw ROM
vintage-about-fpresc = Een andere set van het oorspronkelijke programma van Dan en Kathe Spracklen voor de Fidelity Prestige Challenger, uit uw ROM
vintage-about-fpresd = Een andere set van het oorspronkelijke programma van Dan en Kathe Spracklen voor de Fidelity Prestige Challenger, uit uw ROM
vintage-about-fprese = Een andere set van het oorspronkelijke programma van Dan en Kathe Spracklen voor de Fidelity Prestige Challenger, uit uw ROM
vintage-about-fscc9b = Programma van Dan en Kathe Spracklen voor de Fidelity Sensory Chess Challenger “9”, revisie B, uit uw ROM
vintage-about-fscc9c = Programma van Dan en Kathe Spracklen voor de Fidelity Sensory Chess Challenger “9”, revisie C, uit uw ROM
vintage-about-fscc9 = Programma van Dan en Kathe Spracklen voor de Fidelity Sensory Chess Challenger “9” (rev. D), uit uw ROM
vintage-about-super9cc = Het programma van de Elite A/S op de Fidelity Super “9” Sensory Chess Challenger, uit uw ROM
vintage-about-feas = Programma van Dan en Kathe Spracklen voor de Fidelity Elite A/S Challenger, uit uw ROM
vintage-about-fpresbu = Programma Budapest van de Spracklens voor de Fidelity Prestige Challenger, uit uw ROM
vintage-about-feasbu = Programma Budapest van de Spracklens voor de Fidelity Elite A/S Challenger, uit uw ROM
vintage-about-feasbua = Programma Budapest op de Fidelity Elite A/S model EWC (3,58 MHz), uit uw ROM
vintage-about-fscc9ps = De Sensory 9 van Fidelity Deutschland op een magnetisch bord, uit uw ROM
vintage-about-fpresgla = Programma Glasgow van de Spracklens voor de Fidelity Prestige Challenger, uit uw ROM
vintage-about-feasgla = Programma Glasgow van de Spracklens voor de Fidelity Elite A/S Challenger, uit uw ROM
vintage-about-feasglaa = Programma Glasgow van de Spracklens voor de Fidelity Elite A/S Challenger, een andere set, uit uw ROM
vintage-about-feasglab = Programma Glasgow van de Spracklens voor de Fidelity Elite A/S Challenger, een derde set, uit uw ROM
vintage-about-fscc12a = Programma van de Spracklens voor de Fidelity Sensory Chess Challenger “12”, uit uw ROM
vintage-about-felega = Programma van de Spracklens voor de Fidelity Elegance Chess Challenger (model AS12), uit uw ROM
vintage-about-felega1 = Programma van de Spracklens voor de Fidelity Elegance Chess Challenger (model AS12), een andere set, uit uw ROM
vintage-about-felega2 = Programma van de Spracklens voor de Fidelity Elegance Chess Challenger (model AS12), een derde set, uit uw ROM
vintage-about-felega3 = Programma van de Spracklens voor de Fidelity Elegance Chess Challenger (model AS12), een vierde set, uit uw ROM
vintage-about-feasx = Een prototype van de Fidelity Elite A/S op 5 MHz, uit uw ROM
vintage-about-fexceld = Het programma Excellence uit 1987 van de Spracklens in de Fidelity Excel Display, uit uw ROM
vintage-about-fexcelv = Het programma Excellence uit 1987 van de Spracklens in de Fidelity Voice Excellence, uit uw ROM
vintage-about-fexcelpa = Een andere ROM van de Fidelity Par Excellence, uit uw ROM
vintage-about-feag = Programma van de Spracklens voor de Fidelity Elite Avant Garde (model 6081), uit uw ROM
vintage-about-feagpriv = De ombouw van de Elite Avant Garde door Fidelity Deutschland, uit uw ROM
vintage-about-feag2100 = Programma van de Spracklens voor de Fidelity Elite Avant Garde 2100, uit uw ROM
vintage-about-feag2100a = Programma van de Spracklens voor de Fidelity Elite Avant Garde 2100, een andere set, uit uw ROM
vintage-about-feleg = Programma van de Spracklens voor de Fidelity Elegance Chess Challenger (model 6085), uit uw ROM
vintage-about-fscc12 = Programma van de Spracklens voor de Fidelity Sensory Chess Challenger “12 B” (model 6086), uit uw ROM
vintage-about-chesstera = De sprekende Chesster Challenger van Fidelity, uit uw ROM
vintage-about-chesster = De sprekende Chesster Challenger van Fidelity, versie 1.3, uit uw ROM
vintage-about-grandmas = De Milton Bradley Grand Master verplaatst zijn stukken met een magneet onder het bord, uit uw ROM
vintage-about-fphantom = De Fidelity Phantom verplaatst zijn stukken met een magneet onder het bord, uit uw ROM
vintage-about-cphantom = De Fidelity Chesster Phantom verplaatst zijn stukken met een magneet onder het bord, uit uw ROM
vintage-about-emirage = De Excalibur Mirage verplaatst zijn stukken met een magneet onder het bord, uit uw ROM
vintage-about-kishona = De Duitse Kishon Chesster (Fidelity), versie 2.2, uit uw ROM
vintage-about-kishon = De Duitse Kishon Chesster (Fidelity), versie 2.3, uit uw ROM
vintage-about-compan2 = LogiChess van Kaare Danielsen voor de SciSys Chess Companion II, uit uw ROM
vintage-about-expchess = LogiChess van Kaare Danielsen voor de SciSys Explorer Chess, uit uw ROM
vintage-about-turbo16k = Programma van Julio Kaplan en Craig Barnes voor de SciSys Kasparov Turbo 16K, uit uw ROM
vintage-about-t1850 = Programma met 16 niveaus van Julio Kaplan en Craig Barnes voor de 1850 Deluxe Table Chess van Tandy, gemaakt door SciSys, uit uw ROM
vintage-about-leonardob = Programma van Julio Kaplan en Craig Barnes voor de SciSys Kasparov Leonardo (versie 1.0), uit uw ROM
vintage-about-leonardoa = Programma van Julio Kaplan en Craig Barnes voor de SciSys Kasparov Leonardo (versie 1.2), uit uw ROM
vintage-about-leonardo = Programma van Julio Kaplan en Craig Barnes voor de SciSys Kasparov Leonardo, uit uw ROM
vintage-about-turbos24k = Programma van Julio Kaplan en Craig Barnes voor de SciSys Kasparov Turbo S-24K, uit uw ROM
vintage-about-galileo = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Galileo, uit uw ROM
vintage-about-conquist = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Conquistador, uit uw ROM
vintage-about-renaissa = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Renaissance, uit uw ROM
vintage-about-renaissaa = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Renaissance, tweede ROM, uit uw ROM
vintage-about-renaissab = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Renaissance, derde ROM, uit uw ROM
vintage-about-constjr = Programma van David Kittinger voor de Novag Constellation Junior, uit uw ROM
vintage-about-nvip = Programma van David Kittinger voor de Novag VIP, een machine met toetsen, uit uw ROM
vintage-about-nprimo = Programma van David Kittinger voor de Novag Primo, uit uw ROM
vintage-about-accord = Programma van David Kittinger voor de Novag Accord, uit uw ROM
vintage-about-supremo = Programma van David Kittinger voor de Novag Supremo, uit uw ROM
vintage-about-nsvipc = Programma van David Kittinger voor de Novag Super VIP (versie 1.01), uit uw ROM
vintage-about-nsvipb = Programma van David Kittinger voor de Novag Super VIP (versie 1.03), uit uw ROM
vintage-about-nsvipa = Programma van David Kittinger voor de Novag Super VIP (versie 3.6), uit uw ROM
vintage-about-nsvip = Programma van David Kittinger voor de Novag Super VIP, uit uw ROM
vintage-about-mentor16 = Programma van David Kittinger voor de Novag Mentor 16, uit uw ROM
vintage-about-beluga = Programma van David Kittinger voor de Novag Beluga, uit uw ROM
vintage-about-nsnova = Programma van David Kittinger voor de Novag Super Nova, uit uw ROM
vintage-about-nsnovaa = Programma van David Kittinger voor de Novag Super Nova, tweede ROM, uit uw ROM
vintage-about-enterp = LogiChess van Kaare Danielsen voor de CXG Enterprise “S” van Newcrest, uit uw ROM
vintage-about-senterp = Programma van Kaare Danielsen voor de Super Enterprise van CXG (model 210), uit uw ROM
vintage-about-senterpc = Programma van Kaare Danielsen voor de Super Enterprise van CXG (model 210.C), uit uw ROM
vintage-about-scprof = Programma van Frans Morsch voor de Sphinx Chess Professor van CXG, uit uw ROM
vintage-about-y301xl = Programma van Intelligent Chess Software voor de Yeno 301 XL, uit uw ROM
vintage-about-y416xl = Programma van Frans Morsch voor de Yeno 416 XL, uit uw ROM
vintage-about-europa = Programma van Frans Morsch op één chip, voor de Mephisto Europa, uit uw ROM
vintage-about-triomphe = Programma van Intelligent Chess Software voor de Chess King Triomphe, uit uw ROM
vintage-about-cmpchess = Programma van DataCash Systems voor de CompuChess, bediend met de toetsen, uit uw ROM
vintage-about-ccmk1 = Het programma van de CompuChess in de Chess Champion MK I van Novag, uit uw ROM
vintage-about-cmpchess2 = Programma van DataCash Systems voor de CompuChess Second Edition, uit uw ROM
vintage-about-borisa = Het eerste programma van Applied Concepts voor Boris, bediend met de toetsen, uit uw ROM
vintage-about-boris = Programma van Applied Concepts voor Boris (rev. 01), bediend met de toetsen, uit uw ROM
vintage-about-borisdpl = Programma van Applied Concepts voor de Boris Diplomat, bediend met de toetsen, uit uw ROM
vintage-about-cncchess = De bewerkte CompuChess Second Edition van Conic voor zijn Computer Chess (model 7011), uit uw ROM
vintage-about-chesstrv = Programma van Philidor Software voor de Chess Traveler van SciSys (Novag Pocket Chess), uit uw ROM
vintage-about-ccdelta1 = Bewerking door SciSys van Boris Master voor de Chess Champion Delta-1, uit uw ROM
vintage-about-cp2000 = Programma van Philidor Software voor de Chess Partner 2000 van SciSys, uit uw ROM
vintage-about-mchess = Programma van Teletape Productions (Julio Kaplan) voor de Computer Chess van Mattel, uit uw ROM
vintage-about-exechess = Programma van Philidor Software voor de Executive Chess van SciSys, uit uw ROM
vintage-about-tchess = Het programma Electronic Chess van Tryom, uit uw ROM
vintage-about-chesstrvi = Programma van Philidor Software voor de Chess Intercontinental Traveler van SciSys, uit uw ROM
vintage-about-nmicro = Het programma Micro Chess van Novag, uit uw ROM
vintage-about-nmicro2 = Programma van Heuristic Software voor de Novag Micro II, uit uw ROM
vintage-about-mephisto = Programma van Thomas Nitsche en Elmar Henne voor de eerste Mephisto, uit uw ROM
vintage-about-mephistoa = Programma van Thomas Nitsche en Elmar Henne voor de eerste Mephisto, tweede ROM-set, uit uw ROM
vintage-about-mephisto1x = Programma van Thomas Nitsche en Elmar Henne voor de Mephisto 1X, uit uw ROM
vintage-about-mephisto2 = Programma van Thomas Nitsche en Elmar Henne voor de Mephisto II, uit uw ROM
vintage-about-mephisto2a = Programma van Thomas Nitsche en Elmar Henne voor de Mephisto II, set 2, uit uw ROM
vintage-about-mephisto2b = Programma van Thomas Nitsche en Elmar Henne voor de Mephisto II, set 3, uit uw ROM
vintage-about-mephistoe2o = Programma van Thomas Nitsche en Elmar Henne voor de eerste Mephisto ESB II, uit uw ROM
vintage-about-mephistoe2 = Programma van Thomas Nitsche en Elmar Henne voor de Mephisto ESB II (bord ESB 6000), uit uw ROM
vintage-about-mephistoe2a = Programma van Thomas Nitsche en Elmar Henne voor de Mephisto ESB II, set 2, uit uw ROM
vintage-about-mephistoj = Programma van Thomas Nitsche en Elmar Henne voor de Mephisto Junior, uit uw ROM
vintage-about-mephisto3 = Programma van Thomas Nitsche en Elmar Henne voor de Mephisto III, op zijn bord ESB 6000, uit uw ROM
vintage-about-mephisto3a = Programma van Thomas Nitsche en Elmar Henne voor de Mephisto III, set 2, uit uw ROM
vintage-about-mephisto3b = Programma van Thomas Nitsche en Elmar Henne voor de Mephisto III, set 3, uit uw ROM
vintage-about-mephisto3c = Programma van Thomas Nitsche en Elmar Henne voor de Mephisto III, set 4, uit uw ROM
vintage-about-mephisto3d = Programma van Thomas Nitsche en Elmar Henne voor de Mephisto III, set 5, uit uw ROM
vintage-about-mm1 = Programma van Thomas Nitsche en Elmar Henne voor de modulaire Mephisto MM I, uit uw ROM
vintage-about-mm1a = Programma van Thomas Nitsche en Elmar Henne voor de modulaire Mephisto MM I, versie A, uit uw ROM
vintage-about-mmirage = Programma van Thomas Nitsche en Elmar Henne voor de Mephisto Mirage, uit uw ROM
vintage-about-miniscc = Programma van Ron Nelson voor de Fidelity Mini Sensory Chess Challenger (versie MCS-48), uit uw ROM
vintage-about-miniscco = Programma van Ron Nelson voor de Fidelity Mini Sensory Chess Challenger (versie Z8), uit uw ROM
vintage-about-cac_z8 = Programma van Ron Nelson voor de Fidelity Mini Sensory · Challenger Advanced Chess (versie Z8), uit uw ROM
vintage-about-cbo_z8 = Programma van Ron Nelson voor de Fidelity Mini Sensory · Challenger Book Openings (versie Z8), uit uw ROM
vintage-about-classica = Programma van Ron Nelson voor de Fidelity Classic (model CC8), uit uw ROM
vintage-about-classic = Programma van Ron Nelson voor de Fidelity Classic (model 6079), ook dat van de Gambit, uit uw ROM
vintage-about-gambitv = Programma van Ron Nelson voor de Fidelity Gambit Voice, uit uw ROM
vintage-about-feldo = Programma van Ron Nelson voor de Fidelity Eldorado Chess Challenger, gemaakt door CXG, uit uw ROM
vintage-about-im01 = Het programma van de Sovjetcomputer Elektronika IM-01 van Svetlana, uit uw ROM
vintage-about-im01t = Het verbeterde programma van de Elektronika IM-01T van Svetlana, uit uw ROM
vintage-about-im05 = Het programma van de Elektronika IM-05 van Svetlana, uit uw ROM
vintage-about-debutm = Het programma Mirage van Vladimir Rybinkin voor de Debut-M van Energopribor, uit uw ROM
vintage-about-diogenes501 = Het DOS-programma van Jörg Burwitz met openingsboek uit uw archief
vintage-about-rex230 = Het DOS-programma van Larry Kaufman en Don Dailey uit uw archief
vintage-about-zarkov304 = Het DOS-programma van John Stanback uit uw archief
vintage-about-psion213 = Het DOS-programma van Richard Lang uit uw archief
vintage-about-sargon5 = Het DOS-programma van Dan en Kathe Spracklen uit uw archief
vintage-about-battle = Het DOS-programma van Interplay uit uw archief
vintage-about-battle4000 = { vintage-about-battle }
vintage-about-kgambit = Het DOS-programma van Heuristic Software uit uw archief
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
vintage-about-rebel12 = Het DOS-programma van Ed Schröder uit uw archief
vintage-about-cstal = Het DOS-programma van Chris Whittington uit uw archief
vintage-about-tascbase = Het DOS-programma van Johan de Koning uit uw archief
vintage-about-gideon = Het DOS-programma van Ed Schröder uit uw archief
vintage-about-mchess171 = Het DOS-programma van Marty Hirsch uit uw archief
vintage-about-cm2100 = Het DOS-programma van The Software Toolworks uit uw archief
vintage-about-mcp5 = Het DOS-programma van Marty Hirsch uit uw archief
vintage-about-tiger10 = Het DOS-programma van Christophe Théron uit uw archief
vintage-about-nimzo35 = Het DOS-programma van Chrilly Donninger uit uw archief
vintage-about-zeus31 = Het DOS-programma van Gerardo Castaño uit uw archief
vintage-about-wchess105 = Het DOS-programma van David Kittinger uit uw archief
vintage-about-comet = Het DOS-programma van Ulrich Türke uit uw archief
vintage-about-kallisto2 = Het DOS-programma van Bart Weststrate uit uw archief
vintage-about-socrates95 = Het DOS-programma van Don Dailey & Larry Kaufman uit uw archief
vintage-about-fritz2 = Het DOS-programma van Frans Morsch uit uw archief
vintage-about-fritz3 = Het DOS-programma van Frans Morsch uit uw archief
vintage-about-kchess12 = Ark Angles verspreidde K-Chess van Rob McDonell in Australië als shareware. Deze DOS-versies spelen met één seconde per zet zonder het optionele openingsboek.
vintage-about-kchess15 = { vintage-about-kchess12 }
vintage-about-kchess20 = { vintage-about-kchess12 }
vintage-about-kchess22 = { vintage-about-kchess12 }
vintage-about-siberian106 = Eugene Nalimov bracht Siberian Chess uit als shareware. FemtoChess kiest 60 zetten in vijf minuten en schakelt willekeurig spel en het rekenen tijdens je beurt uit.
vintage-about-siberian201 = { vintage-about-siberian106 }
vintage-about-siberian215 = { vintage-about-siberian106 }
vintage-about-wappler = Thomas Mally schreef Wappler voor DOS in Oostenrijk. FemtoChess gebruikt de Duitse editie en vraagt na twee seconden geëmuleerde tijd met de Escape-toets om een zet.
vintage-about-chess88 = In Chess88 van Don Berg verplaatsen de pijltjestoetsen de cursor vanaf de koning. Delete pakt een stuk op en Insert zet het neer. FemtoChess stuurt deze toetsen op niveau één.
vintage-about-mychess = David Kittinger schreef MyChess. Roy Gillogly ontwierp de weergave voor deze IBM-pc-editie. FemtoChess gebruikt de versie met hoge resolutie op niveau één.
vintage-about-power53 = PowerChess verscheen als shareware voor DOS. In versie 5.3 gebruik je de functietoetsen om van kleur te wisselen en de bedenktijd per zet in te stellen. In versie 6.0 staan deze opties in het menu Play.
vintage-about-power60 = { vintage-about-power53 }
vintage-about-ychess108 = In 1995 vroeg Roman Antonczyk de spelers van YChess voor DOS om hem een ansichtkaart te sturen. Je kunt zetten invoeren door de coördinaten te typen of de velden met de cursor te kiezen.
vintage-about-ychess109 = { vintage-about-ychess108 }
vintage-about-ychess110 = { vintage-about-ychess108 }
vintage-about-chessfiz14 = Andreas Herrmann schreef ChessFiz in Turbo Pascal. Het programma zoekt twee halve zetten diep zonder openingsboek.
vintage-about-chessfiz16 = { vintage-about-chessfiz14 }
vintage-about-now100 = Het sharewareprogramma van Mark Lefler voor DOS zoekt twee halve zetten diep zonder openingsboek.
vintage-about-nova100 = In Nova Chess van Thomas Starke bedien je het bord en de menu’s met de muis. FemtoChess stelt de zoekdiepte in op twee halve zetten.
vintage-about-nova111 = { vintage-about-nova100 }
vintage-about-nova112 = { vintage-about-nova100 }
vintage-about-edchess202 = EdChess gebruikt zijn openingsboek en neemt gemiddeld vijf seconden per zet. Het programma rekent niet door als de tegenstander aan zet is.
vintage-about-edchess230 = { vintage-about-edchess202 }
vintage-about-edchess3 = { vintage-about-edchess202 }
vintage-about-bluebush = Bluebush speelt op het eerste van acht niveaus, Novice.
vintage-about-cyrus = Cyrus speelt op niveau 1 met zijn openingsboeken.
vintage-about-kstalker = KnightStalker is de Amerikaanse versie van Fritz 1 van Frans Morsch.
vintage-about-mephadv = Mephisto Advantage gebruikt de engine van Ed Schröder en het openingsboek MEPH.
vintage-about-patzer = Patzer van Roland Pfister speelt met een openingsboek en eindspeltabellen.
vintage-about-spoc = SPOC speelt op niveau 1. In de oorspronkelijke interface kies je beide velden met de pijltjestoetsen.
vintage-about-bftc = Speel tegen BFTC Trainer van Richard Lang, het schaakprogramma bij de lessen.
vintage-about-mirage174 = Mirage 17.40 speelt met zijn eigen openingsboek op het niveau van drie minuten.
vintage-about-gandalf21 = Gandalf 2.1 voor DOS van Steen Suurballe bevat een partijendatabase.
vintage-about-diep140 = Vincent Diepeveen speelde met deze versie van Diep op het Open Nederlands Kampioenschap Computerschaak.
vintage-about-vchess = Virtua Chess van Titus, de DOS-versie uit 1995. De computer kan met wit of zwart spelen.
vintage-about-phil1360 = Philidor van David Broughton speelt in de blitzmodus met één seconde per zet. Het programma rekent niet door als de tegenstander aan zet is.
vintage-about-phil1420 = { vintage-about-phil1360 }
vintage-about-phil1502 = { vintage-about-phil1360 }
vintage-about-wcc87 = World Class Chess van Softcorp Software verscheen in 1987. Het bord draait zodat de stukken van de speler altijd onderaan staan.
vintage-about-quest31 = { vintage-about-fritz3 }
vintage-about-hiarcs71 = Het DOS-programma van Mark Uniacke uit uw archief
vintage-about-hiarcs6 = Het DOS-programma van Mark Uniacke uit uw archief
vintage-about-hiarcs3 = Het DOS-programma van Mark Uniacke uit uw archief
vintage-about-isichess25 = Het DOS-programma van Gerd Isenberg uit uw archief
vintage-about-genius1 = Het DOS-programma van Richard Lang uit uw archief
vintage-about-genius5 = Het DOS-programma van Richard Lang uit uw archief
vintage-about-genius3 = Het DOS-programma van Richard Lang uit uw archief
vintage-about-centaur3 = Het DOS-programma van Viktor Vikhrev uit uw archief
vintage-about-colossus = Het DOS-programma van Martin Bryant uit uw archief
vintage-about-hiarcs1 = Het DOS-programma van Mark Uniacke uit uw archief
vintage-about-nero53 = Het DOS-programma van Jari Huikari uit uw archief
vintage-about-chesskng = Het schaakprogramma van de draagbare Chess King van I-Star, uit uw ROM
vintage-about-cc1 = Programma van Ron Nelson voor de Fidelity Chess Challenger, de eerste schaakcomputer in de handel, uit uw ROM
vintage-about-cc1x = Programma van Ron Nelson voor de Fidelity Chess Challenger 1 (aangepaste coördinatenweergave), uit uw ROM
vintage-about-cc3 = Programma van Ron Nelson voor de verbeterde Fidelity Chess Challenger (3 niveaus), uit uw ROM
vintage-about-cc10a = Het eerste programma van Ron Nelson voor de Fidelity Chess Challenger “10”, uit uw ROM
vintage-about-cc10 = Programma van Ron Nelson voor de Fidelity Chess Challenger “10” (model CCX, rev. B), uit uw ROM
vintage-about-cc10c = Programma van Ron Nelson voor de Fidelity Chess Challenger UCC10 (10 niveaus), uit uw ROM
vintage-about-cc7a = Programma van Ron Nelson voor de Fidelity Chess Challenger “7” (revisie B), uit uw ROM
vintage-about-vcca = Programma van Ron Nelson voor de Fidelity Voice Chess Challenger, de eerste ROM (zonder spraak), uit uw ROM
vintage-about-vcc = Programma van Ron Nelson voor de Fidelity Voice Chess Challenger (zonder spraak), uit uw ROM
vintage-about-cc7 = Programma van Ron Nelson voor de Fidelity Chess Challenger “7”, uit uw ROM
vintage-about-avcc = Programma van Ron Nelson voor de Fidelity Advanced Voice Chess Challenger (zonder spraak), uit uw ROM
vintage-about-fscc8 = Programma van Ron Nelson voor de Fidelity Sensory Chess Challenger “8”, het eerste sensorbord, uit uw ROM
vintage-about-vsc = Programma van Ron Nelson voor de Fidelity Voice Sensory Chess Challenger (zonder spraak), uit uw ROM
vintage-about-sc2a = Het programma van de Chess Challenger 10 C van Fidelity, aangepast voor de Schachcomputer SC 2 uit de DDR, de eerste ROM, uit uw ROM
vintage-about-sc2 = Het programma van de Chess Challenger 10 C van Fidelity, aangepast voor de Schachcomputer SC 2 uit de DDR (rev. E), uit uw ROM
vintage-about-regence = Cyrus van Richard Lang voor La Régence van France Double R, uit uw ROM
vintage-about-chessmsta = Programma van Rüdiger Worbs en Dieter Schultze voor de Chess-Master uit de DDR, op het eerste model (2,46 MHz), uit uw ROM
vintage-about-chessmst = Programma van Rüdiger Worbs en Dieter Schultze voor de Chess-Master uit de DDR, uit uw ROM
vintage-about-chessmstdm = Programma van Rüdiger Worbs en Dieter Schultze voor de Chess-Master Diamond uit de DDR, uit uw ROM
vintage-about-lc80e = SC-80 op de exportversie van de leercomputer LC 80
vintage-about-poly880s = Schaakprogramma SC 1 voor de Poly-Computer 880
vintage-about-slc1a = SC 1 v2, het tweede programma voor het bouwpakket SLC 1
vintage-about-slc1 = Het bouwpakket Schach- und Lerncomputer SLC 1 van Dieter Scheuschner, met het programma van de Sensory Chess Challenger 8, uit uw ROM
vintage-about-ch2001 = Cyrus van Richard Lang voor de Chess 2001 van Newcrest (CXG), uit uw ROM
vintage-about-savant = MyChess van David Kittinger voor de Novag Savant, uit uw ROM
vintage-about-savant2 = MyChess van David Kittinger voor de Novag Savant II, met zijn grotere openingsboek, uit uw ROM
vintage-about-robotadv = MyChess van David Kittinger voor de Novag Chess Robot Adversary, die zijn zetten met zijn robotarm doet, uit uw ROM
vintage-about-avrmax = Het programma micro-Max van H.G. Muller op de AVR-Max Chess Computer van Elektor, uit uw ROM
vintage-about-avrmaxg = Het programma micro-Max van H.G. Muller op de AVR-Max-Schachzwerg van Elektor (Duits), uit uw ROM
vintage-about-atm18mcc = Het programma micro-Max van H.G. Muller op de ATM18 Mini Chess Computer van Elektor, uit uw ROM
vintage-about-cc2schach = Het programma micro-Max van H.G. Muller op de CC2-Schachzwerg van Elektor (Duits), uit uw ROM
vintage-about-smchess = Programma van Mark Taylor voor de SciSys Mini Chess, uit uw ROM
vintage-about-tschess = Programma van Mark Taylor voor de SciSys Travel Sensor Chess, uit uw ROM
vintage-about-strong = Programma van Julio Kaplan en Craig Barnes voor de SciSys Sensor Chess (Strong Play), uit uw ROM
vintage-about-csss = Programma van Julio Kaplan en Craig Barnes voor de SciSys Sensor Chess (Classical Style Super Strong), uit uw ROM
vintage-about-hmss = Programma van Julio Kaplan en Craig Barnes voor de SciSys Sensor Chess (Hyper Modern Super Strong), uit uw ROM
vintage-about-fscc6 = Programma van Ron Nelson voor de Fidelity Sensory Chess Challenger 6, uit uw ROM
vintage-about-cac = Programma van Ron Nelson voor de Fidelity Mini Sensory II (Challenger Advanced Chess), uit uw ROM
vintage-about-compan3 = Programma van Julio Kaplan en Craig Barnes voor de SciSys Kasparov Companion III, uit uw ROM
vintage-about-tmate = Programma van Julio Kaplan en Craig Barnes voor de Saitek Kasparov Team-Mate, uit uw ROM
vintage-about-scpchess = CXG Sensor Computachess, uit uw ROM
vintage-about-scpchessa = CXG Sensor Computachess, uit uw ROM
vintage-about-ch3008 = CXG Chess 3008, uit uw ROM
vintage-about-master = Chess King Master, uit uw ROM
vintage-about-excal = Mephisto Excalibur, uit uw ROM
vintage-about-excaltm = Mephisto Excalibur WCCC, uit uw ROM
vintage-about-boris25 = Applied Concepts GGM Boris 2.5, uit uw ROM
vintage-about-morphy = Applied Concepts GGM Morphy, uit uw ROM
vintage-about-sandy = Applied Concepts GGM Sandy, uit uw ROM
vintage-about-steinitz = Applied Concepts GGM Steinitz, uit uw ROM
vintage-about-chess = BREA Intellect-02 (3 niveaus), uit uw ROM
vintage-about-chess2 = BREA Intellect-02 (4 niveaus), uit uw ROM
vintage-about-kblitz = Saitek Kasparov Blitz, uit uw ROM
vintage-about-kblitza = Saitek Kasparov Blitz (eerste versie), uit uw ROM
vintage-about-kblitzx = Saitek Kasparov Blitz X, uit uw ROM
vintage-about-kblitzxa = Saitek Kasparov Blitz X (eerste versie), uit uw ROM
vintage-about-prisma = Saitek Kasparov Prisma, uit uw ROM
vintage-about-gk2000a = Saitek Kasparov GK 2000, uit uw ROM
vintage-about-gk2100 = Saitek Kasparov GK 2100, uit uw ROM
vintage-about-gk2000 = Saitek Kasparov GK 2000, uit uw ROM
vintage-about-centurion = Saitek Kasparov Centurion, uit uw ROM
vintage-about-cougar = Saitek Kasparov Cougar, uit uw ROM
vintage-about-tatraina = Saitek Turbo Advanced Trainer, uit uw ROM
vintage-about-tatrain = Saitek Turbo Advanced Trainer, uit uw ROM
vintage-about-chessac = Saitek Kasparov Chess Academy, uit uw ROM
vintage-about-schachak = Mephisto Schachakademie, uit uw ROM
vintage-about-mm6 = Mephisto MM VI, uit uw ROM
vintage-about-sapphire = Novag Sapphire, uit uw ROM
vintage-about-sapphire2 = Novag Sapphire II, uit uw ROM
vintage-about-diamond = Novag Diamond, uit uw ROM
vintage-about-diamond2 = Novag Diamond II, uit uw ROM
vintage-about-zircon2 = Novag Zircon II, uit uw ROM
vintage-about-emerclp = Novag Emerald Classic Plus, uit uw ROM
vintage-about-obsidian = Novag Obsidian, uit uw ROM
vintage-about-ivanto = Excalibur Ivan the Terrible, uit uw ROM
vintage-about-ivant = Excalibur Ivan the Terrible, uit uw ROM
vintage-about-igor = Excalibur Igor, uit uw ROM
vintage-about-egrandmas = Excalibur Grandmaster, uit uw ROM
vintage-about-slegend = CXG Sphinx Legend, uit uw ROM
vintage-about-kchala = Krypton Challenge, uit uw ROM
vintage-about-kchal = Krypton Challenge, uit uw ROM
vintage-about-regency = Krypton Regency, uit uw ROM
vintage-about-cpchess2 = CXG Computachess II, uit uw ROM
vintage-about-pchess = CXG Pocketchess, uit uw ROM
vintage-about-electrio = SciSys Electronic Trio, uit uw ROM
vintage-about-mk12 = SciSys Kasparov Mk 12, uit uw ROM
vintage-about-pmicrodx = Chess King Pocket Micro De-Luxe, uit uw ROM
vintage-about-sdiamond = Novag Star Diamond, uit uw ROM
vintage-about-ssapphire = Novag Star Sapphire, uit uw ROM
vintage-about-fcc20 = Tasc The Final ChessCard 2.0 (G65SC02, 5 MHz), uit uw ROM
vintage-about-fcc36 = Tasc The Final ChessCard 3.6 (G65SC02, 5 MHz), uit uw ROM
vintage-about-fcc10 = Tasc The Final ChessCard 1.0 (G65SC02, 5 MHz), uit uw ROM
vintage-about-fcc15 = Tasc The Final ChessCard 1.5 (G65SC02, 5 MHz), uit uw ROM
vintage-about-sjunior = CXG Sphinx Junior, uit uw ROM
vintage-about-sroyal = CXG Sphinx Royal, uit uw ROM
vintage-about-granada = CXG Sphinx Granada, uit uw ROM
vintage-about-supra = CXG Sphinx Supra, uit uw ROM
vintage-about-osa_maestroa = Saitek Maestro A1 (Galileo, OSA), uit uw ROM
vintage-about-osa_maestro = Saitek Maestro D1 (Galileo, OSA), uit uw ROM
vintage-about-osa_maestroa2 = Saitek Maestro A2 (Galileo, OSA), uit uw ROM
vintage-about-osa_maestrob1 = Saitek Maestro B1 (Galileo, OSA), uit uw ROM
vintage-about-osa_maestrob2 = Saitek Maestro B2 (Galileo, OSA), uit uw ROM
vintage-about-osa_maestrob3 = Saitek Maestro B3 (Galileo, OSA), uit uw ROM
vintage-about-osa_maestroc1 = Saitek Maestro C1 (Galileo, OSA), uit uw ROM
vintage-about-osa_maestroc2 = Saitek Maestro C2 (Galileo, OSA), uit uw ROM
vintage-about-osa_maestroc3 = Saitek Maestro C3 (Galileo, OSA), uit uw ROM
vintage-about-osa_maestrod2 = Saitek Maestro D2 (Galileo, OSA), uit uw ROM
vintage-about-osa_maestrodp = Saitek Maestro D+ (Galileo, OSA), uit uw ROM
vintage-about-osa_maestrodpp = Saitek Maestro D++ (Galileo, OSA), uit uw ROM
vintage-about-osa_analystb = Saitek Analyst B (Renaissance, OSA), uit uw ROM
vintage-about-osa_analystc1 = Saitek Analyst C1 (Galileo, OSA), uit uw ROM
vintage-about-osa_analystc2 = Saitek Analyst C2 (Galileo, OSA), uit uw ROM
vintage-about-osa_analystc3 = Saitek Analyst C3 (Galileo, OSA), uit uw ROM
vintage-about-osa_analystd1 = Saitek Analyst D1 (Galileo, OSA), uit uw ROM
vintage-about-osa_analyst = Saitek Analyst D2 (Galileo, OSA), uit uw ROM
vintage-about-osa_analystdp = Saitek Analyst D+ (Galileo, OSA), uit uw ROM
vintage-about-osa_analystdpp = Saitek Analyst D++ (Galileo, OSA), uit uw ROM
vintage-about-osa_bforce = Saitek Brute Force (Galileo, OSA), uit uw ROM
vintage-about-osa_sparc = Saitek Kasparov SPARC 518 (Galileo, OSA), uit uw ROM
vintage-about-osa_sparc512a = Saitek Kasparov SPARC 512A (Galileo, OSA), uit uw ROM
vintage-about-risc2500 = Saitek RISC 2500 1.04 (ARM2), uit uw ROM
vintage-about-risc2500a = Saitek RISC 2500 1.03 (ARM2), uit uw ROM
vintage-about-montreux = Mephisto Montreux (ARM2), uit uw ROM
vintage-about-chessm31 = Tasc ChessMachine DR (ARM2), The King 2.2, vanaf uw diskette
vintage-about-tascr30 = Tasc R30 King 2.50 (ARM60), uit uw ROM
vintage-about-tascr30a = Tasc R30 King 2.20 (ARM60), uit uw ROM
vintage-about-tascr30b = Tasc R30 King 2.23 (ARM60), uit uw ROM
vintage-about-tascr30g = Tasc R30 Gideon (ARM60), uit uw ROM
vintage-about-tascr40 = Tasc R40 King 2.50 (ARM60, 40 MHz), uit uw ROM
vintage-about-tascr40a = Tasc R40 King 2.20 (ARM60, 40 MHz), uit uw ROM
vintage-about-tascr40b = Tasc R40 King 2.23 (ARM60, 40 MHz), uit uw ROM
vintage-about-tascr40g = Tasc R40 Gideon (ARM60, 40 MHz), uit uw ROM
vintage-about-mrisc = Mephisto RISC 1.2 (ARM2), uit uw ROM
vintage-about-mrisca = Mephisto RISC 1.0 (ARM2), uit uw ROM
vintage-about-mrisc2 = Mephisto RISC II (ARM2), uit uw ROM
vintage-about-turochamp = De papieren machine van Turing en Champernowne: voor beginners

## The time zones' cities, by their IANA names (Europe/Paris: city-europe-paris).
## A language may use its own names for them: Munich, München; Vienna, Vienne, Wien.

city-europe-amsterdam = Amsterdam
city-europe-andorra = Andorra
city-europe-athens = Athene
city-atlantic-azores = Azoren
city-europe-belgrade = Belgrado
city-europe-berlin = Berlijn
city-europe-bratislava = Bratislava
city-europe-brussels = Brussel
city-europe-bucharest = Boekarest
city-europe-budapest = Boedapest
city-atlantic-canary = Canarische Eilanden
city-europe-chisinau = Chisinau
city-europe-copenhagen = Kopenhagen
city-europe-dublin = Dublin
city-europe-gibraltar = Gibraltar
city-europe-helsinki = Helsinki
city-europe-istanbul = Istanboel
city-europe-kaliningrad = Kaliningrad
city-europe-kyiv = Kyiv
city-europe-lisbon = Lissabon
city-europe-ljubljana = Ljubljana
city-europe-london = Londen
city-europe-luxembourg = Luxemburg
city-europe-madrid = Madrid
city-europe-malta = Malta
city-europe-minsk = Minsk
city-europe-monaco = Monaco
city-europe-moscow = Moskou
city-asia-nicosia = Nicosia
city-europe-oslo = Oslo
city-europe-paris = Parijs
city-europe-podgorica = Podgorica
city-europe-prague = Praag
city-atlantic-reykjavik = Reykjavik
city-europe-riga = Riga
city-europe-rome = Rome
city-europe-samara = Samara
city-europe-sarajevo = Sarajevo
city-europe-skopje = Skopje
city-europe-sofia = Sofia
city-europe-stockholm = Stockholm
city-europe-tallinn = Tallinn
city-europe-tirane = Tirana
city-europe-vienna = Wenen
city-europe-vilnius = Vilnius
city-europe-warsaw = Warschau
city-europe-zagreb = Zagreb
city-europe-zurich = Zürich
city-america-anchorage = Anchorage
city-america-asuncion = Asunción
city-america-bogota = Bogota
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
city-america-havana = Havana
city-america-jamaica = Jamaica
city-america-la-paz = La Paz
city-america-lima = Lima
city-america-los-angeles = Los Angeles
city-america-mexico-city = Mexico-Stad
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
city-asia-baku = Bakoe
city-asia-bangkok = Bangkok
city-asia-beirut = Beiroet
city-asia-colombo = Colombo
city-asia-dhaka = Dhaka
city-asia-dubai = Dubai
city-asia-ho-chi-minh = Ho Chi Minhstad
city-asia-hong-kong = Hongkong
city-asia-jakarta = Jakarta
city-asia-jerusalem = Jeruzalem
city-asia-kabul = Kabul
city-asia-karachi = Karachi
city-asia-kathmandu = Kathmandu
city-asia-kolkata = Calcutta
city-asia-kuala-lumpur = Kuala Lumpur
city-asia-manila = Manilla
city-asia-novosibirsk = Novosibirsk
city-asia-qatar = Qatar
city-asia-riyadh = Riyad
city-asia-seoul = Seoul
city-asia-shanghai = Shanghai
city-asia-singapore = Singapore
city-asia-taipei = Taipei
city-asia-tashkent = Tasjkent
city-asia-tbilisi = Tbilisi
city-asia-tehran = Teheran
city-asia-tokyo = Tokio
city-asia-ulaanbaatar = Ulaanbaatar
city-asia-vladivostok = Vladivostok
city-asia-yangon = Yangon
city-asia-yekaterinburg = Jekaterinenburg
city-asia-yerevan = Jerevan
city-africa-abidjan = Abidjan
city-africa-accra = Accra
city-australia-adelaide = Adelaide
city-africa-algiers = Algiers
city-pacific-auckland = Auckland
city-australia-brisbane = Brisbane
city-africa-cairo = Caïro
city-africa-casablanca = Casablanca
city-africa-dakar = Dakar
city-australia-darwin = Darwin
city-pacific-fiji = Fiji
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

palette-green = Groen
palette-slate = Leisteen
palette-walnut = Walnoot

local-player = Lokale speler
player-locked = Rond de activiteit af
temporary-guest = Niet opslaan
player-active = Actief
player-loading = Laden…

share-title = Naar Lichess sturen
share-ask = Na afloop vragen
share-always = Altijd
broadcast-sign-in = Uitzenden toestaan
broadcast-scope = Opnieuw aanmelden en toestemming geven om Lichess-studies te bewerken?
broadcast-live = Lichess-uitzending
broadcast-warning = Iedereen met de link kan namen en zetten zien.
broadcast-start = Uitzenden
broadcast-stop = Uitzending stoppen
share-includes = Met namen en coachnotities
share-enable = Volgende partijen automatisch sturen?
share-warning = Iedereen met de link kan de namen en coachnotities lezen.
share-confirm = Naar Lichess sturen?
share-send = Sturen
share-sending = Bezig met sturen…
share-sent = Partij verstuurd
share-invalid = Kies een voltooide lokale partij.
share-unavailable = De partij kon niet worden gelezen.
share-not-saved = De verzendkeuze kon niet worden opgeslagen.
share-moves = { $n } zetten
vintage-about-cmking05o = ChessMachine DR The King 0.5 (June) (ARM), uit uw ROM
vintage-about-cmking05 = ChessMachine DR The King 0.5 (ARM), uit uw ROM
vintage-about-cmking10 = ChessMachine DR The King 1.0 (ARM), uit uw ROM
vintage-about-cmking20 = ChessMachine DR The King 2.0 (ARM), uit uw ROM
vintage-about-cmking220 = ChessMachine DR The King 2.20 (ARM), uit uw ROM
vintage-about-cmking254 = ChessMachine DR The King 2.54 (ARM), uit uw ROM
vintage-about-cmtking220 = ChessMachine DR The King 2.20 Tasc R30 (ARM), uit uw ROM
vintage-about-cmtking223 = ChessMachine DR The King 2.23 Tasc R30 (ARM), uit uw ROM
vintage-about-cmtking250 = ChessMachine DR The King 2.50 Tasc R30 (ARM), uit uw ROM
vintage-about-cmsrisc103 = ChessMachine DR The King 1.99 Saitek RISC 2500 1.03 (ARM), uit uw ROM
vintage-about-cmsrisc104 = ChessMachine DR The King 1.99 Saitek RISC 2500 1.04 (ARM), uit uw ROM
vintage-about-cmmontreux = ChessMachine DR The King 2.1 Mephisto Montreux (ARM), uit uw ROM
vintage-about-cmmrisc0 = ChessMachine DR Rebel 0.20 Mephisto RISC 1.0 (ARM), uit uw ROM
vintage-about-cmmrisc1 = ChessMachine DR Rebel 0.21 Mephisto RISC 1.2 (ARM), uit uw ROM
vintage-about-cmmrisc2 = ChessMachine DR Rebel 2.31 Mephisto RISC II (ARM), uit uw ROM
vintage-about-cmgideon17 = ChessMachine DR Gideon 1.7 (ARM), uit uw ROM
vintage-about-cmgideon21 = ChessMachine DR Gideon 2.1 (ARM), uit uw ROM
vintage-about-cmgide21n = ChessMachine DR Gideon 2.1+ (1 MiB) (ARM), uit uw ROM
vintage-about-cmgideon30 = ChessMachine DR Gideon 3.0 (ARM), uit uw ROM
vintage-about-cmgideon31 = ChessMachine DR Gideon 3.1 Madrid (ARM), uit uw ROM
vintage-about-c7010 = Videopac C7010 Chess Module (Z80), uit uw ROM
vintage-about-vicsarg2 = VIC-20 Sargon II (6502), uit uw ROM
vintage-about-a8chess = Atari 800 Chess (6502), uit uw ROM
vintage-about-a8comp = Atari 800 Computer Chess (6502), uit uw ROM
vintage-about-schach = Channel F Schach (F8), uit uw ROM
vintage-about-zx1k = ZX81 1K ZX Chess (Z80), uit uw ROM
vintage-about-zx1ks = ZX81 1K ZX Chess (Sinclair) (Z80), uit uw ROM
vintage-about-supchesss = ZX81 Super Chess (Softsync) (Z80), uit uw ROM
vintage-about-supchess = ZX81 Super Chess (Z80), uit uw ROM
vintage-about-aqchess = Aquarius Chess (Z80), uit uw ROM
vintage-about-zxchess1 = ZX81 ZX Chess I (Z80), uit uw ROM
vintage-about-zxchess2i = ZX81 ZX Chess II (I.P.S.) (Z80), uit uw ROM
vintage-about-zxchess2im = ZX81 ZX Chess II (Improved) (Z80), uit uw ROM
vintage-about-zxchess2 = ZX81 ZX Chess II (Z80), uit uw ROM
vintage-about-zxchess = ZX81 Chess (Z80), uit uw ROM
vintage-about-zxchessmg = ZX81 Chess (Mikro-Gen) (Z80), uit uw ROM
vintage-about-zxchessmgo = ZX81 Chess (Orange) (Z80), uit uw ROM
vintage-about-zxchesstx = ZX81 Chess (Timex) (Z80), uit uw ROM
vintage-about-zxchessty = ZX81 Chess (Typed) (Z80), uit uw ROM
vintage-about-spechess = ZX Spectrum Chess (Z80), uit uw ROM
vintage-about-m5chess = Sord M5 Masterchess (Z80), uit uw ROM
vintage-about-msxchess = MSX Computer Chess (Z80), uit uw ROM
vintage-about-segachss = Master System Sega Chess (Z80), uit uw ROM
vintage-about-comchess = Atari 2600 Computer Chess (prototype) (6502), uit uw ROM
vintage-about-videochs = Atari 2600 Video Chess (6502), uit uw ROM
vintage-about-videochse = Atari 2600 Video Chess (PAL) (6502), uit uw ROM
vintage-about-videochse1 = Atari 2600 Video Chess (PAL, set 2) (6502), uit uw ROM
