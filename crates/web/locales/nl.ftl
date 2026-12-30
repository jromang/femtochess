### FemtoChess Web's texts in Dutch, one line each. `node tools/web/locales.mjs` makes the
### page's modules from them, with those it takes from the device's own texts (crates/i18n).

## Words used on many views
previous-move = Vorige zet
next-move = Volgende zet
toggle-favourite = Favoriet in- of uitschakelen
test-voice = Stem testen
starting-position = Beginstelling
chessboard = Schaakbord
empty-square = Leeg veld

back = Terug
next = Volgende
edit = Bewerken
delete = Verwijderen
save = Opslaan
save-a-copy = Kopie opslaan
search = Zoeken
select = Selecteren
import = Importeren
download = Downloaden
preview = Voorbeeld
unavailable = Niet beschikbaar
this-browser = Deze browser
on-device = Op apparaat
changes-saved = Opgeslagen
try-again = Opnieuw
invalid-request = Ongeldig bestand of verzoek
wins-draws-losses = Winst / remise / verlies
evaluation-for-white = Evaluatie voor wit
opening = Opening
position = Stelling
side = Kleur
player = Speler
game-over = Partij afgelopen
invalid-position = Ongeldige stelling
board-busy = Wacht tot het bord vrij is
occupancy-only = Alleen bezette velden worden herkend. Controleer stukken en kleuren.
physical-board = Fysiek bord
board-disconnected = Bord niet verbonden
keyboard-use = Via toetsenbord spelen
keyboard-confirm = Hier zetten invoeren en zetten op het bord negeren?
keyboard-active = Toetsenbord actief
keyboard-notation = Je zet · Nf3 of g1f3
keyboard-play = Zet spelen
keyboard-return = Terug naar het bord
keyboard-handover = De stelling moet overeenkomen. Verder spelen op het bord?
keyboard-mismatch = Zet de stukken zoals op het scherm en probeer opnieuw.
keyboard-illegal = Ongeldige zet. Gebruik SAN of coördinaten.
calibrate-certabo = Certabo leert de stukken herkennen. Zet de stukken in de beginstelling. Plaats eventuele extra dames op d3 en d6.
show-solution = Toon oplossing
no-games = Geen partijen
random = Willekeurig

## Navigation
confirm-on-device = Bevestig op het apparaat
local-engine = Lokale engine
use-engine = Gebruiken
refresh-connections = Verbindingen vernieuwen

games = Partijen
analyse = Analyse
train = Trainen
vintage = Vintage
duel = Vintage-toernooi
duel-guest = Alleen de bedenktijd telt. Als gast verlies je je voortgang bij het verlaten.
duel-points = Punten
duel-openings = Voer maximaal drie openingen in, één per regel in Engelse algebraïsche notatie. Laat leeg om vanaf het diagram te spelen. Elke opening wordt met verwisselde kleuren herhaald. De vergelijking gebruikt de eerste regel.
duel-clock = Alleen de bedenktijd telt. Bij het verlaten wordt de match gepauzeerd. De voortgang blijft in deze browser voor deze speler bewaard.
duel-flag = Tijdoverschrijding
duel-resigns = Opgave
duel-limit = Remise bij de zetlimiet
vintage-failure = Een Vintage-engine kon geen legale zet berekenen. Er is geen punt toegekend.
duel-discard = Het toernooi en de opgeslagen partijen verwijderen?
duel-changed = Een ander tabblad heeft dit toernooi gewijzigd. Open het opnieuw.
results = Resultaten

## Pairing and the connection

connect = Verbinden
enter-pin = Voer de pincode uit Instellingen › FemtoChess Web in.
connected = Verbonden
access-ended = Het bord herkent deze browser niet meer. Koppel hem opnieuw.
reader-title = API-sleutels voor leestoegang
reader-warning = Gebruik een vertrouwd lokaal netwerk. HTTP is niet versleuteld. Elke sleutel blijft geldig tot je hem intrekt of FemtoChess Web uitschakelt.
reader-library = Opgeslagen partijen (PGN)
reader-progress = Voortgang van de speler
reader-catalogue = Vintage-catalogus
reader-grant = Sleutel maken
reader-revoke = Sleutel intrekken
reader-secret = Kopieer deze sleutel naar je toepassing. Je krijgt hem maar één keer te zien.
wrong-pin = Onjuiste of verlopen pincode
board-unreachable = Het bord antwoordt niet
request-refused = Het bord kan dit nu niet doen
no-answer = Het bord is bezig. Probeer het opnieuw.
page-outdated = Deze pagina past niet bij het bord. Laad ze opnieuw.
online-game = Niet tijdens een onlinepartij
phone-in-use = Een telefoonapp gebruikt het bord
interrupted-game = Een onderbroken partij wacht op uw antwoord op het apparaat
game-changed = De partij is intussen veranderd. Probeer het opnieuw.
game-paused = Hervat eerst de partij
game-in-progress = Speel eerst de partij uit
not-on-this-device = Dit apparaat kan dit niet
choice-gone = Deze keuze wordt niet meer aangeboden. Open de pagina opnieuw.
missing-part = Een engine, stem of boek ontbreekt op de kaart
transfer-interrupted = De overdracht is onderbroken
no-card = Er zit geen kaart in het apparaat
card-failed = De kaart kan niet worden gelezen of beschreven

## The live game

live-game = Live partij
phase-waiting = Zet de stukken op
phase-turn = Jouw beurt
phase-thinking = Denkt na
phase-move = Zet uitvoeren
pause = Pauze
resume = Hervatten
take-back = Terugnemen
move-now = Zet nu
switch-sides = Wissel kleur
flip = Draaien
clock = Klok
scoresheet = Notatieformulier
spectator-link = Toeschouwerlink
invite-player = Speler uitnodigen
invite-colour = Kleur van de gast
invite-scope = Iedereen met de link op het lokale netwerk kan met deze kleur spelen tot de uitnodiging eindigt. Deel de link privé.
invite-link = Spelerslink
invite-wait = Wachten op het bord
invite-stop = Uitnodiging beëindigen
invite-confirm = Partij beëindigen en spelerslink intrekken?
invite-ended = Deze uitnodiging is afgelopen.
broadcast-warning = Iedereen met de link ziet namen en zetten. Na het stoppen blijft de partij op Lichess staan.
broadcast-delay = Vertraging (seconden)
broadcast-scope = Bewerken van Lichess-studies toestaan
broadcast-request = Uitzending aanvragen
broadcast-starting = Uitzending maken…
broadcast-failed = Uitzending mislukt. Controleer het apparaat.
invalid-broadcast = Gebruik 3 tot 80 tekens per naam en een vertraging van 0 tot 3600 seconden.
club = Cluboverzicht
club-table = Bord
club-project = Projectie / OBS
club-add = Link toevoegen
club-info = Alleen kijken. Voeg per bord een toeschouwerlink toe. Ga terug met Esc of tik op de projectie.
club-invalid = Voer een lokale toeschouwerlink in.
club-duplicate = Dit bord staat al in de lijst.
club-limit = Verwijder een bord om een ander toe te voegen.
replay = Naspelen
replace-game = Huidige partij vervangen?

## A new game

opponent = Tegenstander
level = Niveau
module = Module
auto = Auto
time-control = Speeltempo
tutor = Coach
mistakes = Fouten
book = Boek
book-choice = Boekzet
book-weighted = Gewogen loting
book-highest = Hoogste gewicht
book-minimum = Minimumaandeel
book-moves = Laatste boekzet (wit en zwart)
book-unlimited = Geen limiet
book-scope = Maia en klassieke schaakcomputers spelen hun eigen openingen. Als geen zet voldoet, gaat de engine rekenen.
off = Uit
start = Start
duplicate = Dupliceren
save-on-device = Opslaan op apparaat
profiles = Profielen
name-already-used = Naam al in gebruik
invalid-profile-name = Ongeldige profielnaam (max. 24 tekens)
profiles-changed = De profielen zijn veranderd. Open Nieuwe partij opnieuw.
too-many-profiles = Het apparaat kan geen profielen meer bewaren

## The library of games

collection = Collectie
tags = Labels
event = Evenement
date = Datum
place = Plaats
round = Ronde
main-line = Hoofdlijn
files = Bestanden
file-not-found = Dit bestand staat niet meer op de kaart
file-too-large = Dit bestand is leeg of te groot
file-exists = De kaart heeft al een bestand met deze naam
invalid-file-name = Deze bestandsnaam kan niet op de kaart
invalid-games = Een partij in dit bestand is onleesbaar
choose-a-file = Kies een bestand of plak een partij

## Lichess

destination = Bestemming
lichess-link = Openbare link naar partij, studie of hoofdstuk
lichess-link-invalid = Ongeldige Lichess-link
lichess-private = Privé of niet beschikbaar op Lichess
lichess-too-long = Importlimiet voor Lichess overschreden
lichess-busy = Lichess is bezet. Wacht even en probeer het opnieuw.
lichess-unreachable = Lichess niet bereikbaar
no-moves = Geen zetten
games-only = Alleen partijen
not-a-repertoire = Ongeschikt als repertoire. Probeer Partijen.
chapter = Hoofdstuk

## A replayed game and its analysis

end = Einde
play-from-here = Vanaf hier spelen
move-time = Zettijd
guess-move = Raad de volgende zet
guess-notation = Zet · Nf3 of g1f3
guess-other = Geldige zet. Er werd een andere zet gespeeld.
guess-illegal = Ongeldige zet in deze stelling.
guess-piece = Hand en brein · Noem het stuk
mark-diagram = Markeren en delen
lesson-title = Gedeeld diagram
lesson-share = Diagram delen
lesson-stop = Delen stoppen
lesson-audience = Iedereen met de toeschouwerslink kan deze stelling en de markeringen twee minuten zien. Deel opnieuw om ze bij te werken.
lesson-shared = Diagram gedeeld.
lesson-stopped = Diagram verwijderd.
mark-example = Veld of pijl · e4 of e2e4
mark-toggle = Toevoegen of verwijderen
analyse-game = Partij analyseren
cancel-analysis = Analyse annuleren
resume-analysis = Analyse hervatten
analysis-stopped = Analyse gestopt
analysis-complete = Analyse voltooid
analysing = Bezig met analyseren…
turning-points = Keerpunten
alternative = Alternatief
analysis-too-long = Analyse beperkt tot 512 halve zetten
no-analysis-engine = De analyse-engine staat niet op de kaart
analysis-ended = Het bord heeft deze analyse beëindigd
invalid-moves = Deze zetten kunnen niet worden nagespeeld
add-to-training = Aan training toevoegen

## The position editor

setup = Opstelling
live = Live
copy-fen = FEN kopiëren
fen-copied = FEN gekopieerd
copy-fen-by-hand = Kopieer de geselecteerde FEN.
import-fen-first = Importeer eerst de FEN.
finish-editing = Kies Spelen om af te ronden.
clear-board = Bord leegmaken
photo-import = Diagram importeren
photo-local = PNG of JPEG tot 12 MiB. De foto blijft in deze browser.
photo-invalid = Kies een leesbare PNG- of JPEG-afbeelding.
photo-size = Minstens 96 pixels per zijde en maximaal 24 megapixels.
photo-frame = Gebruik het hele bord of markeer de vier hoeken met de klok mee vanaf linksboven
photo-corners = Controleer de hoeken en hun volgorde.
photo-reset = Hoeken wissen
photo-check = Veld bevestigen
photo-review = Controleer stukken en oriëntatie. Stel de beurt en de rokaderechten in de editor in.
photo-edit = Editor openen
en-passant = En passant
guide-placement = Plaatsing controleren
pause-to-set-up = Partij pauzeren om de stukken op te zetten?
board-matches = Opstelling klopt
explore-variations = Varianten verkennen
save-as-puzzle = Opslaan als puzzel
analyse-on-device = Op apparaat analyseren

## Variations

pause-to-explore = Partij pauzeren om varianten te verkennen?
return-to-game = Terug naar partij
arrows = Pijlen
clear-arrows = Pijlen wissen
no-analysis-available = Geen analyse beschikbaar
variation-limit-reached = Variantenlimiet bereikt
compare-moves = Zetten vergelijken
compare-engines = Engines vergelijken
engine-sharing = Kies gekoppelde computers die de stelling en zetten ontvangen. Ze analyseren om de beurt.
engine-pair = Koppel een andere computer in de apparaatinstellingen om engines te vergelijken.
engine-arrow = Toon deze variant op het bord
engine-queued = In de wachtrij
maia-elo = Maia-elo
played-games = Gespeelde partijen
all-ratings = Alle ratings
same-elo-band = Zelfde elo-groep
move = Zet
played = Gespeeld
outside-the-selection = Buiten de selectie

## The player's own openings

my-games = Mijn partijen
personal-opening-explorer = Mijn openingen
opening-tree = Openingsboom
first-departure = Eerste afwijking
small-sample = Kleine steekproef
top-eight-moves = Acht meest gespeelde zetten
index-limit-reached = Indexlimiet bereikt
skipped = Overgeslagen
leave-exploration = Verkenning sluiten en partij hervatten?
search-by-player = Speler zoeken

## The repertoire editor

new-repertoire = Nieuw repertoire
edit-repertoire = Repertoire bewerken
add-a-branch = Speel een zet om een variant toe te voegen
make-main-line = Maak hoofdvariant
missing-replies = Ontbrekende antwoorden
comment = Commentaar
discard-changes = Wijzigingen verwerpen?
update-repertoire = Dit repertoire bijwerken?
delete-moves = Deze zet en de vervolgen verwijderen?
start-on-board = Op het bord trainen?
follow-the-board = Volg het scherm op het bord
repertoire-changed = Bijwerken mislukt. Herlaad of bewaar een kopie.
unsupported-start = Beginstelling niet ondersteund
repertoire-too-long = Repertoire te lang voor het bord
invalid-comment = Ongeldige opmerking
play-a-move-first = Speel eerst een zet
duplicate-variation = Dubbele variant

## Training

new-player = Nieuwe speler
to-review = Te herhalen
solved = Opgelost
correct = Juist
repeat-missed = Fouten herhalen
training-empty = Importeer een partij met tutorcommentaar of voeg keerpunten uit de analyse toe.
no-exercises = Geen oefeningen
exercise-limit-reached = Oefenlimiet bereikt
player-limit-reached = Spelerslimiet bereikt
could-not-save-progress = Voortgang opslaan mislukt
on-screen = Op het scherm
check-move = Zet controleren
play-then-check = Speel je zet en controleer die.
reply = Antwoord
restore-board = Herstel de stelling voor je verder speelt.

## Puzzles

puzzles = Opgaven
puzzle-collections = Puzzelverzamelingen
my-puzzles = Mijn puzzels
teacher-import = ROM van Novag Chess Teacher laden
teacher-not-found = Het gekozen bestand bevat de ROM van de Chess Teacher niet.
teacher-invalid = De oefeningen van de Chess Teacher kunnen niet worden gelezen.
new-puzzle = Nieuwe puzzel
goal = Doel
find-the-move = Vind de zet
win = Winnen
defend = Verdedigen
endgames = Eindspelen
solution = Oplossing
solution-help = Voer beide kleuren in en eindig met je eigen zet. Maximaal 21 halve zetten.
invalid-solution = Ongeldige oplossing
already-in-collection = Al in de verzameling
delete-puzzle = Puzzel verwijderen?
start-session = Sessie starten
resume-session = Sessie hervatten
replace-session = Opgeslagen sessie vervangen?
discard = Verwijderen
discard-session = Sessie verwijderen?
session-length = Aantal puzzels
scheduled-start = Geplande start
schedule = Plannen
choose-future-time = Kies een tijd in de toekomst

## Results

rated-games = Getelde partijen
rating = Rating
provisional = Voorlopig
failed = Mislukt
streak = Reeks
unknown-date = Datum onbekend
assistance = Hulp
assisted = Met hulp
unassisted = Zonder hulp
unknown = Onbekend
engine = Engine
unfinished = Onvoltooid
errors-per-game = Gemarkeerde fouten per partij
annotated-games = Geannoteerde partijen

## The vintage collection
loading-programs = Schaakcomputers laden…
processor = Processor
rom-builtin = Ingebouwd
rom-complete = Volledige ROM-set
rom-incomplete = Onvolledige of beschadigde ROM-set
rom-missing = ROM-set ontbreekt

installed = Geïnstalleerd
verify-item = Controleren
item-unchecked = Niet gecontroleerd
item-verified = Gecontroleerd
item-repair = Herstel opgenomen in de voorgestelde update
item-unreadable = Bestand niet leesbaar
favourites = Favorieten
share-cid = CID en pad delen met gateway.pinata.cloud?
rom-link-help = Gebruik voor CID-controle of WebTorrent het HTTPS-installatieprogramma en importeer de ROM-zip hier.
rom-link-invalid = Voer een HTTPS-link of een IPFS-adres in
rom-direct = Link op het apparaat importeren
rom-direct-confirm = Dit HTTPS-archief naar de SD-kaart downloaden en alle volledige sets installeren? Bestaande sets blijven behouden.
download-failed = Dit bestand kon niet worden gedownload

## Settings and updates

sound = Geluid
speech-phone = Op deze telefoon
speech-enable = Zetten uitspreken
speech-loading = Stem laden…
speech-card = Stem van de SD-kaart gebruiken
speech-index = De stemindex is onvolledig of ongeldig. Controleer het stempakket op de SD-kaart.
speech-card-failed = De stem van de SD-kaart kan niet worden afgespeeld. Vink de optie uit voor een lokale stem.
speech-volume = Volume
speech-preview = Voorbeeld beluisteren
speech-handover = Zetten alleen op deze telefoon uitspreken
speech-local = De stem blijft in dit tabblad. Houd de pagina na het voorbeeld zichtbaar. Het bord behoudt de geluidssignalen en neemt de zetten binnen vijf seconden weer over als de verbinding wegvalt.
speech-handover-failed = De zetmeldingen konden niet worden overgedragen. Het bord behoudt zijn stem.
speech-unavailable = Geen lokale Nederlandse stem. Gebruik de luidspreker van het bord.
speech-failed = Afspelen mislukt. Schakel de aankondigingen opnieuw in of gebruik de luidspreker van het bord.
say-short = korte rokade
say-long = lange rokade
say-takes = slaat
say-mate = schaakmat
say-check = schaak
essential = Essentieel
diagnostics = Diagnose
open-on-device = Op apparaat openen
confirm-restart = Bevestig het opnieuw opstarten op het apparaat.
update-refused = Controleer de huidige selectie en probeer het opnieuw.

## Backup

backup = Back-up
backup-contents = Partijen, repertoires, profielen, labels en gewijzigde kopteksten.
include-in-zip = Toevoegen aan ZIP
device-settings-and-progress = Instellingen en voortgang
personal-roms = Eigen ROM’s
optional-files = Kies de extra bestanden buiten een partij.
zip-is-private = Houd dit onversleutelde ZIP-bestand privé. Gebruik een vertrouwd netwerk.
download-zip = ZIP downloaden
restore = Herstellen
restored = Hersteld
not-restored = Niet hersteld
new-files = Nieuwe bestanden
identical = Identiek
conflicts = Conflicten
contents = Inhoud
restore-keeps = Bestaande bestanden en lokale wijzigingen blijven behouden.
invalid-backup = Deze ZIP is geen back-up van FemtoChess
invalid-record = Deze instellingen of resultaten zijn onleesbaar
invalid-rom = Deze chips horen niet bij dit ROM

player-locked = Rond de activiteit af
temporary-guest = Niet opslaan
player-active = Actief
player-loading = Laden…
local-players = Lokale spelers
rename-player = Naam wijzigen
select-player = Kies hier of op het apparaat een speler.
guest-temporary = Partijen en voortgang van gasten worden niet opgeslagen.
player-changed = De actieve speler is veranderd. Probeer het opnieuw.
invalid-player-name = Kies een andere naam van maximaal 32 tekens.
visitor-no-library = Een tijdelijke gast heeft geen opgeslagen bibliotheek.
player-failed = De speler kon niet worden geladen of opgeslagen.
