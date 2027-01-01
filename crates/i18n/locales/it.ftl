### FemtoChess's texts in Italian (it), translated from the English reference.
###
### Register: formal, "Lei" (third person, with courtesy capitals: Lei, Suo, Sua, Sue, La, Le).
### Sentences address the player with the Lei imperative ("Scelga la Sua rete"); titles and buttons
### of several words use the infinitive, as Italian interfaces do ("Disporre i pezzi", "Offrire
### patta"); one-word buttons keep the fixed labels of Italian interfaces (Annulla, Chiudi, Riprova,
### Accetta, Rifiuta, Inizia, Gioca, Riprendi, Elimina, Imposta, Prova, Connetti, Accedi, Esci),
### which address nobody. Never "tu".
### Typography: «…» quotation marks without inner spaces; "38%"; the decimal comma in units
### ("3,6 MHz"), the point in version numbers ("Sargon 2.5", "v4.00").
### Terms: partita, mossa, cadenza (a time control, the Clock screen), orologio (the clock itself),
### libro delle aperture, patta, scacco matto, stallo, scacco, abbandono, arrocco, en passant,
### promozione, tratto (the side to move), traversa (a rank); Re, Donna, Torre, Alfiere, Cavallo,
### Pedone; Suggerimento for a hint (the game's button, short of room, says "Consiglio");
### Annulla for Undo (moves taken back are "annullate"); Impostazioni; scacchiera (elettronica)
### for the board; scheda SD, "scheda" for short; Vintage, as Italian uses the word.
### Lichess: Amichevole / Classificata, Bullet, Blitz, Rapid, Classica, IA di Lichess, Sfida.
### Weekdays are capitalised (they always begin a date); months are lowercase, as Italian writes.

## Startup

boot-tables = Lettura tabelle dei finali
boot-engine = Avvio del motore
boot-openings = Caricamento aperture
boot-roms = Verifica ROM

## Words used on many screens

you = Lei
white = Bianco
black = Nero
random = Casuale
start = Inizia
cancel = Annulla
panel-open = Pannello macchina
panel-local = Comando locale
panel-web = Comando web
panel-guided = Gioco guidato
panel-confirm = Azzerare la copia?
panel-more = Altri tasti
panel-yes = Conferma
panel-reset = Azzera
panel-starting = Avvio…
panel-failed = Non disponibile
key-info = Info
key-level = Livello
key-sound = Suono
key-go = Avvia
key-back = Indietro
key-forward = Avanti
key-restore = Ripristina
key-colour = Colore
key-verify = Verifica
key-easy = Facile
key-mate = Matto
key-referee = Arbitro
key-sound-info = Info / Suono
key-display = Schermo
key-left = −
key-right = +
key-yes = Sì
key-no = No
key-best = Migliore
key-priority = Priorità
key-duo = Duo
key-book = Libro
key-moves = Mosse
key-list = Lista
key-board = Scacchiera
pair-tab = Duo
pair-game = Due giocatori
pair-detail = Gioca entrambi i colori sulla scacchiera.
cast-off = Trasmetti
cast-on = Live attiva
rom-import = Importa ROM
rom-fetch = Download sulla scheda SD
rom-install = Installazione programmi
rom-cancelled = Importazione annullata
rom-invalid = Nessun set completo valido
rom-large = Limiti archivio superati
rom-failed = Download interrotto
rom-finished = Importazione completata
rom-existing = già presenti
rom-hide = Nascondi
close = Chiudi
undo = Annulla
# A button that opens the set-up screen ("Disporre i pezzi").
set-up = Disporre
try-again = Riprova
new-game = Nuova partita
accept = Accetta
decline = Rifiuta
forget = Elimina
never = Mai
setting-chosen = { $name }: { $value }
level = Livello { $level }

## Home

home = Home
play-card = Gioca
or-set-up = o disporre i pezzi
analyse = Analisi
online = Online
puzzles = Problemi
openings = Aperture
openings-detail = Da imparare
# "Impostazioni" (204 px) does not fit the tile (191 px).
settings-tile = Opzioni
settings-detail = Wi-Fi, voce…
no-gaia = Gaia assente

## The recorded games of the card, replayed on the screen and on the board

games-title = Partite
games-detail = Da rivedere
games-played = Giocate qui
games-files = File PGN
several-games = Più partite
unreadable-game = Illeggibile
more-games = Mostra altre
no-games-played = Nessuna partita ancora salvata sulla scheda.
no-games-files = Copi dei file PGN nella cartella «games» della scheda per ritrovarli qui.
replay = Rigiocare
replay-cut = Il resto della partita è illeggibile.
replay-set-up = Disponga i pezzi così
replay-set-up-note = Si comincia appena i pezzi sono al loro posto.
replay-play = Giochi questa mossa
replay-end = Fine della partita
take-over = Continuare da qui
game-date =
    { $day ->
        [1] 1º
       *[other] { $day }
    } { $month } { $year }

## The puzzles (Lichess's, from the card)

puzzles-missing = Da installare
puzzle-theme = Tema
puzzle-any = Un po' di tutto
puzzle-any-about = Tutti i temi, come vengono
puzzle-mates = Matti
puzzle-tactics = Tattica
puzzle-stages = Fasi della partita
puzzle-level = Livello
puzzle-easier = Più facile
puzzle-mine = Mio livello
puzzle-harder = Più difficile
puzzle-pieces = Pezzi sulla scacchiera
puzzle-pieces-any = Senza limiti
puzzle-pieces-few = Al massimo 10
puzzle-none = Nessuno sulla scheda: cambi tema, livello o pezzi.
puzzle-set-up = Disponga il problema
puzzle-another = Un altro
puzzle-white-played = Mossa bianca
puzzle-black-played = Mossa nera
puzzle-find = Trovi la mossa migliore e la giochi sulla scacchiera.
puzzle-look = Guardi questo pezzo.
puzzle-solution = Soluzione
puzzle-wrong = Non questa mossa
puzzle-wrong-text = La ritiri e cerchi ancora.
puzzle-right = Giusto! La risposta
puzzle-solved = Risolto
puzzle-over = Finito
puzzle-rated = Livello { $rating }
puzzle-streak = { $count } di fila
puzzle-next = Avanti
theme-mate-in-1 = Matto in 1
theme-mate-in-1-about = Basta una mossa
theme-mate-in-2 = Matto in 2
theme-mate-in-2-about = Due mosse, qualunque risposta
theme-mate-in-3 = Matto in 3
theme-mate-in-3-about = Tre mosse, qualunque risposta
theme-mate-in-4 = Matto in 4
theme-mate-in-4-about = Quattro mosse da prevedere
theme-mate-in-5 = Matto in 5 o più
theme-mate-in-5-about = Un lungo matto forzato
theme-back-rank-mate = Matto del corridoio
theme-back-rank-mate-about = Il re chiuso sulla prima traversa
theme-smothered-mate = Matto affogato
theme-smothered-mate-about = Un cavallo dà matto al re chiuso
theme-fork = Forchetta
theme-fork-about = Un pezzo ne attacca due
theme-pin = Inchiodatura
theme-pin-about = Un pezzo che non può spostarsi
theme-skewer = Infilata
theme-skewer-about = Il pezzo migliore sta davanti
theme-discovered-attack = Attacco di scoperta
theme-discovered-attack-about = Un pezzo si sposta per un altro
theme-double-check = Scacco doppio
theme-double-check-about = Due pezzi danno scacco
theme-deflection = Deviazione
theme-deflection-about = Allontani un difensore
theme-attraction = Adescamento
theme-attraction-about = Attiri un pezzo dove non vuole
theme-sacrifice = Sacrificio
theme-sacrifice-about = Dia materiale per vincere di più
theme-hanging-piece = Pezzo in presa
theme-hanging-piece-about = Un pezzo senza difesa
theme-trapped-piece = Pezzo intrappolato
theme-trapped-piece-about = Un pezzo senza uscita
theme-capturing-defender = Cattura del difensore
theme-capturing-defender-about = Elimini ciò che protegge
theme-clearance = Sgombero
theme-clearance-about = Liberi una casa o una linea
theme-intermezzo = Mossa intermedia
theme-intermezzo-about = Prima una mossa più forte
theme-x-ray-attack = Attacco ai raggi X
theme-x-ray-attack-about = Attacco attraverso un pezzo
theme-advanced-pawn = Pedone avanzato
theme-advanced-pawn-about = Un pedone quasi a promozione
theme-promotion = Promozione
theme-promotion-about = Un pedone diventa un pezzo
theme-kingside-attack = Attacco al re
theme-kingside-attack-about = Contro il re arroccato
theme-quiet-move = Mossa tranquilla
theme-quiet-move-about = Né scacco né presa, ma decisiva
theme-defensive-move = Mossa difensiva
theme-defensive-move-about = La mossa che tiene
theme-zugzwang = Zugzwang
theme-zugzwang-about = Ogni mossa peggiora
theme-opening = Apertura
theme-opening-about = Le prime mosse
theme-middlegame = Mediogioco
theme-middlegame-about = Con donne e pezzi
theme-endgame = Finale
theme-endgame-about = Con pochi pezzi
theme-pawn-endgame = Finale di pedoni
theme-pawn-endgame-about = Solo re e pedoni
theme-knight-endgame = Finale di cavalli
theme-knight-endgame-about = Cavalli e pedoni
theme-bishop-endgame = Finale di alfieri
theme-bishop-endgame-about = Alfieri e pedoni
theme-rook-endgame = Finale di torri
theme-rook-endgame-about = Torri e pedoni
theme-queen-endgame = Finale di donne
theme-queen-endgame-about = Donne e pedoni

## The openings: a repertoire trained on the board, line by line

repertoire = Repertorio
repertoire-known =
    { $count ->
        [one] { $known } di { $count } linea
       *[other] { $known } di { $count } linee
    }
repertoire-new = Nuovo
repertoire-books = Libri
repertoire-no-files = Copi dei file PGN nella cartella «repertoires» della scheda, o scelga un libro delle aperture.
repertoire-no-line = Nessuna mossa per questo colore.
repertoire-unreadable = Illeggibile: ne scelga un altro.
opening-side = Lei gioca
opening-moves = Le Sue mosse
opening-from-memory = A memoria
opening-show = Mostra
opening-set-up = Disponga i pezzi
opening-next-set-up = Linea seguente
opening-from-start = La linea parte dalla prima mossa.
opening-back-reply = Ritorno alla mossa { $number }: un'altra risposta.
opening-back-move = Ritorno alla mossa { $number }: un'altra mossa Sua.
opening-your-move = Tocca a Lei
opening-other = Stavolta non questa: un'altra mossa.
opening-wrong = Fuori dal repertorio
opening-leave = Lascia la linea
opening-done = Linea finita
opening-missed =
    { $count ->
        [one] { $count } mancata
       *[other] { $count } mancate
    }
opening-again = Questa linea tornerà.
opening-play-on = Continua
opening-next = Seguente

## The set-up screen (no game in progress), and a game a power cut interrupted

set-up-title = Disporre i pezzi
set-up-hint =
    Posizione iniziale: Lei ha il Bianco.
    Invertita: Lei ha il Nero.
board-disconnected = Scacchiera scollegata
board-lost-set-up =
    Scacchiera scollegata.
    La colleghi per giocare.
interrupted-title = Partita interrotta
interrupted-hint = Per continuare, rimetta i pezzi così, oppure:
resume = Riprendi
interrupted-detail =
    Mossa { $move } · Lei ha il { $side ->
        [white] Bianco
       *[black] Nero
    }
set-up-a-position-button = Impostare una posizione

## New game

# "Nuova partita" (216 px) does not fit the title's room (about 190 px).
new-game-title = Partita
human-like = Umano
strong = Forte
vintage = Vintage
elo = Elo
# Under Maia's Elo, in very little room: the player's own rating.
you-rated = Lei { $elo }
gaia-about = Il motore di Jean-François Romang e David Rabel, a piena forza
rom-missing = ROM assente dalla scheda: aggiunga la Sua con l'installer di FemtoChess
vintage-module = Modulo · { $name }
vintage-no-module = Nessun modulo
vintage-level = Livello { $level } · { $pace }
vintage-pace-seconds-a-move = { $seconds } s per mossa
vintage-pace-minutes-a-move = { $minutes } min per mossa
vintage-pace-minutes-a-game = { $minutes } min per partita
vintage-pace-moves-in-hours =
    { $moves ->
        [one] { $moves } mossa in { $hours } h
       *[other] { $moves } mosse in { $hours } h
    }
vintage-pace-moves-in-minutes =
    { $moves ->
        [one] { $moves } mossa in { $minutes } min
       *[other] { $moves } mosse in { $minutes } min
    }

## The clock screen

# The time control: the Clock screen's title, the New game screen's tile.
clock = Cadenza
per-move = Per mossa
depth = Profondità
nodes = Nodi
a-move = a mossa
# Under a number in a narrow tile: "profondità" does not fit.
depth-unit = prof.
nodes-unit = nodi
clock-mode-game = Partita
clock-mode-tournament = Torneo
clock-mode-move = Mossa
clock-mode-depth = Prof.
clock-mode-nodes = Nodi
cadence-depth = profondità { $depth }
cadence-nodes = nodi { $nodes }

## The player's own time controls

custom = Altro
custom-clock = Il Suo tempo
field-minutes = Minuti
field-increment = Incremento
field-moves = Mosse
field-then = Poi
unit-minutes = min
unit-seconds = s
custom-exactly = Esatto
custom-on-average = In media
custom-game = { $minutes } min ciascuno, più { $increment } s per mossa
custom-sudden = { $minutes } min ciascuno per tutta la partita
custom-tournament = { $moves } mosse in { $minutes } min, poi { $then } min
custom-tournament-increment = { $moves } mosse in { $minutes } min, poi { $then } min, più { $increment } s per mossa
custom-exact = { $seconds } s per mossa, mai di più
custom-average = Circa { $seconds } s per mossa: di più se è difficile, meno se è facile
custom-depth = L'avversario calcola { $depth } semimosse, senza orologio
custom-nodes = L'avversario esamina { $nodes } posizioni per mossa, senza orologio
custom-use = Usa { $clock }

## The vintage machines' picker

recent = Recenti
strength = Forza
maker = Marca
near = circa
by-year = per anno
other-makers = Altri
not-affiliated = Nomi e marchi appartengono ai rispettivi titolari; FemtoChess non è affiliato ad alcuno di essi.
no-recent = Qui compaiono le macchine scelte; quelle con la stella vi restano.
# A version of a program ("la versione consigliata").
recommended = consigliata
on-card = { $count } sulla scheda
maker-programs =
    { $count ->
        [one] 1 programma
       *[other] { $count } programmi
    }
maker-programs-on-card =
    { $count ->
        [0] nessuno sulla scheda
       *[other] { $count } sulla scheda
    }
not-on-card = Assenti dalla scheda · { $count }

## The set-up screen: the link to the e-board

link-waiting-on-device = In attesa della scacchiera sulla porta USB-A…
link-waiting-on-device-or-bluetooth = In attesa della scacchiera sulla porta USB-A o via Bluetooth…
link-waiting-on = In attesa della scacchiera su { $port }…
link-connected = Scacchiera: { $name }
link-lost = Scacchiera scollegata: { $why }
link-unplugged = Scacchiera scollegata
link-unanswered = La scacchiera non risponde ancora
link-not-supported = Questa scacchiera non è ancora supportata

## The game

to-move = tocca a Lei
you-play-white = Lei ha il Bianco
you-play-black = Lei ha il Nero
you-played = Lei ha giocato · mossa { $move }
played = { $who } ha giocato · mossa { $move }
thinking = { $who } sta pensando…
engine-lost = { $who } non risponde…
engine-taking-up = { $who } ripassa la partita…
engine-other-game = { $who } non può continuare
note-taken-back =
    { $count ->
        [one] Una mossa annullata
       *[other] { $count } mosse annullate
    }
note-other-move-accepted = Mantenuta la Sua mossa per il motore
note-board-fixed = Scacchiera a posto
note-board-back = Scacchiera collegata
note-game-resumed = Partita ripresa
board-lost = Scacchiera scollegata: orologio fermo
board-lost-online = Scacchiera scollegata: il tempo corre
game-end-checkmate = Scacco matto
game-end-stalemate = Stallo
game-end-insufficient-material = Materiale insufficiente
game-end-timeout = Tempo scaduto
game-end-resignation = Abbandono
game-end-abandoned = Partita abbandonata
game-end-draw = Patta
game-end-aborted = Partita annullata
outcome-draw = patta
outcome-you-win = Lei ha vinto
outcome-you-lose = Lei ha perso
plays = { $who } gioca
clocks-paused = Orologi fermi
undo-my-move = Annullare la mia mossa
fix-the-board = Sistemare i pezzi
put = Mettere
clear = Togliere
fix-the-board-hint = O disponga una posizione precedente per annullare delle mosse.

## The engine's move said in words: "Knight f6", "d takes e5", "Castles kingside"

piece-pawn = Pedone
piece-knight = Cavallo
piece-bishop = Alfiere
piece-rook = Torre
piece-queen = Donna
piece-king = Re
spoken-castles-kingside = Arrocco corto
spoken-castles-queenside = Arrocco lungo
spoken-pawn-takes = { $file } prende in { $square }
spoken-piece-takes = { $piece } prende in { $square }
spoken-piece-moves = { $piece } { $square }
spoken-promotes =
    , promozione a { $piece ->
        [queen] Donna
        [rook] Torre
        [bishop] Alfiere
       *[knight] Cavallo
    }
spoken-check = , scacco
spoken-checkmate = , scacco matto

## Position setup

set-up-position = Impostare una posizione
to-move-label = Tratto
castling = Arrocco
flip = Capovolgere
setup-hint = Disponga i pezzi sulla scacchiera.
position-empty-board = La scacchiera è vuota
position-missing-king = Manca un re
position-too-many-kings = Troppi re
position-pawns-on-backrank = Pedone in prima o ultima traversa
position-opposite-check = Chi non ha il tratto è sotto scacco
position-impossible-check = Questo scacco è impossibile
position-too-much-material = Troppi pezzi
position-illegal = Questa posizione non è legale

## The game's other actions

move-now = Muovi ora
switch-sides = Cambiare colore
takes-white = { $who } prende il Bianco
takes-black = { $who } prende il Nero
switch-back = Annullare il cambio
now-white = Ora ha il Bianco
now-black = Ora ha il Nero
set-up-detail = Secondo i pezzi sulla scacchiera
sides-switched-white = Il giocatore prende il Bianco da qui.
sides-switched-black = Il giocatore prende il Nero da qui.

## A phone app on the board

phone-app = App del telefono
phone-app-connected = Connessa
app-asks = L'app chiede
phone-hint = Si gioca sulla scacchiera: l'app segue.
phone-lights = Le luci della scacchiera, disegnate qui.

## Gaia watching, and the hint

# The game's button: "Suggerimento" does not fit beside three others.
hint = Consiglio
hint-move = Suggerimento: { $move }
analysis = Analisi
play = Gioca
mode = Modalità
best-move = La mossa migliore di Gaia
white-to-move = Tratto al Bianco
black-to-move = Tratto al Nero
# Short: Gaia's line in the analysis header ("Gaia · prof. 22") shares it with an evaluation
# such as "−12.34".
depth-value = prof. { $depth }
thinking-short = sta pensando…
lichess-cloud = Cloud di Lichess
players = Giocatori
games =
    { $count ->
        [one] { $count } partita
        [many] { $count } di partite
       *[other] { $count } partite
    }
percent = { $percent }%

## Lichess

signed-in = Accesso eseguito
signed-in-as = Accesso eseguito come { $user }
scan = Scansioni con il telefono
scan-hint = Poi tocchi Autorizza su Lichess. Stesso Wi-Fi della scacchiera.
checking = Connessione a Lichess…
not-signed-in = Accesso non eseguito
sign-in = Accedi
sign-out = Esci
cannot-sign-in = Accesso non riuscito
ready-online = Questa scacchiera può giocare su Lichess.
or-open = PC: { $address }
lichess-denied = Accesso rifiutato su Lichess.
lichess-no-network = La scacchiera non è in rete.
lichess-unreachable = Lichess non è raggiungibile.
lichess-limited = Troppe richieste a Lichess. Riprovi tra { $minutes } min.
lichess-unexpected = Risposta inattesa da Lichess.
lichess-expired = L'accesso non è più valido.
lichess-no-page = Impossibile aprire la pagina di accesso: { $detail }
lichess-not-kept = Impossibile conservare l'accesso: { $detail }
lichess-refused = Lichess: { $detail }
lichess-ai = IA di Lichess
# Also the opponent's name in the game's top bar, beside the clock: "liv." keeps it short.
lichess-ai-level = IA di Lichess liv. { $level }
ai-level = IA livello { $level }
casual = Amichevole
rated = Classificata
no-engine-help = Nessun aiuto del motore mentre gioca online.
looking = Ricerca di un avversario
starting = Avvio della partita
anonymous = Anonimo
offer-draw = Offrire patta
accept-draw = Accettare patta
draw-offered = Il Suo avversario offre la patta
opponent-gone = Il Suo avversario ha lasciato la partita
resign = Abbandonare
confirm-resign = Abbandonare?
confirm-resign-hint = Tocchi di nuovo per abbandonare
abort = Annulla
claim-victory = Rivendicare
claim-hint = Avversario uscito: rivendichi la vittoria
reconnecting = Connessione persa, riconnessione…
challenge = Sfida
random-colours = Colori casuali
# The player's time left, beside the opponent's move to play: "orologio" would cut the title off.
your-clock = Il Suo tempo: { $clock }
speed-ultra-bullet = UltraBullet
speed-bullet = Bullet
speed-blitz = Blitz
speed-rapid = Rapid
speed-classical = Classica

## Settings

playing-profiles = Profili di gioco
playing-profile = Profilo
profile-save = Salva come nuovo profilo
profile-missing = Non disponibile
profile-failed = Salvataggio sulla scheda non riuscito
profile-edit = Modifica impostazioni
profile-rename = Rinomina
profile-copy = Duplica
profile-use = Usa questo profilo
profile-keep = Salva
profile-engine = Avversario
profile-module = Modulo
profile-auto = Automatico
profile-colour = Colore
profile-taken = Nome già in uso
profile-space = Spazio
profile-erase = Cancella
profile-letters = ABC
profile-digits = 123
profile-shift = Maiusc.
settings = Impostazioni
maias-time = Riflessione di Maia
human-time = Come un umano, in base all'orologio
instant = Subito
vintage-time = Macchine vintage
vintage-live = Sempre accese, anche nel Suo tempo
vintage-real = In tempo reale, ferme nel Suo tempo
vintage-fast = Alla massima velocità
your-rating = Il Suo Elo
rating-lichess =
    Lichess { $pool ->
        [bullet] Bullet
        [blitz] Blitz
        [classical] Classica
       *[rapid] Rapid
    } { $elo }
rating-maia = Livello di Maia
rating-from-lichess =
    Il Suo punteggio Lichess: { $pool ->
        [bullet] Bullet
        [blitz] Blitz
        [classical] Classica
       *[rapid] Rapid
    }
rating-settling =
    { $games ->
        [one] 1 partita
       *[other] { $games } partite
    } · ancora incerto
rating-games = Dalle Sue partite: { $games }
rating-beside = Dalle Sue partite: { $elo }
rating-set = Fissato a mano
rating-none = Dopo una partita con Maia
rating-start-over = Azzerare
rating-sure = Cancellare?
rating-from = Da dove viene
rating-automatic = Automatico
rating-by-hand = A mano
maia-as-set = Fisso
maia-follows = Mi segue
your-level = il Suo Elo
result-won = vinta
result-drawn = patta
result-lost = persa
not-counted =
    Non conta: { $why ->
        [guest] ospite
        [hint] consiglio
        [takeback] mossa ripresa
        [sides] altro colore
        [now] mossa subito
        [position] posizione
       *[short] troppo corta
    }
guest = Ospite
guest-plays = Gioca un ospite
guest-detail = Non conta per Lei
who-played = Chi ha giocato?
who-played-detail = Quella di un ospite non conta
who-me = Io
who-guest = Un ospite
kept-unused = { $choice } · { $why }

## Settings › Language

language = Lingua
language-in-use = In uso
language-name-en = Inglese
language-name-fr = Francese
language-name-de = Tedesco
language-name-nl = Olandese
language-name-es = Spagnolo
language-name-it = Italiano

## Settings › Mode (PicoChess's modes)

mode-normal = Normale
mode-pgn-replay = Replay PGN
mode-analysis = Analisi
mode-kibitz = Kibitz
mode-observe = Osserva
mode-ponder = Ponder
mode-training = Allenamento
mode-remote = Remoto
mode-brain = Brain
mode-unavailable = { $mode }: non ancora disponibile
mode-needs-gaia = { $mode }: richiede Gaia sulla scheda

## Settings › Tutor, the tutor's screen, its news and its comments in the saved game

tutor = Tutor
tutor-level-off = No
tutor-level-mistakes = I Suoi errori
tutor-level-players = Errori e giocatori
tutor-about-off = Niente detto, niente scritto
tutor-about-mistakes = ? e ?? fermano la partita
tutor-about-players = E cosa giocano quelli del Suo livello
tutor-in-use = In uso
tutor-row-no-gaia = richiede Gaia
tutor-row-no-room = memoria insufficiente
tutor-row-tree-only = solo aperture
tutor-notice-no-gaia = Tutor: nessun giudizio senza Gaia
tutor-notice-no-room = Tutor: memoria insufficiente
tutor-notice-tree-only = Tutor: giocatori solo nelle aperture
tutor-blunder = Errore grave
tutor-mistake = Errore
tutor-dubious = Mossa dubbia
tutor-allows-mate = concede il matto
tutor-misses-mate = si lascia sfuggire un matto
tutor-loses-queen = perde la donna
tutor-loses-rook = perde una torre
tutor-loses-exchange = perde la qualità
tutor-loses-piece = perde un pezzo
tutor-loses-pawn = perde un pedone
tutor-loses-advantage = spreca il Suo vantaggio
tutor-better-move = c'era una mossa migliore
tutor-threat = Minaccia { $move }
tutor-better = Meglio { $move }
tutor-players-share = { $percent } dei giocatori di { $rating } la gioca
tutor-take-back = Annulla
tutor-keep = Tenerla
tutor-pgn-better = Meglio: { $move } ({ $eval })

## Settings › Sound and voice

sound-and-voice = Suoni e voce
sounds = Suoni
sounds-off = No
voice-off = No
voice = Voce
voice-in-use = In uso
no-voices = Nessuna di questa lingua sulla scheda
moves-said = Mosse annunciate
essential = Essenziali
all = Tutti
man = Uomo
woman = Donna
opponents = Avversario
# All the moves: both sides'.
both-sides = Tutte
try-voice = Prova
no-voice = nessuna voce

## Settings › Opening book

opening-book = Libro delle aperture
no-book = Nessun libro
not-for-maia = non usato da Maia
no-books-on-card = Nessuno sulla scheda

## Settings › Computer engine

computer-engine = Motore su computer
board-only = Solo questa scacchiera
in-use = In uso
in-use-not-found = In uso · ora non trovato
paired = Associato
tap-to-pair = Tocchi per associare
tap-to-pair-again = Tocchi per riassociare
pairing = Associazione…
search-again = Nuova ricerca
no-computer = Avvii femtochess-bridge su un PC
pairing-code = Codice { $code }
accept-on = Accetti su { $computer }
tap-to-cancel = Tocchi per annullare
not-paired = Non associato: { $why }
pairing-cancelled = annullato
pairing-not-in-time = tempo scaduto
pairing-refused = rifiutato sul PC
pairing-busy = PC occupato
pairing-not-found = non trovato in rete
pairing-no-answer = nessuna risposta
pairing-not-a-bridge = risposta sconosciuta
pairing-old-bridge = aggiorni femtochess-bridge
pairing-old-board = aggiorni FemtoChess
pairing-not-kept = salvataggio non riuscito

## Settings › Wi-Fi

wifi = Wi-Fi
checking-wifi = Ricerca della Sua rete…
not-set-up = Non configurato
no-network-in-range = Nessuna rete raggiungibile
setting-up = Configurazione…
on-it = connesso
connecting = Connessione…
offline = Offline
wifi-connected = Connesso
none-in-range = Nessuna delle Sue reti è raggiungibile.
wifi-why = Configuri il Wi-Fi con il Suo telefono, per giocare poi su Lichess senza di esso.
set-up-a-network = Configurare una rete
another-network = Altra rete
# The subject is the phone, as in the English.
scan-wifi-hint = Si collega alla rete della scacchiera; una pagina Le farà scegliere la Sua.
on-your-phone = Sul Suo telefono
choose-on-phone = Scelga la Sua rete nella pagina e ne digiti la password.
try-again-on-phone = Riprovi sul Suo telefono.
wrong-password = password errata
not-in-range = non raggiungibile
no-address = nessun indirizzo dalla rete
wifi-failed = { $ssid }: { $why }
connecting-to = Connessione a «{ $ssid }»…
could-not-join = Impossibile connettersi a «{ $ssid }»: { $why }.
own-network = { $network } · password { $password }
page-address = Nessuna pagina? Apra { $address }

## Settings › FemtoChess Web

web-enable = Attiva
web-allow = Consenti
web-forget-network = Dimenticare questa rete Wi-Fi? La connessione web può cadere.
web-sign-out = Disconnettere questo account Lichess?
web-forget-engine = Rimuovere questo computer associato?
web-switch-engine = Usare questo motore nella prossima partita?
web-disable = Disattiva
web-disable-pin = Disattiva PIN
web-stop = Ferma il Web
web-pin-required = PIN richiesto
web-require-pin = Richiedi PIN
web-no-pin = PIN disattivato
web-pin-warning = Con il Web attivo, chiunque su questa rete può controllare FemtoChess e accedere ai tuoi dati.
web-pin-not-saved = Impossibile salvare la scelta del PIN.
web-trusted = Solo su una rete locale fidata
web-paired = Associato
web-restart = Riavvia per associare

## Settings › Date and time, the time zones, the time set by hand, the clock at rest

date-and-time = Data e ora
time-zone = Fuso orario
time = Ora
format-label = Formato
screen-off = Spegni schermo
clock-at-rest = Orologio a riposo
in-the-top-bar = Nella barra in alto
time-and-date = Ora e data
bar-off = No
# After the time ("l'ora", feminine).
from-network = dalla rete
set-by-hand = impostata a mano
not-set = non ancora impostata
time-not-set = Ora non ancora impostata
sets-itself = Si imposta da sola con il Wi-Fi attivo
set-it-by-hand = Impostarla a mano
move-or-touch = Muova un pezzo o tocchi per iniziare
set-the-time = Impostare l'ora
set = Imposta
time-field-hour = Ora
time-field-minute = Min
time-field-day = Giorno
time-field-month = Mese
time-field-year = Anno
time-format-auto = 24 ore · secondo la lingua
time-format-24 = 24 ore
time-format-12 = 12 ore
clock-at-rest-after = Dopo { $minutes } min · fuori partita
board-ready = Scacchiera pronta · { $opponent } · { $cadence }
region-europe = Europa
region-americas = Americhe
region-asia = Asia
region-other = Altro
time-am = AM
time-pm = PM
# "Mer 16 dic", "Mercoledì 16 dicembre", "Mercoledì 16 dicembre 2026".
date-short =
    { $weekday } { $day ->
        [1] 1º
       *[other] { $day }
    } { $month }
date-long =
    { $weekday } { $day ->
        [1] 1º
       *[other] { $day }
    } { $month }
date-full =
    { $weekday } { $day ->
        [1] 1º
       *[other] { $day }
    } { $month } { $year }
weekday-sunday = Domenica
weekday-monday = Lunedì
weekday-tuesday = Martedì
weekday-wednesday = Mercoledì
weekday-thursday = Giovedì
weekday-friday = Venerdì
weekday-saturday = Sabato
weekday-short-sunday = Dom
weekday-short-monday = Lun
weekday-short-tuesday = Mar
weekday-short-wednesday = Mer
weekday-short-thursday = Gio
weekday-short-friday = Ven
weekday-short-saturday = Sab
month-january = gennaio
month-february = febbraio
month-march = marzo
month-april = aprile
month-may = maggio
month-june = giugno
month-july = luglio
month-august = agosto
month-september = settembre
month-october = ottobre
month-november = novembre
month-december = dicembre
month-short-january = gen
month-short-february = feb
month-short-march = mar
month-short-april = apr
month-short-may = mag
month-short-june = giu
month-short-july = lug
month-short-august = ago
month-short-september = set
month-short-october = ott
month-short-november = nov
month-short-december = dic

## The voice commands: what the player says, at a touch of the microphone, and their settings

voice-commands = Comandi vocali
voice-commands-missing = File assenti dalla scheda
touch-to-speak = Toccare e parlare
touch-to-speak-about = Il microfono si apre a ogni tocco
after-femto = Dopo «Femto»
always-listening = Sempre in ascolto
later = Più avanti
voice-commands-off = Disattivati
voice-commands-off-about = Il microfono resta spento
what-to-say = Che cosa si può dire
say-a-move = Una mossa
say-letters = Le lettere, più sicure
say-a-question = Una domanda
say-an-order = Un ordine
touch-and-speak = Toccare e parlare
listening = La ascolto
may-say = «{ $one }», «{ $two }», «{ $three }»…
not-understood = Non ho capito
try-radio = Provi «{ $phrase }», con le parole radio
which-move = { $first } o { $second }?
neither-move = Nessuna delle due
said-words = «{ $phrase }»
not-what-i-said = No, non è questo
resign-sure = Abbandonare la partita?
resign-yes = Sì, abbandonare
draw-sure = Patta?
draw-yes = Sì, patta
yes-or-no = Dica «{ $yes }» o «{ $no }»
time-left = Le restano { $clock }
queens = La Sua donna: { $yours } · l'altra: { $theirs }

## Settings › Lend your voice, and the voice recorder's screens

voice-title = Prestare la voce
voice-summary = Aiuti FemtoChess a capire la voce
voice-intro = FemtoChess impara a capire le mosse dette ad alta voce. Legga 89 righe brevi: bastano una decina di minuti.
voice-restarts = Il dispositivo si riavvia per registrare. I file restano sulla scheda SD: li invia Lei.
voice-go-on = Continuare
voice-you = Lei
voice-native = L'italiano è la Sua lingua madre
voice-yes = Sì
voice-no = No
voice-age = La Sua età
voice-age-1 = < 13
voice-age-2 = 13-17
voice-age-3 = 18-59
voice-age-4 = 60 e +
voice-gender = Lei è (facoltativo)
voice-woman = Donna
voice-man = Uomo
voice-skip = Salta
voice-next = Avanti
voice-agreement = Il Suo consenso
voice-agree = Le mie registrazioni servono ad addestrare e provare il riconoscimento vocale di FemtoChess. Posso cambiare idea: allora vengono cancellate.
voice-parent = Come genitore di chi legge, accetto che queste registrazioni servano ad addestrare e provare il riconoscimento vocale di FemtoChess. Posso cambiare idea.
voice-publish = Possono anche essere pubblicate (CC BY 4.0)
voice-accept = Accetto
voice-table = Il dispositivo sul tavolo
voice-distance = A 30-50 cm da Lei. Non parli: ascolta la stanza.
voice-quiet = Non parli e non si muova
voice-hint-1 = Una parola alla volta.
voice-hint-2 = Mosse speciali, poi comandi, come a qualcuno seduto di fronte.
voice-hint-3 = Mosse. «Foxtrot 3» si dice «foxtrot tre».
voice-hint-4 = «Femto» servirà a svegliare l'apparecchio.
voice-hint-5 = Legga questo testo come se lo raccontasse a un amico. Tocchi lo schermo per una pausa.
voice-hint-6 = Venti secondi della stanza, senza parlare né muoversi.
voice-redo = Rifare
voice-pause = Pausa
voice-paused = In pausa
voice-paused-text = Può spegnere il dispositivo e riprendere più tardi, dalle impostazioni.
voice-play = Giocare
voice-erase = Cancella
voice-erase-sure = Cancella?
voice-carry-on = Riprendi
voice-listen = Ascolta
voice-reviewing = Tocchi una sbagliata
voice-asked = Tutto bene?
voice-stop = Fermare
voice-again = Riascolta
voice-all-good = Tutto bene
voice-redo-red = Rifare ({ $n })
voice-faint = troppo debole
voice-too-loud = troppo forte
voice-short = molto corta
voice-thanks = Grazie!
voice-on-card = { $size } MB, sulla scheda SD
voice-send = Saluti sul forum. Riceverà un messaggio privato: risponda con questo file, da un computer.
voice-problem = Non è stato possibile scrivere sulla scheda SD.

## Settings › Updates: the firmware's version, a new release, its download and its install

updates = Aggiornamenti
updates-not-checked = { $version } · non verificato
updates-checking = { $version } · verifica…
updates-up-to-date = { $version } · aggiornato
updates-available = Nuova: { $release }
updates-downloading = Download { $percent }
updates-ready = { $release } pronta da installare
updates-ready-files = Nuovi file pronti
updates-failed = { $version } · non aggiornato
updates-notice = FemtoChess { $release } è disponibile: Impostazioni › Aggiornamenti
updates-updated = Aggiornato a FemtoChess { $version }
# Home, at the start: a file of the player's on the card could not be read whole.
files-damaged = File danneggiato, copia salvata: { $files }

crash-error = Errore all'ultimo avvio: { $message }
crash-frozen = Il dispositivo non rispondeva più: si è riavviato da solo.
crash-unknown = L'ultimo avvio si è bloccato.
crash-report = Rapporto dell'errore sulla scheda: { $path }
crash-card-left-out = Avviato senza leggere la scheda. Riavviare per leggerla.

updates-firmware = FemtoChess { $version }
updates-release = FemtoChess { $release } è disponibile
updates-text-not-checked = Non ancora verificato.
updates-text-checking = Ricerca di una nuova versione…
updates-text-up-to-date = Aggiornato: la versione { $release } è l'ultima.
updates-text-available = Lei ha la { $version }. Nulla cambia fino al riavvio.
updates-text-offered = Aggiornato. Novità della versione { $release }: spunti ciò che vuole aggiungere.
updates-downloading-release = Download di FemtoChess { $release }
updates-progress = { $done } di { $total }
updates-ready-headline = FemtoChess { $release } è pronto
updates-text-ready = Si installa al riavvio della scacchiera, in circa un minuto: tenga la scacchiera accesa fino alla fine.
updates-ready-files-headline = I nuovi file sono sulla scheda
updates-text-ready-files = Saranno usati appena la scacchiera si sarà riavviata.
updates-installing = Installazione di FemtoChess { $release }
updates-text-installing = La scacchiera si riavvia per installarlo. La tenga accesa fino alla fine.
updates-text-writing = Non spenga la scacchiera. Si riavvia da sola tra circa un minuto.
updates-firmware-row = Firmware { $version }
updates-files =
    { $count ->
        [one] { $count } file
       *[other] { $count } file
    }
updates-withdrawn = Ritirati
updates-removed =
    { $count ->
        [one] Un file lascia la scheda
       *[other] { $count } file lasciano la scheda
    }
updates-check-now = Verifica
updates-download = Scarica { $size }
updates-restart-to-install = Riavvia e installa
updates-restart-to-use = Riavvia
updates-after-the-game = Gli aggiornamenti attendono la fine della partita.
megabytes = { $size } MB
update-failed-offline = Server degli aggiornamenti irraggiungibile: il Wi-Fi è connesso a Internet?
update-failed-server = Il server degli aggiornamenti ha risposto con un errore ({ $status }).
update-failed-signature = Questa versione non è firmata da FemtoChess: rifiutata.
update-failed-manifest = Impossibile leggere l'elenco dei file di questa versione.
update-failed-later = Questa versione richiede un FemtoChess più recente: la installi con l'installer di FemtoChess.
update-failed-space = Spazio insufficiente sulla scheda: servono { $needed }, liberi { $free }.
update-failed-file = Un file non era quello giusto ({ $file }): nulla è cambiato.
update-failed-cut = La connessione si è interrotta: nulla è cambiato.
update-failed-card = Impossibile scrivere sulla scheda.
update-failed-install = Impossibile installare il nuovo firmware.

## What the board asks on its squares, as notices

book-chosen = Libro: { $name }
book-chosen-not-for-maia = Libro: { $name } ({ not-for-maia })
maia-level-chosen = Maia gioca a { $elo } Elo
full-strength = Gaia gioca a piena forza
engine-chosen = Motore: { $name }
mode-chosen = Modalità: { $mode }
switching-off = Spegnimento
restarting = Riavvio

## Why what needs a part of the device is greyed: it has none, or the part did not start

part-absent-eboard = Scacchiera non collegabile
part-absent-card = Nessuna scheda SD
part-absent-ble = Nessun Bluetooth sul dispositivo
part-absent-wifi = Nessun Wi-Fi sul dispositivo
part-absent-audio-out = Nessun audio sul dispositivo
part-absent-microphone = Nessun microfono sul dispositivo
part-failed-eboard = Porta scacchiera non avviata
part-failed-card = Impossibile leggere la scheda SD
part-failed-ble = Il Bluetooth non si è avviato
part-failed-wifi = Il modulo radio non si è avviato
part-failed-audio-out = Il chip audio non si è avviato
part-failed-microphone = I microfoni non si sono avviati
part-absent-short-eboard = Senza scacchiera
part-absent-short-card = Senza scheda
part-absent-short-ble = Senza Bluetooth
part-absent-short-wifi = Senza Wi-Fi
part-absent-short-audio-out = Senza audio
part-absent-short-microphone = Senza microfono
part-failed-short-eboard = Errore scacchiera
part-failed-short-card = Errore SD
part-failed-short-ble = Errore Bluetooth
part-failed-short-wifi = Errore Wi-Fi
part-failed-short-audio-out = Errore audio
part-failed-short-microphone = Errore microfoni

## The phone's page on the board's own network, to choose a network (Wi-Fi set-up)

wifi-page-title = Wi-Fi di FemtoChess
wifi-page-choose = Scelga la rete che la scacchiera deve usare, poi ne digiti la password.
wifi-page-choose-one = Scelga una rete o ne digiti il nome.
wifi-page-none-seen = La scacchiera non vede alcuna rete: ne digiti il nome qui sotto.
wifi-page-other = Altra rete
wifi-page-password = Password
wifi-page-show = Mostrare la password
wifi-page-join = Connetti
wifi-page-keep-open = Tenga aperta questa pagina.
wifi-page-done = Può chiudere questa pagina: il Suo telefono torna alla propria rete.
wifi-page-joining = Connessione a «{ $ssid }»…
wifi-page-joined = La Sua scacchiera è connessa a «{ $ssid }».
wifi-page-failed = Impossibile connettersi a «{ $ssid }»: { $why }.
wifi-page-wrong-password = password errata
wifi-page-not-found = la scacchiera non la vede
wifi-page-no-address = non ha dato alcun indirizzo alla scacchiera
wifi-page-signal = segnale { $percent }%

## The phone's page that signs in to Lichess

signin-page-outdated = Questo link di accesso è scaduto
signin-page-cancelled = Accesso annullato
signin-page-failed = Accesso non riuscito
signin-page-scan-again = Scansioni di nuovo il codice sulla scacchiera.
signin-page-done = Ora la Sua scacchiera può giocare su Lichess. Può chiudere questa pagina.
signin-page-signed-in-as = Accesso eseguito come { $user }
signin-page-not-found = Pagina non trovata

## The vintage programs: what each is, under its name (never translated), on New game for a program without levels.
## Names of people, makers, machines and places stay as they are.

vintage-about-microchess = Il programma per KIM-1 di Peter Jennings, il primo venduto per un computer domestico
vintage-about-sargon25 = Il Sargon di Dan e Kathe Spracklen sull'Auto Response Board di AVE, dalla Sua ROM
vintage-about-gms30 = Il Sargon 3.0 degli Spracklen, modulo Grand Master Series di AVE per l'Auto Response Board, dalla Sua ROM
vintage-about-gms40 = Il Sargon 4.0 degli Spracklen, modulo Grand Master Series di AVE per l'Auto Response Board, dalla Sua ROM
vintage-about-sargon35 = Il Sargon 3.5 degli Spracklen, un modulo per l'Auto Response Board, dalla Sua ROM
vintage-about-arbv2 = Il Sargon 4.0 degli Spracklen sull'ARB V2 di Steve Braid (2012), dalla Sua ROM
vintage-about-rebel5 = Il programma di Ed Schröder per la scacchiera modulare Mephisto, dalla Sua ROM
vintage-about-mm4 = Il programma di Ed Schröder per la scacchiera modulare Mephisto, dalla Sua ROM
vintage-about-mm5 = Il programma di Ed Schröder per la scacchiera modulare Mephisto, dalla Sua ROM
vintage-about-ssensor4 = Il primo programma di David Kittinger per la scacchiera a pressione di Novag, dalla Sua ROM
vintage-about-const = Il nuovo programma di David Kittinger per la scacchiera a pressione di Novag, dalla Sua ROM
vintage-about-const36 = Il programma del Constellation migliorato, su un 65C02 a 3,6 MHz, dalla Sua ROM
vintage-about-constq = L'ultimo Constellation, su un 65C02 a 4 MHz, dalla Sua ROM
vintage-about-supercon = Il programma tattico di David Kittinger per la scacchiera a pressione di Novag, dalla Sua ROM
vintage-about-fexcel12a = Il primo programma dell'Excellence, modello EP12, dalla Sua ROM
vintage-about-fexcel12 = L'altro programma del modello EP12, su un 65C02 a 4 MHz, dalla Sua ROM
vintage-about-fexcela = Il programma di Dan e Kathe Spracklen per la scacchiera a pressione di Fidelity, dalla Sua ROM
vintage-about-fexcel = Il programma successivo dell'Excellence, anche del Voice Excellence, dalla Sua ROM
vintage-about-fexcelp = Il programma di Dan e Kathe Spracklen per la scacchiera a pressione di Fidelity, dalla Sua ROM
vintage-about-granits = Il Par Excellence di Peter Reckwitz su un 65C02 a 8 MHz, di Remote Control Systems, dalla Sua ROM
vintage-about-glasgow = Il campione del mondo dei microcomputer del 1984 di Thomas Nitsche ed Elmar Henne, un Mephisto 68000, dalla Sua ROM
vintage-about-amsterd = Il campione del mondo dei microcomputer del 1985 di Richard Lang, un Mephisto 68000, dalla Sua ROM
vintage-about-amsterdg = L'Amsterdam di Richard Lang sull'hardware del Glasgow, dalla Sua ROM
vintage-about-dallas16 = Il campione del mondo dei microcomputer del 1986 di Richard Lang, un Mephisto 68000, dalla Sua ROM
vintage-about-dallas16g = Il Dallas di Richard Lang sull'hardware del Glasgow, dalla Sua ROM
vintage-about-roma16 = Il campione del mondo dei microcomputer del 1987 di Richard Lang, un Mephisto 68000, dalla Sua ROM
vintage-about-roma16g = Il Roma di Richard Lang sull'hardware del Glasgow, dalla Sua ROM
vintage-about-dallas32 = Il Dallas di Richard Lang su un 68020 a 14 MHz, un Mephisto a 32 bit, dalla Sua ROM
vintage-about-dallas32a = Un'altra versione del Dallas 68020 di Richard Lang, dalla Sua ROM
vintage-about-roma32 = Il Roma di Richard Lang su un 68020 a 14 MHz, un Mephisto a 32 bit, dalla Sua ROM
vintage-about-const36a = Il programma Quattro di David Kittinger per il Novag Constellation a 3,6 MHz, dalla Sua ROM
vintage-about-cexpert = Il programma di David Kittinger per il Novag Constellation Expert, dalla Sua ROM
vintage-about-cfortea = Il programma di David Kittinger per il Novag Constellation Forte, versione A, dalla Sua ROM
vintage-about-cfortea1 = Il programma di David Kittinger per il Novag Constellation Forte, versione A (secondo set), dalla Sua ROM
vintage-about-cforteb = Il programma di David Kittinger per il Novag Constellation Forte, versione B, dalla Sua ROM
vintage-about-cforteb1 = Il programma di David Kittinger per il Novag Constellation Forte, versione B (secondo set), dalla Sua ROM
vintage-about-sexperta = Il programma di David Kittinger per il Novag Super Expert, versione A, dalla Sua ROM
vintage-about-sexperta1 = Il programma di David Kittinger per il Novag Super Expert, versione A (secondo set), dalla Sua ROM
vintage-about-sexperta2 = Il programma di David Kittinger per il Novag Super Expert, versione A (terzo set), dalla Sua ROM
vintage-about-sexpertb = Il programma di David Kittinger per il Novag Super Expert, versione B, dalla Sua ROM
vintage-about-sexpertc = Il programma di David Kittinger per il Novag Super Expert, versione C 3.6, dalla Sua ROM
vintage-about-sexpertc1 = Il programma di David Kittinger per il Novag Super Expert, versione C 3.0, dalla Sua ROM
vintage-about-sexpertc2 = Il programma di David Kittinger per il Novag Super Expert, versione C 1.2, dalla Sua ROM
vintage-about-sfortea = Il programma di David Kittinger per il Novag Super Forte, versione A, dalla Sua ROM
vintage-about-sfortea1 = Il programma di David Kittinger per il Novag Super Forte, versione A (secondo set), dalla Sua ROM
vintage-about-sfortea2 = Il programma di David Kittinger per il Novag Super Forte, versione A (terzo set), dalla Sua ROM
vintage-about-sforteb = Il programma di David Kittinger per il Novag Super Forte, versione B, dalla Sua ROM
vintage-about-sfortec = Il programma di David Kittinger per il Novag Super Forte, versione C 3.6, dalla Sua ROM
vintage-about-sfortec1 = Il programma di David Kittinger per il Novag Super Forte, versione C 1.2, dalla Sua ROM
vintage-about-sgalaxyb = Il programma di Frans Morsch per il CXG Sphinx Galaxy (versione 1.03), dalla Sua ROM
vintage-about-sgalaxya = Il programma di Frans Morsch per il CXG Sphinx Galaxy (versione 2.00), dalla Sua ROM
vintage-about-sgalaxy = Il programma di Frans Morsch per il CXG Sphinx Galaxy, dalla Sua ROM
vintage-about-sdtora = Il programma di Frans Morsch per il CXG Sphinx Dominator (versione 2.04), dalla Sua ROM
vintage-about-sdtor = Il programma di Frans Morsch per il CXG Sphinx Dominator, dalla Sua ROM
vintage-about-scmder = Il programma di Frans Morsch per il CXG Sphinx Commander, dalla Sua ROM
vintage-about-y532xl = Il programma di Ulf Rathsman per lo Yeno 532 XL, dalla Sua ROM
vintage-about-mondial = Il Nona di Frans Morsch per il Mephisto Mondial, dalla Sua ROM
vintage-about-bup = Il modulo blitz e problemi di Ulf Rathsman per le scacchiere modulari Mephisto, dalla Sua ROM
vintage-about-bupa = Il modulo blitz e problemi di Ulf Rathsman per le scacchiere modulari Mephisto, dalla Sua ROM
vintage-about-bupb = Il modulo blitz e problemi di Ulf Rathsman per le scacchiere modulari Mephisto, dalla Sua ROM
vintage-about-bupp = Il prototipo B&P di Ulf Rathsman a 2 MHz, dalla Sua ROM
vintage-about-mm2 = Il programma di Ulf Rathsman per il Mephisto MM II (v4.00), dalla Sua ROM
vintage-about-mm2a = Il programma di Ulf Rathsman per il Mephisto MM II (v3.00), dalla Sua ROM
vintage-about-mm2b = Il programma di Ulf Rathsman per il Mephisto MM II (v2.00), dalla Sua ROM
vintage-about-mm2c = Il programma di Ulf Rathsman per il Mephisto MM II, un set precedente, dalla Sua ROM
vintage-about-mm2d = Il programma di Ulf Rathsman per il Mephisto MM II, un set precedente, dalla Sua ROM
vintage-about-mm2e = Il programma di Ulf Rathsman per il Mephisto MM II, un set precedente, dalla Sua ROM
vintage-about-mm2f = Il programma di Ulf Rathsman per il Mephisto MM II, un set precedente, dalla Sua ROM
vintage-about-mm2nona = Il Nona di Frans Morsch sull'hardware del Mephisto MM II, campione olandese del 1985, dalla Sua ROM
vintage-about-smondial = Il programma di Frans Morsch per il Mephisto Super Mondial, dalla Sua ROM
vintage-about-smondialab = Il programma di Frans Morsch per il Mephisto Super Mondial (AB), dalla Sua ROM
vintage-about-smondialb = Il programma di Frans Morsch per il Mephisto Super Mondial (B), dalla Sua ROM
vintage-about-rebel5a = Il programma di Ed Schröder per il Mephisto Rebell 5,0, un altro set, dalla Sua ROM
vintage-about-rebel5b = Il programma di Ed Schröder per il Mephisto Rebell 5,0, un altro set, dalla Sua ROM
vintage-about-mm4a = Il programma di Ed Schröder per il Mephisto MM IV (v7.00), dalla Sua ROM
vintage-about-mm4b = Il programma di Ed Schröder per il Mephisto MM IV (v6.00), dalla Sua ROM
vintage-about-mm4tk = Il programma MM IV di Ed Schröder, modificato per il TurboKit a 18 MHz, dalla Sua ROM
vintage-about-montec = Il programma di Frans Morsch per il Mephisto Monte Carlo, dalla Sua ROM
vintage-about-monteca = Il programma di Frans Morsch per il Mephisto Monte Carlo (MC2), dalla Sua ROM
vintage-about-mondial2 = Il programma di Frans Morsch per il Mephisto Mondial II, dalla Sua ROM
vintage-about-mega4 = Il programma di Ed Schröder per il Mephisto Mega IV, dalla Sua ROM
vintage-about-mega4a = Il programma di Ed Schröder per il Mephisto Mega IV, un altro set, dalla Sua ROM
vintage-about-smondial2 = Il programma di Ed Schröder per il Mephisto Super Mondial II, dalla Sua ROM
vintage-about-academy = Il programma di Ed Schröder per il Mephisto Academy, dalla Sua ROM
vintage-about-academyg = Il programma di Ed Schröder per il Mephisto Academy, in tedesco, dalla Sua ROM
vintage-about-academyga = Il programma di Ed Schröder per il Mephisto Academy, in tedesco, dalla Sua ROM
vintage-about-academygb = Il programma di Ed Schröder per il Mephisto Academy, in tedesco, dalla Sua ROM
vintage-about-academyd = Il programma di Ed Schröder per il Mephisto Academy, in olandese, dalla Sua ROM
vintage-about-academytt = Il programma Polgar di Ed Schröder sul Mephisto Academy (prototipo), dalla Sua ROM
vintage-about-mm4rebel = Il programma Polgar di Ed Schröder su un modulo Mephisto MM IV, campione del mondo del 1989, dalla Sua ROM
vintage-about-montec4 = Il programma di Ed Schröder per il Mephisto Monte Carlo IV, dalla Sua ROM
vintage-about-polgara = Il programma di Ed Schröder per il Mephisto Polgar (v1.10), dalla Sua ROM
vintage-about-polgar = Il programma di Ed Schröder per il Mephisto Polgar, dalla Sua ROM
vintage-about-polgar10 = Il programma di Ed Schröder per il Mephisto Polgar 10 MHz, dalla Sua ROM
vintage-about-polgar101 = Il programma di Ed Schröder per il Mephisto Polgar 10 MHz (v10.1), dalla Sua ROM
vintage-about-montec4le = Il programma di Ed Schröder per il Mephisto Monte Carlo IV Limited Edition, dalla Sua ROM
vintage-about-mm5a = Il programma di Ed Schröder per il Mephisto MM V (v5.0), dalla Sua ROM
vintage-about-milano = Il programma di Ed Schröder per il Mephisto Milano, dalla Sua ROM
vintage-about-milano10 = Il programma di Ed Schröder per il Mephisto Milano (v1.02, 10 MHz), dalla Sua ROM
vintage-about-milanoa = Il programma di Ed Schröder per il Mephisto Milano (v1.01), dalla Sua ROM
vintage-about-milanoa10 = Il programma di Ed Schröder per il Mephisto Milano (v1.01, 10 MHz), dalla Sua ROM
vintage-about-modena = Il programma di Frans Morsch per il Mephisto Modena, dalla Sua ROM
vintage-about-modenaa = Il programma di Frans Morsch per il Mephisto Modena, un altro set, dalla Sua ROM
vintage-about-modenab = Il programma di Frans Morsch per il Mephisto Modena, un altro set, dalla Sua ROM
vintage-about-nshort = Il programma di Ed Schröder per il Mephisto Nigel Short (Milano 2.00), dalla Sua ROM
vintage-about-nshort20 = Il programma di Ed Schröder per il Mephisto Nigel Short (Milano 2.00, 20 MHz), dalla Sua ROM
vintage-about-nshort10 = Il programma di Ed Schröder per il Mephisto Nigel Short (Milano 2.00, 10 MHz), dalla Sua ROM
vintage-about-bup25 = L'aggiornamento del 2025 di Lars Hjorth al modulo B&P di Ulf Rathsman per le scacchiere modulari Mephisto, dalla Sua ROM
vintage-about-mondl68k = Il programma Dallas di Richard Lang per il Mephisto Mondial 68000XL, dalla Sua ROM
vintage-about-alm16 = Il programma di Richard Lang per il modulo Mephisto Almeria 16 Bit (v0.13), dalla Sua ROM
vintage-about-alm16a = Il programma di Richard Lang per il modulo Mephisto Almeria 16 Bit (v0.121), dalla Sua ROM
vintage-about-alm32 = Il programma di Richard Lang per il modulo Mephisto Almeria 32 Bit (v0.12), dalla Sua ROM
vintage-about-alm32_oc = Il programma di Richard Lang per il modulo Mephisto Almeria 32 Bit (24 MHz, CB-Emu), dalla Sua ROM
vintage-about-alm32_oc_alt = Il programma di Richard Lang per il modulo Mephisto Almeria 32 Bit (24 MHz, MessChess), dalla Sua ROM
vintage-about-roma2 = Il programma Roma di Richard Lang per il modulo Mephisto Roma II, dalla Sua ROM
vintage-about-port16 = Il programma di Richard Lang per il modulo Mephisto Portorose 16 Bit, dalla Sua ROM
vintage-about-port32 = Il programma di Richard Lang per il modulo Mephisto Portorose 32 Bit (v1.04), dalla Sua ROM
vintage-about-port32_oc = Il programma di Richard Lang per il modulo Mephisto Portorose 32 Bit (v1.04, 24 MHz), dalla Sua ROM
vintage-about-port32a = Il programma di Richard Lang per il modulo Mephisto Portorose 32 Bit (v1.03), dalla Sua ROM
vintage-about-port32a_oc = Il programma di Richard Lang per il modulo Mephisto Portorose 32 Bit (v1.03, 24 MHz), dalla Sua ROM
vintage-about-port32b = Il programma di Richard Lang per il modulo Mephisto Portorose 32 Bit (v1.01), dalla Sua ROM
vintage-about-port32b_oc = Il programma di Richard Lang per il modulo Mephisto Portorose 32 Bit (v1.01, 24 MHz), dalla Sua ROM
vintage-about-port32t = Il programma Portorose di Richard Lang sulla macchina da torneo Mephisto 68030 (versione domestica, 36 MHz), dalla Sua ROM
vintage-about-lyon16 = Il programma di Richard Lang per il modulo Mephisto Lyon 16 Bit (v2.09), dalla Sua ROM
vintage-about-lyon16a = Il programma di Richard Lang per il modulo Mephisto Lyon 16 Bit (v2.07), dalla Sua ROM
vintage-about-lyon32 = Il programma di Richard Lang per il modulo Mephisto Lyon 32 Bit, dalla Sua ROM
vintage-about-lyon32_oc = Il programma di Richard Lang per il modulo Mephisto Lyon 32 Bit (24 MHz), dalla Sua ROM
vintage-about-lyon32t = Il programma Lyon di Richard Lang sulla macchina da torneo Mephisto 68030 (versione domestica), dalla Sua ROM
vintage-about-lyon32t8 = Il programma Lyon di Richard Lang sulla macchina da torneo Mephisto (50 MHz, 8 MB), dalla Sua ROM
vintage-about-van16 = Il programma di Richard Lang per il modulo Mephisto Vancouver 16 Bit, dalla Sua ROM
vintage-about-van32 = Il programma di Richard Lang per il modulo Mephisto Vancouver 32 Bit, dalla Sua ROM
vintage-about-van32_oc = Il programma di Richard Lang per il modulo Mephisto Vancouver 32 Bit (24 MHz), dalla Sua ROM
vintage-about-van32t = Il programma Vancouver di Richard Lang sulla macchina da torneo Mephisto 68030 (versione domestica), dalla Sua ROM
vintage-about-van32t8 = Il programma Vancouver di Richard Lang sulla macchina da torneo Mephisto (50 MHz, 8 MB), dalla Sua ROM
vintage-about-berl32t8p = Il programma TM Berlin di Richard Lang, mai messo in commercio, per la macchina da torneo Mephisto, dalla Sua ROM
vintage-about-berl16 = Il programma di Richard Lang per il Mephisto Berlin 68000 (v0.03), dalla Sua ROM
vintage-about-berl16_oc = Il programma di Richard Lang per il Mephisto Berlin 68000 (v0.03, 24 MHz), dalla Sua ROM
vintage-about-berl16a = Il programma di Richard Lang per il Mephisto Berlin 68000 (v0.02), dalla Sua ROM
vintage-about-berl16a_oc = Il programma di Richard Lang per il Mephisto Berlin 68000 (v0.02, 24 MHz), dalla Sua ROM
vintage-about-gen32 = Il programma di Richard Lang per il modulo Mephisto Genius 68030 (v4.01), dalla Sua ROM
vintage-about-gen32_oc = Il programma di Richard Lang per il modulo Mephisto Genius 68030 (v4.01, 66 MHz), dalla Sua ROM
vintage-about-gen32a = Il programma di Richard Lang per il modulo Mephisto Genius 68030 (v4.00), dalla Sua ROM
vintage-about-gen32a_oc = Il programma di Richard Lang per il modulo Mephisto Genius 68030 (v4.00, 66 MHz), dalla Sua ROM
vintage-about-montreal = Il programma Roma di Richard Lang per il Mephisto Montreal 68000, dalla Sua ROM
vintage-about-berlinp = Il programma di Richard Lang, quello del Genius, per il Mephisto Berlin Professional 68020, dalla Sua ROM
vintage-about-lond16 = Il programma London di Richard Lang, l'aggiornamento per i moduli Mephisto 16 Bit, dalla Sua ROM
vintage-about-lond32 = Il programma London di Richard Lang, l'aggiornamento per i moduli Mephisto 32 Bit, dalla Sua ROM
vintage-about-lond32_oc = Il programma London di Richard Lang, l'aggiornamento per i moduli Mephisto 32 Bit (24 MHz), dalla Sua ROM
vintage-about-lond32t = Il programma London di Richard Lang sulla macchina da torneo Mephisto 68030 (versione domestica), dalla Sua ROM
vintage-about-lond32t8 = Il programma London di Richard Lang sulla macchina da torneo Mephisto (50 MHz, 8 MB), dalla Sua ROM
vintage-about-gen32l = Il programma London di Richard Lang, l'aggiornamento per il modulo Mephisto Genius 68030, dalla Sua ROM
vintage-about-gen32l_oc = Il programma London di Richard Lang, l'aggiornamento per il modulo Mephisto Genius 68030 (66 MHz), dalla Sua ROM
vintage-about-berl16l = Il programma London di Richard Lang, l'aggiornamento per il Mephisto Berlin 68000, dalla Sua ROM
vintage-about-berl16l_oc = Il programma London di Richard Lang, l'aggiornamento per il Mephisto Berlin 68000 (24 MHz), dalla Sua ROM
vintage-about-berlinpl = Il programma London di Richard Lang, l'aggiornamento per il Mephisto Berlin Professional, dalla Sua ROM
vintage-about-fex68k = Il programma di Dan e Kathe Spracklen per il Fidelity Excel 68000, dalla Sua ROM
vintage-about-fex68ka = Un altro dump del programma degli Spracklen per il Fidelity Excel 68000, dalla Sua ROM
vintage-about-fex68kb = Un terzo dump del programma degli Spracklen per il Fidelity Excel 68000, dalla Sua ROM
vintage-about-fdes2000d = Il programma di Dan e Kathe Spracklen per il Fidelity Designer 2000 Display, dalla Sua ROM
vintage-about-fdes2100d = Il programma di Dan e Kathe Spracklen per il Fidelity Designer 2100 Display, con il libro delle aperture, dalla Sua ROM
vintage-about-fdes2100da = Il programma di Dan e Kathe Spracklen per il Fidelity Designer 2100 Display, con un'altra ROM del libro, dalla Sua ROM
vintage-about-fex68km2 = Il programma di Dan e Kathe Spracklen per il Fidelity Excel 68000 Mach II, dalla Sua ROM
vintage-about-fex68km2a = Il programma di Dan e Kathe Spracklen per il Fidelity Excel 68000 Mach II, un altro dump, dalla Sua ROM
vintage-about-fex68km3 = Il programma di Dan e Kathe Spracklen per il Fidelity Excel 68000 Mach III Master 2265, dalla Sua ROM
vintage-about-fex68km3a = Il programma di Dan e Kathe Spracklen per il Fidelity Excel 68000 Mach III Master 2265, un altro dump, dalla Sua ROM
vintage-about-fex68km3b = Il programma di Dan e Kathe Spracklen per il Fidelity Excel 68000 Mach III Master 2265, un terzo dump, dalla Sua ROM
vintage-about-feagv2 = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde V2 (128 KiB), dalla Sua ROM
vintage-about-feagv6 = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde V6 (20 MHz, 512 KiB), dalla Sua ROM
vintage-about-feagv6_oc = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde V6 (25 MHz, 512 KiB), dalla Sua ROM
vintage-about-feagv7a_oc = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde V7 (2) (28 MHz, 1024 KiB), dalla Sua ROM
vintage-about-feagv7c_oc = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde V7 (4) (28 MHz, 1024 KiB), dalla Sua ROM
vintage-about-feagv9 = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde V9 (1) 32 MHz (68030, 1024 KiB), dalla Sua ROM
vintage-about-feagv9_oc = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde V9 (1) 40 MHz (68030, 1024 KiB), dalla Sua ROM
vintage-about-feagv9a = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde V9 (2) 32 MHz (68030, 1024 KiB), dalla Sua ROM
vintage-about-feagv9a_oc = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde V9 (2) 40 MHz (68030, 1024 KiB), dalla Sua ROM
vintage-about-feagv9b = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde V9 (3) 32 MHz (68030, 1024 KiB), dalla Sua ROM
vintage-about-feagv9b_oc = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde V9 (3) 40 MHz (68030, 1024 KiB), dalla Sua ROM
vintage-about-feagv9c = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde V9 (4) 32 MHz (68030, 1024 KiB), dalla Sua ROM
vintage-about-feagv9c_oc = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde V9 (4) 40 MHz (68030, 1024 KiB), dalla Sua ROM
vintage-about-feagv3 = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde V3 (512 KiB), dalla Sua ROM
vintage-about-feagv4 = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde 2265, dalla Sua ROM
vintage-about-feagv4a = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde 2265, un altro dump, dalla Sua ROM
vintage-about-feagv4b = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde 2265, un terzo dump, dalla Sua ROM
vintage-about-feagv5 = Il programma degli Spracklen sui due 68000 del Fidelity Elite Avant Garde V5, dalla Sua ROM
vintage-about-feagv7 = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde 2325 su un 68020, dalla Sua ROM
vintage-about-feagv7a = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde 2325, un altro dump, dalla Sua ROM
vintage-about-feagv7b = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde 2325, un terzo dump, dalla Sua ROM
vintage-about-feagv7c = Il programma di Dan e Kathe Spracklen per il Fidelity Elite Avant Garde 2325, un quarto dump, dalla Sua ROM
vintage-about-fdes2265 = Il programma di Dan e Kathe Spracklen per il Fidelity Designer Mach III Master 2265, dalla Sua ROM
vintage-about-fdes2265a = Il programma di Dan e Kathe Spracklen per il Fidelity Designer Mach III Master 2265, un altro dump, dalla Sua ROM
vintage-about-fex68km4 = Il programma di Dan e Kathe Spracklen per il Fidelity Excel 68020 Mach IV Master 2325, dalla Sua ROM
vintage-about-fex68km4a = Il programma di Dan e Kathe Spracklen per il Fidelity Excel 68020 Mach IV Master 2325, un altro dump, dalla Sua ROM
vintage-about-feagv10 = Il programma degli Spracklen per il Fidelity Elite Avant Garde V10 su un 68040, dalla Sua ROM
vintage-about-fdes2325 = Il programma di Dan e Kathe Spracklen per il Fidelity Designer Mach IV 68020 Master 2325, dalla Sua ROM
vintage-about-premiere = Il programma Vancouver di Richard Lang per il Fidelity Elite Premiere, dalla Sua ROM
vintage-about-feagv11 = Il Fidelity Elite Avant Garde 68060 di Wilfried Bucke, con il programma V10 degli Spracklen, dalla Sua ROM
vintage-about-diablo68 = Il programma di David Kittinger per il Novag Diablo 68000, dalla Sua ROM
vintage-about-diablo68a = Il programma di David Kittinger per il Novag Diablo 68000, un altro dump, dalla Sua ROM
vintage-about-diablo68b = Il programma di David Kittinger per il Novag Diablo 68000, un terzo dump, dalla Sua ROM
vintage-about-diablo68c = Il programma di David Kittinger per il Novag Diablo 68000, un quarto dump, dalla Sua ROM
vintage-about-scorpio68 = Il programma di David Kittinger per il Novag Scorpio 68000, dalla Sua ROM
vintage-about-sphinx40 = Il Cyrus 68K di Mark Taylor, con i consigli di David Levy, per il CXG Sphinx 40, dalla Sua ROM
vintage-about-chmate = Il MicroChess di Peter Jennings, migliorato, per il Commodore Chessmate, dalla Sua ROM
vintage-about-prodigy = Morphy, derivato da Sargon 2.5, per l'Applied Concepts Destiny Prodigy, dalla Sua ROM
vintage-about-ssystem3 = Il programma di Mike Johnson (Philidor Software) per lo SciSys Chess Champion Super System III, dalla Sua ROM
vintage-about-ssystem4 = Il programma di Mike Johnson (Philidor Software) per lo SciSys Chess Champion Super System IV, dalla Sua ROM
vintage-about-intchess = Il programma di Intelligent Games per il loro Intelligent Chess, prodotto da SciSys, dalla Sua ROM
vintage-about-cncchess2 = Il programma del Computer Chess di Conic (modello 7012), dalla Sua ROM
vintage-about-cncchess2x = Il programma del Computer Chess di Conic (modello 7012, versione modificata), dalla Sua ROM
vintage-about-cncchess3 = Il programma del Computer Chess di Conic (modello 7013 Korchnoi), dalla Sua ROM
vintage-about-schess = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Sensor Chess, dalla Sua ROM
vintage-about-ccmk5 = Il programma di David Broughton e Mark Taylor (Philidor Software) per lo SciSys Chess Champion Mark V, dalla Sua ROM
vintage-about-prschess = Il programma di Julio Kaplan e Craig Barnes per lo SciSys President Chess, dalla Sua ROM
vintage-about-compan = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Chess Companion, dalla Sua ROM
vintage-about-ccmk6 = Il programma di David Broughton e Mark Taylor (Philidor Software) per lo SciSys Chess Champion Mark VI, dalla Sua ROM
vintage-about-conc = Il programma di Ulf Rathsman per il modulo standard Conchess, dalla Sua ROM
vintage-about-conca = Il programma di Ulf Rathsman per il modulo standard Conchess, un altro dump, dalla Sua ROM
vintage-about-sstar28k = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Superstar 28K, dalla Sua ROM
vintage-about-concgla = Il Glasgow di Ulf Rathsman per il Conchess Princhess, dalla Sua ROM
vintage-about-concglap = Il Glasgow Plus di Ulf Rathsman per il Conchess Plymate, dalla Sua ROM
vintage-about-concglapa = Il Glasgow Plus di Ulf Rathsman per il Conchess Plymate, un altro dump, dalla Sua ROM
vintage-about-tstar432 = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Kasparov Turbostar 432, dalla Sua ROM
vintage-about-tstar432a = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Kasparov Turbostar 432, estratto da un Superstar 36K, dalla Sua ROM
vintage-about-tstar432b = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Kasparov Turbostar 432, un altro dump, dalla Sua ROM
vintage-about-concams = L'Amsterdam di Ulf Rathsman per il Conchess Plymate, dalla Sua ROM
vintage-about-concams5 = L'Amsterdam di Ulf Rathsman per il Conchess Plymate, modulo a 5,5 MHz, dalla Sua ROM
vintage-about-concams8 = L'Amsterdam di Ulf Rathsman per il Conchess Plymate A2/8, modulo a 8 MHz, dalla Sua ROM
vintage-about-stratos = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Stratos, dalla Sua ROM
vintage-about-stratosa = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Stratos, un'altra revisione, dalla Sua ROM
vintage-about-tkinga = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Turbo King (versione B), dalla Sua ROM
vintage-about-tkingb = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Turbo King (versione B, un'altra revisione), dalla Sua ROM
vintage-about-cc2150 = Il programma di Julio Kaplan e Craig Barnes per il Chess Champion 2150, prodotto da Saitek, dalla Sua ROM
vintage-about-coronaa = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Corona (versione C), dalla Sua ROM
vintage-about-coronab = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Corona (versione C, un'altra revisione), dalla Sua ROM
vintage-about-simultanoa = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Simultano (versione B), dalla Sua ROM
vintage-about-simultano = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Simultano (versione C), dalla Sua ROM
vintage-about-tking = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Turbo King (versione D), dalla Sua ROM
vintage-about-tkingx = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Turbo King II (versione D++ modificata), dalla Sua ROM
vintage-about-corona = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Corona (versione D+), dalla Sua ROM
vintage-about-coronax = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Corona II (versione D++ modificata), dalla Sua ROM
vintage-about-concvicp = Il Victoria di Ulf Rathsman per il Conchess Plymate (prototipo), dalla Sua ROM
vintage-about-csc = Il programma di Dan e Kathe Spracklen per il Fidelity Champion Sensory Chess Challenger, dalla Sua ROM
vintage-about-csce = Il programma degli Spracklen per il Fidelity Elite Champion Challenger, dalla Sua ROM
vintage-about-cscet = Il Fidelity Elite Champion che vinse il campionato del mondo del 1981 a Travemünde, dalla Sua ROM
vintage-about-fpres = Il programma di Dan e Kathe Spracklen per il Fidelity Prestige Challenger, dalla Sua ROM
vintage-about-fpresa = Un altro set del programma originale del Fidelity Prestige Challenger, di Dan e Kathe Spracklen, dalla Sua ROM
vintage-about-fpresb = Un altro set del programma originale del Fidelity Prestige Challenger, di Dan e Kathe Spracklen, dalla Sua ROM
vintage-about-fpresc = Un altro set del programma originale del Fidelity Prestige Challenger, di Dan e Kathe Spracklen, dalla Sua ROM
vintage-about-fpresd = Un altro set del programma originale del Fidelity Prestige Challenger, di Dan e Kathe Spracklen, dalla Sua ROM
vintage-about-fprese = Un altro set del programma originale del Fidelity Prestige Challenger, di Dan e Kathe Spracklen, dalla Sua ROM
vintage-about-fscc9b = Il programma di Dan e Kathe Spracklen per il Fidelity Sensory Chess Challenger «9», revisione B, dalla Sua ROM
vintage-about-fscc9c = Il programma di Dan e Kathe Spracklen per il Fidelity Sensory Chess Challenger «9», revisione C, dalla Sua ROM
vintage-about-fscc9 = Il programma di Dan e Kathe Spracklen per il Fidelity Sensory Chess Challenger «9» (rev. D), dalla Sua ROM
vintage-about-super9cc = Il programma dell'Elite A/S sul Fidelity Super «9» Sensory Chess Challenger, dalla Sua ROM
vintage-about-feas = Il programma di Dan e Kathe Spracklen per il Fidelity Elite A/S Challenger, dalla Sua ROM
vintage-about-fpresbu = Il programma Budapest degli Spracklen per il Fidelity Prestige Challenger, dalla Sua ROM
vintage-about-feasbu = Il programma Budapest degli Spracklen per il Fidelity Elite A/S Challenger, dalla Sua ROM
vintage-about-feasbua = Il programma Budapest sul Fidelity Elite A/S modello EWC (3,58 MHz), dalla Sua ROM
vintage-about-fscc9ps = Il Sensory 9 di Fidelity Deutschland su una scacchiera magnetica, dalla Sua ROM
vintage-about-fpresgla = Il programma Glasgow degli Spracklen per il Fidelity Prestige Challenger, dalla Sua ROM
vintage-about-feasgla = Il programma Glasgow degli Spracklen per il Fidelity Elite A/S Challenger, dalla Sua ROM
vintage-about-feasglaa = Il programma Glasgow degli Spracklen per il Fidelity Elite A/S Challenger, un altro set, dalla Sua ROM
vintage-about-feasglab = Il programma Glasgow degli Spracklen per il Fidelity Elite A/S Challenger, un terzo set, dalla Sua ROM
vintage-about-fscc12a = Il programma degli Spracklen per il Fidelity Sensory Chess Challenger «12», dalla Sua ROM
vintage-about-felega = Il programma degli Spracklen per il Fidelity Elegance Chess Challenger (modello AS12), dalla Sua ROM
vintage-about-felega1 = Il programma degli Spracklen per il Fidelity Elegance Chess Challenger (modello AS12), un altro set, dalla Sua ROM
vintage-about-felega2 = Il programma degli Spracklen per il Fidelity Elegance Chess Challenger (modello AS12), un terzo set, dalla Sua ROM
vintage-about-felega3 = Il programma degli Spracklen per il Fidelity Elegance Chess Challenger (modello AS12), un quarto set, dalla Sua ROM
vintage-about-feasx = Un prototipo a 5 MHz del Fidelity Elite A/S, dalla Sua ROM
vintage-about-fexceld = Il programma Excellence del 1987 degli Spracklen nel Fidelity Excel Display, dalla Sua ROM
vintage-about-fexcelv = Il programma Excellence del 1987 degli Spracklen nel Fidelity Voice Excellence, dalla Sua ROM
vintage-about-fexcelpa = Un'altra ROM del Fidelity Par Excellence, dalla Sua ROM
vintage-about-feag = Il programma degli Spracklen per il Fidelity Elite Avant Garde (modello 6081), dalla Sua ROM
vintage-about-feagpriv = La conversione dell'Elite Avant Garde fatta da Fidelity Deutschland, dalla Sua ROM
vintage-about-feag2100 = Il programma degli Spracklen per il Fidelity Elite Avant Garde 2100, dalla Sua ROM
vintage-about-feag2100a = Il programma degli Spracklen per il Fidelity Elite Avant Garde 2100, un altro set, dalla Sua ROM
vintage-about-feleg = Il programma degli Spracklen per il Fidelity Elegance Chess Challenger (modello 6085), dalla Sua ROM
vintage-about-fscc12 = Il programma degli Spracklen per il Fidelity Sensory Chess Challenger «12 B» (modello 6086), dalla Sua ROM
vintage-about-chesstera = Il Chesster Challenger parlante di Fidelity, dalla Sua ROM
vintage-about-chesster = Il Chesster Challenger parlante di Fidelity, versione 1.3, dalla Sua ROM
vintage-about-grandmas = Il Grand Master di Milton Bradley muove i pezzi con un magnete sotto la scacchiera, dalla Sua ROM
vintage-about-fphantom = Il Phantom di Fidelity muove i pezzi con un magnete sotto la scacchiera, dalla Sua ROM
vintage-about-cphantom = Il Chesster Phantom di Fidelity muove i pezzi con un magnete sotto la scacchiera, dalla Sua ROM
vintage-about-emirage = Il Mirage di Excalibur muove i pezzi con un magnete sotto la scacchiera, dalla Sua ROM
vintage-about-kishona = Il Kishon Chesster tedesco (Fidelity), versione 2.2, dalla Sua ROM
vintage-about-kishon = Il Kishon Chesster tedesco (Fidelity), versione 2.3, dalla Sua ROM
vintage-about-compan2 = Il LogiChess di Kaare Danielsen per lo SciSys Chess Companion II, dalla Sua ROM
vintage-about-expchess = Il LogiChess di Kaare Danielsen per lo SciSys Explorer Chess, dalla Sua ROM
vintage-about-turbo16k = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Kasparov Turbo 16K, dalla Sua ROM
vintage-about-t1850 = Il programma a 16 livelli di Julio Kaplan e Craig Barnes per il 1850 Deluxe Table Chess di Tandy, prodotto da SciSys, dalla Sua ROM
vintage-about-leonardob = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Kasparov Leonardo (versione 1.0), dalla Sua ROM
vintage-about-leonardoa = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Kasparov Leonardo (versione 1.2), dalla Sua ROM
vintage-about-leonardo = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Kasparov Leonardo, dalla Sua ROM
vintage-about-turbos24k = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Kasparov Turbo S-24K, dalla Sua ROM
vintage-about-galileo = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Galileo, dalla Sua ROM
vintage-about-conquist = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Conquistador, dalla Sua ROM
vintage-about-renaissa = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Renaissance, dalla Sua ROM
vintage-about-renaissaa = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Renaissance, seconda ROM, dalla Sua ROM
vintage-about-renaissab = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Renaissance, terza ROM, dalla Sua ROM
vintage-about-constjr = Il programma di David Kittinger per il Novag Constellation Junior, dalla Sua ROM
vintage-about-nvip = Il programma di David Kittinger per il Novag VIP, una macchina a tastiera, dalla Sua ROM
vintage-about-nprimo = Il programma di David Kittinger per il Novag Primo, dalla Sua ROM
vintage-about-accord = Il programma di David Kittinger per il Novag Accord, dalla Sua ROM
vintage-about-supremo = Il programma di David Kittinger per il Novag Supremo, dalla Sua ROM
vintage-about-nsvipc = Il programma di David Kittinger per il Novag Super VIP (versione 1.01), dalla Sua ROM
vintage-about-nsvipb = Il programma di David Kittinger per il Novag Super VIP (versione 1.03), dalla Sua ROM
vintage-about-nsvipa = Il programma di David Kittinger per il Novag Super VIP (versione 3.6), dalla Sua ROM
vintage-about-nsvip = Il programma di David Kittinger per il Novag Super VIP, dalla Sua ROM
vintage-about-mentor16 = Il programma di David Kittinger per il Novag Mentor 16, dalla Sua ROM
vintage-about-beluga = Il programma di David Kittinger per il Novag Beluga, dalla Sua ROM
vintage-about-nsnova = Il programma di David Kittinger per il Novag Super Nova, dalla Sua ROM
vintage-about-nsnovaa = Il programma di David Kittinger per il Novag Super Nova, seconda ROM, dalla Sua ROM
vintage-about-enterp = Il LogiChess di Kaare Danielsen per il CXG Enterprise «S» di Newcrest, dalla Sua ROM
vintage-about-senterp = Il programma di Kaare Danielsen per il Super Enterprise di CXG (modello 210), dalla Sua ROM
vintage-about-senterpc = Il programma di Kaare Danielsen per il Super Enterprise di CXG (modello 210.C), dalla Sua ROM
vintage-about-scprof = Il programma di Frans Morsch per lo Sphinx Chess Professor di CXG, dalla Sua ROM
vintage-about-y301xl = Il programma di Intelligent Chess Software per lo Yeno 301 XL, dalla Sua ROM
vintage-about-y416xl = Il programma di Frans Morsch per lo Yeno 416 XL, dalla Sua ROM
vintage-about-europa = Il programma a chip singolo di Frans Morsch per il Mephisto Europa, dalla Sua ROM
vintage-about-triomphe = Il programma di Intelligent Chess Software per il Chess King Triomphe, dalla Sua ROM
vintage-about-cmpchess = Il programma di DataCash Systems per il CompuChess, giocato tramite i tasti, dalla Sua ROM
vintage-about-ccmk1 = Il programma del CompuChess nel Chess Champion MK I di Novag, dalla Sua ROM
vintage-about-cmpchess2 = Il programma di DataCash Systems per il CompuChess Second Edition, dalla Sua ROM
vintage-about-borisa = Il primo programma di Applied Concepts per Boris, giocato tramite i tasti, dalla Sua ROM
vintage-about-boris = Il programma di Applied Concepts per Boris (rev. 01), giocato tramite i tasti, dalla Sua ROM
vintage-about-borisdpl = Il programma di Applied Concepts per il Boris Diplomat, giocato tramite i tasti, dalla Sua ROM
vintage-about-cncchess = Il CompuChess Second Edition rielaborato da Conic per il proprio Computer Chess (modello 7011), dalla Sua ROM
vintage-about-chesstrv = Il programma di Philidor Software per il Chess Traveler di SciSys (Novag Pocket Chess), dalla Sua ROM
vintage-about-ccdelta1 = La rielaborazione di Boris Master fatta da SciSys per il Chess Champion Delta-1, dalla Sua ROM
vintage-about-cp2000 = Il programma di Philidor Software per il Chess Partner 2000 di SciSys, dalla Sua ROM
vintage-about-mchess = Il programma di Julio Kaplan (Teletape Productions) per il Computer Chess di Mattel, dalla Sua ROM
vintage-about-exechess = Il programma di Philidor Software per l'Executive Chess di SciSys, dalla Sua ROM
vintage-about-tchess = Il programma Electronic Chess di Tryom, dalla Sua ROM
vintage-about-chesstrvi = Il programma di Philidor Software per il Chess Intercontinental Traveler di SciSys, dalla Sua ROM
vintage-about-nmicro = Il programma Micro Chess di Novag, dalla Sua ROM
vintage-about-nmicro2 = Il programma di Heuristic Software per il Novag Micro II, dalla Sua ROM
vintage-about-mephisto = Il programma di Thomas Nitsche ed Elmar Henne per il primo Mephisto, dalla Sua ROM
vintage-about-mephistoa = Il programma di Thomas Nitsche ed Elmar Henne per il primo Mephisto, secondo set di ROM, dalla Sua ROM
vintage-about-mephisto1x = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto 1X, dalla Sua ROM
vintage-about-mephisto2 = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto II, dalla Sua ROM
vintage-about-mephisto2a = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto II, set 2, dalla Sua ROM
vintage-about-mephisto2b = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto II, set 3, dalla Sua ROM
vintage-about-mephistoe2o = Il programma di Thomas Nitsche ed Elmar Henne per il primo Mephisto ESB II, dalla Sua ROM
vintage-about-mephistoe2 = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto ESB II (scacchiera ESB 6000), dalla Sua ROM
vintage-about-mephistoe2a = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto ESB II, set 2, dalla Sua ROM
vintage-about-mephistoj = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto Junior, dalla Sua ROM
vintage-about-mephisto3 = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto III, sulla scacchiera ESB 6000, dalla Sua ROM
vintage-about-mephisto3a = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto III, set 2, dalla Sua ROM
vintage-about-mephisto3b = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto III, set 3, dalla Sua ROM
vintage-about-mephisto3c = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto III, set 4, dalla Sua ROM
vintage-about-mephisto3d = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto III, set 5, dalla Sua ROM
vintage-about-mm1 = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto MM I modulare, dalla Sua ROM
vintage-about-mm1a = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto MM I modulare, versione A, dalla Sua ROM
vintage-about-mmirage = Il programma di Thomas Nitsche ed Elmar Henne per il Mephisto Mirage, dalla Sua ROM
vintage-about-miniscc = Il programma di Ron Nelson per il Fidelity Mini Sensory Chess Challenger (versione MCS-48), dalla Sua ROM
vintage-about-miniscco = Il programma di Ron Nelson per il Fidelity Mini Sensory Chess Challenger (versione Z8), dalla Sua ROM
vintage-about-cac_z8 = Il programma di Ron Nelson per il Fidelity Mini Sensory · Challenger Advanced Chess (versione Z8), dalla Sua ROM
vintage-about-cbo_z8 = Il programma di Ron Nelson per il Fidelity Mini Sensory · Challenger Book Openings (versione Z8), dalla Sua ROM
vintage-about-classica = Il programma di Ron Nelson per il Fidelity Classic (modello CC8), dalla Sua ROM
vintage-about-classic = Il programma di Ron Nelson per il Fidelity Classic (modello 6079), anche quello del Gambit, dalla Sua ROM
vintage-about-gambitv = Il programma di Ron Nelson per il Fidelity Gambit Voice, dalla Sua ROM
vintage-about-feldo = Il programma di Ron Nelson per il Fidelity Eldorado Chess Challenger, prodotto da CXG, dalla Sua ROM
vintage-about-im01 = Il programma del sovietico Elektronika IM-01 di Svetlana, dalla Sua ROM
vintage-about-im01t = Il programma migliorato dell'Elektronika IM-01T di Svetlana, dalla Sua ROM
vintage-about-im05 = Il programma dell'Elektronika IM-05 di Svetlana, dalla Sua ROM
vintage-about-debutm = Il programma Mirage di Vladimir Rybinkin per il Debut-M di Energopribor, dalla Sua ROM
vintage-about-diogenes501 = Programma DOS di Jörg Burwitz con il libro delle aperture, dal Suo archivio
vintage-about-rex230 = Programma DOS di Larry Kaufman e Don Dailey, dal Suo archivio
vintage-about-zarkov304 = Programma DOS di John Stanback, dal Suo archivio
vintage-about-psion213 = Programma DOS di Richard Lang, dal Suo archivio
vintage-about-sargon5 = Programma DOS di Dan e Kathe Spracklen, dal Suo archivio
vintage-about-battle = Programma DOS di Interplay, dal Suo archivio
vintage-about-battle4000 = { vintage-about-battle }
vintage-about-kgambit = Programma DOS di Heuristic Software, dal Suo archivio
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
vintage-about-rebel12 = Programma DOS di Ed Schröder, dal Suo archivio
vintage-about-cstal = Programma DOS di Chris Whittington, dal Suo archivio
vintage-about-tascbase = Programma DOS di Johan de Koning, dal Suo archivio
vintage-about-gideon = Programma DOS di Ed Schröder, dal Suo archivio
vintage-about-mchess171 = Programma DOS di Marty Hirsch, dal Suo archivio
vintage-about-cm2100 = Programma DOS di The Software Toolworks, dal Suo archivio
vintage-about-mcp5 = Programma DOS di Marty Hirsch, dal Suo archivio
vintage-about-tiger10 = Programma DOS di Christophe Théron, dal Suo archivio
vintage-about-nimzo35 = Programma DOS di Chrilly Donninger, dal Suo archivio
vintage-about-zeus31 = Programma DOS di Gerardo Castaño, dal Suo archivio
vintage-about-wchess105 = Programma DOS di David Kittinger, dal Suo archivio
vintage-about-comet = Programma DOS di Ulrich Türke, dal Suo archivio
vintage-about-kallisto2 = Programma DOS di Bart Weststrate, dal Suo archivio
vintage-about-socrates95 = Programma DOS di Don Dailey & Larry Kaufman, dal Suo archivio
vintage-about-fritz2 = Programma DOS di Frans Morsch, dal Suo archivio
vintage-about-fritz3 = Programma DOS di Frans Morsch, dal Suo archivio
vintage-about-kchess12 = Ark Angles ha distribuito K-Chess di Rob McDonell come shareware in Australia. Queste edizioni per DOS giocano a un secondo per mossa senza il libro delle aperture facoltativo.
vintage-about-kchess15 = { vintage-about-kchess12 }
vintage-about-kchess20 = { vintage-about-kchess12 }
vintage-about-kchess22 = { vintage-about-kchess12 }
vintage-about-siberian106 = Eugene Nalimov ha pubblicato Siberian Chess come shareware. FemtoChess imposta 60 mosse in cinque minuti e disattiva il gioco casuale e il calcolo durante il tuo turno.
vintage-about-siberian201 = { vintage-about-siberian106 }
vintage-about-siberian215 = { vintage-about-siberian106 }
vintage-about-wappler = Thomas Mally ha scritto Wappler per DOS in Austria. FemtoChess usa l’edizione tedesca e chiede una mossa con il tasto Esc dopo due secondi di tempo emulato.
vintage-about-chess88 = In Chess88 di Don Berg le frecce spostano il cursore dal re. Canc solleva un pezzo e Ins lo posa. FemtoChess invia questi tasti al livello uno.
vintage-about-mychess = David Kittinger ha scritto MyChess. Roy Gillogly ha curato la grafica di questa edizione per IBM PC. FemtoChess usa la versione ad alta risoluzione al livello uno.
vintage-about-power53 = PowerChess veniva distribuito come shareware per DOS. La versione 5.3 usa i tasti funzione per cambiare lato e impostare il tempo per mossa. Nella versione 6.0 questi comandi si trovano nel menu Play.
vintage-about-power60 = { vintage-about-power53 }
vintage-about-ychess108 = Nel 1995 Roman Antonczyk invitava i giocatori di YChess per DOS a inviargli una cartolina. Il programma permette di digitare le coordinate delle mosse o di scegliere le case con il cursore.
vintage-about-ychess109 = { vintage-about-ychess108 }
vintage-about-ychess110 = { vintage-about-ychess108 }
vintage-about-chessfiz14 = Andreas Herrmann ha scritto ChessFiz in Turbo Pascal. Calcola due semimosse senza libro di aperture.
vintage-about-chessfiz16 = { vintage-about-chessfiz14 }
vintage-about-now100 = Il programma shareware per DOS di Mark Lefler calcola due semimosse senza libro di aperture.
vintage-about-nova100 = In Nova Chess di Thomas Starke il mouse serve per muovere i pezzi e usare i menu. FemtoChess imposta la profondità di calcolo a due semimosse.
vintage-about-nova111 = { vintage-about-nova100 }
vintage-about-nova112 = { vintage-about-nova100 }
vintage-about-edchess202 = EdChess usa il libro delle aperture e impiega in media cinque secondi per mossa. Non calcola durante il turno avversario.
vintage-about-edchess230 = { vintage-about-edchess202 }
vintage-about-edchess3 = { vintage-about-edchess202 }
vintage-about-bluebush = Bluebush gioca al primo degli otto livelli, Novice.
vintage-about-cyrus = Cyrus gioca al livello 1 con i suoi libri di aperture.
vintage-about-kstalker = KnightStalker è l’edizione americana di Fritz 1 di Frans Morsch.
vintage-about-mephadv = Mephisto Advantage usa il motore di Ed Schröder e il libro di aperture MEPH.
vintage-about-patzer = Patzer di Roland Pfister usa il suo libro di aperture e le tabelle dei finali.
vintage-about-spoc = SPOC gioca al livello 1. Nell’interfaccia originale si usano le frecce per selezionare le due case.
vintage-about-bftc = Gioca contro BFTC Trainer di Richard Lang, il motore incluso nelle lezioni.
vintage-about-mirage174 = Mirage 17.40 gioca con il proprio libro di aperture al livello da tre minuti.
vintage-about-gandalf21 = Gandalf 2.1 per DOS di Steen Suurballe include un archivio di partite.
vintage-about-diep140 = Vincent Diepeveen ha presentato questa versione di Diep al campionato aperto olandese di scacchi per computer.
vintage-about-vchess = Virtua Chess di Titus, edizione DOS del 1995. Il computer può giocare con il Bianco o con il Nero.
vintage-about-phil1360 = Philidor di David Broughton gioca in modalità blitz con un secondo per mossa. Non calcola durante il turno avversario.
vintage-about-phil1420 = { vintage-about-phil1360 }
vintage-about-phil1502 = { vintage-about-phil1360 }
vintage-about-wcc87 = World Class Chess di Softcorp Software è uscito nel 1987. La scacchiera ruota per mostrare sempre in basso i pezzi del giocatore.
vintage-about-quest31 = { vintage-about-fritz3 }
vintage-about-hiarcs71 = Programma DOS di Mark Uniacke, dal Suo archivio
vintage-about-hiarcs6 = Programma DOS di Mark Uniacke, dal Suo archivio
vintage-about-hiarcs3 = Programma DOS di Mark Uniacke, dal Suo archivio
vintage-about-isichess25 = Programma DOS di Gerd Isenberg, dal Suo archivio
vintage-about-genius1 = Programma DOS di Richard Lang, dal Suo archivio
vintage-about-genius5 = Programma DOS di Richard Lang, dal Suo archivio
vintage-about-genius3 = Programma DOS di Richard Lang, dal Suo archivio
vintage-about-centaur3 = Programma DOS di Viktor Vikhrev, dal Suo archivio
vintage-about-colossus = Programma DOS di Martin Bryant, dal Suo archivio
vintage-about-hiarcs1 = Programma DOS di Mark Uniacke, dal Suo archivio
vintage-about-nero53 = Programma DOS di Jari Huikari, dal Suo archivio
vintage-about-chesskng = Il programma di scacchi del Chess King tascabile di I-Star, dalla Sua ROM
vintage-about-cc1 = Il programma di Ron Nelson per il Fidelity Chess Challenger, il primo computer scacchistico venduto, dalla Sua ROM
vintage-about-cc1x = Il programma di Ron Nelson per il Fidelity Chess Challenger 1 (visualizzazione modificata delle coordinate), dalla Sua ROM
vintage-about-cc3 = Il programma di Ron Nelson per il Fidelity Chess Challenger potenziato (3 livelli), dalla Sua ROM
vintage-about-cc10a = Il primo programma di Ron Nelson per il Fidelity Chess Challenger «10», dalla Sua ROM
vintage-about-cc10 = Il programma di Ron Nelson per il Fidelity Chess Challenger «10» (modello CCX, rev. B), dalla Sua ROM
vintage-about-cc10c = Il programma di Ron Nelson per il Fidelity Chess Challenger UCC10 (10 livelli), dalla Sua ROM
vintage-about-cc7a = Il programma di Ron Nelson per il Fidelity Chess Challenger «7» (revisione B), dalla Sua ROM
vintage-about-vcca = Il programma di Ron Nelson per il Fidelity Voice Chess Challenger, prima ROM (senza la voce), dalla Sua ROM
vintage-about-vcc = Il programma di Ron Nelson per il Fidelity Voice Chess Challenger (senza la voce), dalla Sua ROM
vintage-about-cc7 = Il programma di Ron Nelson per il Fidelity Chess Challenger «7», dalla Sua ROM
vintage-about-avcc = Il programma di Ron Nelson per il Fidelity Advanced Voice Chess Challenger (senza la voce), dalla Sua ROM
vintage-about-fscc8 = Il programma di Ron Nelson per il Fidelity Sensory Chess Challenger «8», la prima scacchiera sensoriale, dalla Sua ROM
vintage-about-vsc = Il programma di Ron Nelson per il Fidelity Voice Sensory Chess Challenger (senza la voce), dalla Sua ROM
vintage-about-sc2a = Il programma del Chess Challenger 10 C di Fidelity, modificato per lo Schachcomputer SC 2 della RDT, prima ROM, dalla Sua ROM
vintage-about-sc2 = Il programma del Chess Challenger 10 C di Fidelity, modificato per lo Schachcomputer SC 2 della RDT (rev. E), dalla Sua ROM
vintage-about-regence = Il Cyrus di Richard Lang per La Régence di France Double R, dalla Sua ROM
vintage-about-chessmsta = Il programma di Rüdiger Worbs e Dieter Schultze per il Chess-Master della RDT, sul primo modello (2,46 MHz), dalla Sua ROM
vintage-about-chessmst = Il programma di Rüdiger Worbs e Dieter Schultze per il Chess-Master della RDT, dalla Sua ROM
vintage-about-chessmstdm = Il programma di Rüdiger Worbs e Dieter Schultze per il Chess-Master Diamond della RDT, dalla Sua ROM
vintage-about-lc80e = SC-80 sulla versione per l’esportazione del computer didattico LC 80
vintage-about-poly880s = Programma di scacchi SC 1 per il Poly-Computer 880
vintage-about-slc1a = SC 1 v2, il secondo programma del kit SLC 1
vintage-about-slc1 = Il kit Schach- und Lerncomputer SLC 1 di Dieter Scheuschner, con il programma del Sensory Chess Challenger 8, dalla Sua ROM
vintage-about-ch2001 = Il Cyrus di Richard Lang per il Chess 2001 di Newcrest (CXG), dalla Sua ROM
vintage-about-savant = Il MyChess di David Kittinger per il Novag Savant, dalla Sua ROM
vintage-about-savant2 = Il MyChess di David Kittinger per il Novag Savant II, con un libro delle aperture più ampio, dalla Sua ROM
vintage-about-robotadv = Il MyChess di David Kittinger per il Novag Chess Robot Adversary, che muove con un braccio robotico, dalla Sua ROM
vintage-about-avrmax = Il micro-Max di H.G. Muller sull'AVR-Max Chess Computer di Elektor, dalla Sua ROM
vintage-about-avrmaxg = Il micro-Max di H.G. Muller sull'AVR-Max-Schachzwerg di Elektor (in tedesco), dalla Sua ROM
vintage-about-atm18mcc = Il micro-Max di H.G. Muller sull'ATM18 Mini Chess Computer di Elektor, dalla Sua ROM
vintage-about-cc2schach = Il micro-Max di H.G. Muller sul CC2-Schachzwerg di Elektor (in tedesco), dalla Sua ROM
vintage-about-smchess = Il programma di Mark Taylor per lo SciSys Mini Chess, dalla Sua ROM
vintage-about-tschess = Il programma di Mark Taylor per lo SciSys Travel Sensor Chess, dalla Sua ROM
vintage-about-strong = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Sensor Chess (Strong Play), dalla Sua ROM
vintage-about-csss = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Sensor Chess (Classical Style Super Strong), dalla Sua ROM
vintage-about-hmss = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Sensor Chess (Hyper Modern Super Strong), dalla Sua ROM
vintage-about-fscc6 = Il programma di Ron Nelson per il Fidelity Sensory Chess Challenger 6, dalla Sua ROM
vintage-about-cac = Il programma di Ron Nelson per il Fidelity Mini Sensory II (Challenger Advanced Chess), dalla Sua ROM
vintage-about-compan3 = Il programma di Julio Kaplan e Craig Barnes per lo SciSys Kasparov Companion III, dalla Sua ROM
vintage-about-tmate = Il programma di Julio Kaplan e Craig Barnes per il Saitek Kasparov Team-Mate, dalla Sua ROM
vintage-about-scpchess = CXG Sensor Computachess, dalla Sua ROM
vintage-about-scpchessa = CXG Sensor Computachess, dalla Sua ROM
vintage-about-ch3008 = CXG Chess 3008, dalla Sua ROM
vintage-about-master = Chess King Master, dalla Sua ROM
vintage-about-excal = Mephisto Excalibur, dalla Sua ROM
vintage-about-excaltm = Mephisto Excalibur WCCC, dalla Sua ROM
vintage-about-boris25 = Applied Concepts GGM Boris 2.5, dalla Sua ROM
vintage-about-morphy = Applied Concepts GGM Morphy, dalla Sua ROM
vintage-about-sandy = Applied Concepts GGM Sandy, dalla Sua ROM
vintage-about-steinitz = Applied Concepts GGM Steinitz, dalla Sua ROM
vintage-about-chess = BREA Intellect-02 (3 livelli), dalla Sua ROM
vintage-about-chess2 = BREA Intellect-02 (4 livelli), dalla Sua ROM
vintage-about-kblitz = Saitek Kasparov Blitz, dalla Sua ROM
vintage-about-kblitza = Saitek Kasparov Blitz (prima versione), dalla Sua ROM
vintage-about-kblitzx = Saitek Kasparov Blitz X, dalla Sua ROM
vintage-about-kblitzxa = Saitek Kasparov Blitz X (prima versione), dalla Sua ROM
vintage-about-prisma = Saitek Kasparov Prisma, dalla Sua ROM
vintage-about-gk2000a = Saitek Kasparov GK 2000, dalla Sua ROM
vintage-about-gk2100 = Saitek Kasparov GK 2100, dalla Sua ROM
vintage-about-gk2000 = Saitek Kasparov GK 2000, dalla Sua ROM
vintage-about-centurion = Saitek Kasparov Centurion, dalla Sua ROM
vintage-about-cougar = Saitek Kasparov Cougar, dalla Sua ROM
vintage-about-tatraina = Saitek Turbo Advanced Trainer, dalla Sua ROM
vintage-about-tatrain = Saitek Turbo Advanced Trainer, dalla Sua ROM
vintage-about-chessac = Saitek Kasparov Chess Academy, dalla Sua ROM
vintage-about-schachak = Mephisto Schachakademie, dalla Sua ROM
vintage-about-mm6 = Mephisto MM VI, dalla Sua ROM
vintage-about-sapphire = Novag Sapphire, dalla Sua ROM
vintage-about-sapphire2 = Novag Sapphire II, dalla Sua ROM
vintage-about-diamond = Novag Diamond, dalla Sua ROM
vintage-about-diamond2 = Novag Diamond II, dalla Sua ROM
vintage-about-zircon2 = Novag Zircon II, dalla Sua ROM
vintage-about-emerclp = Novag Emerald Classic Plus, dalla Sua ROM
vintage-about-obsidian = Novag Obsidian, dalla Sua ROM
vintage-about-ivanto = Excalibur Ivan the Terrible, dalla Sua ROM
vintage-about-ivant = Excalibur Ivan the Terrible, dalla Sua ROM
vintage-about-igor = Excalibur Igor, dalla Sua ROM
vintage-about-egrandmas = Excalibur Grandmaster, dalla Sua ROM
vintage-about-slegend = CXG Sphinx Legend, dalla Sua ROM
vintage-about-kchala = Krypton Challenge, dalla Sua ROM
vintage-about-kchal = Krypton Challenge, dalla Sua ROM
vintage-about-regency = Krypton Regency, dalla Sua ROM
vintage-about-cpchess2 = CXG Computachess II, dalla Sua ROM
vintage-about-pchess = CXG Pocketchess, dalla Sua ROM
vintage-about-electrio = SciSys Electronic Trio, dalla Sua ROM
vintage-about-mk12 = SciSys Kasparov Mk 12, dalla Sua ROM
vintage-about-pmicrodx = Chess King Pocket Micro De-Luxe, dalla Sua ROM
vintage-about-sdiamond = Novag Star Diamond, dalla Sua ROM
vintage-about-ssapphire = Novag Star Sapphire, dalla Sua ROM
vintage-about-fcc20 = Tasc The Final ChessCard 2.0 (G65SC02, 5 MHz), dalla Sua ROM
vintage-about-fcc36 = Tasc The Final ChessCard 3.6 (G65SC02, 5 MHz), dalla Sua ROM
vintage-about-fcc10 = Tasc The Final ChessCard 1.0 (G65SC02, 5 MHz), dalla Sua ROM
vintage-about-fcc15 = Tasc The Final ChessCard 1.5 (G65SC02, 5 MHz), dalla Sua ROM
vintage-about-sjunior = CXG Sphinx Junior, dalla Sua ROM
vintage-about-sroyal = CXG Sphinx Royal, dalla Sua ROM
vintage-about-granada = CXG Sphinx Granada, dalla Sua ROM
vintage-about-supra = CXG Sphinx Supra, dalla Sua ROM
vintage-about-osa_maestroa = Saitek Maestro A1 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_maestro = Saitek Maestro D1 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_maestroa2 = Saitek Maestro A2 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_maestrob1 = Saitek Maestro B1 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_maestrob2 = Saitek Maestro B2 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_maestrob3 = Saitek Maestro B3 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_maestroc1 = Saitek Maestro C1 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_maestroc2 = Saitek Maestro C2 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_maestroc3 = Saitek Maestro C3 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_maestrod2 = Saitek Maestro D2 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_maestrodp = Saitek Maestro D+ (Galileo, OSA), dalla Sua ROM
vintage-about-osa_maestrodpp = Saitek Maestro D++ (Galileo, OSA), dalla Sua ROM
vintage-about-osa_analystb = Saitek Analyst B (Renaissance, OSA), dalla Sua ROM
vintage-about-osa_analystc1 = Saitek Analyst C1 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_analystc2 = Saitek Analyst C2 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_analystc3 = Saitek Analyst C3 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_analystd1 = Saitek Analyst D1 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_analyst = Saitek Analyst D2 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_analystdp = Saitek Analyst D+ (Galileo, OSA), dalla Sua ROM
vintage-about-osa_analystdpp = Saitek Analyst D++ (Galileo, OSA), dalla Sua ROM
vintage-about-osa_bforce = Saitek Brute Force (Galileo, OSA), dalla Sua ROM
vintage-about-osa_sparc = Saitek Kasparov SPARC 518 (Galileo, OSA), dalla Sua ROM
vintage-about-osa_sparc512a = Saitek Kasparov SPARC 512A (Galileo, OSA), dalla Sua ROM
vintage-about-risc2500 = Saitek RISC 2500 1.04 (ARM2), dalla Sua ROM
vintage-about-risc2500a = Saitek RISC 2500 1.03 (ARM2), dalla Sua ROM
vintage-about-montreux = Mephisto Montreux (ARM2), dalla Sua ROM
vintage-about-chessm31 = Tasc ChessMachine DR (ARM2), The King 2.2, dal Suo dischetto
vintage-about-tascr30 = Tasc R30 King 2.50 (ARM60), dalla Sua ROM
vintage-about-tascr30a = Tasc R30 King 2.20 (ARM60), dalla Sua ROM
vintage-about-tascr30b = Tasc R30 King 2.23 (ARM60), dalla Sua ROM
vintage-about-tascr30g = Tasc R30 Gideon (ARM60), dalla Sua ROM
vintage-about-tascr40 = Tasc R40 King 2.50 (ARM60, 40 MHz), dalla Sua ROM
vintage-about-tascr40a = Tasc R40 King 2.20 (ARM60, 40 MHz), dalla Sua ROM
vintage-about-tascr40b = Tasc R40 King 2.23 (ARM60, 40 MHz), dalla Sua ROM
vintage-about-tascr40g = Tasc R40 Gideon (ARM60, 40 MHz), dalla Sua ROM
vintage-about-mrisc = Mephisto RISC 1.2 (ARM2), dalla Sua ROM
vintage-about-mrisca = Mephisto RISC 1.0 (ARM2), dalla Sua ROM
vintage-about-mrisc2 = Mephisto RISC II (ARM2), dalla Sua ROM
vintage-about-turochamp = La macchina di carta di Turing e Champernowne: per principianti

## The time zones' cities, by their IANA names (Europe/Paris: city-europe-paris).
## A language may use its own names for them: Munich, München; Vienna, Vienne, Wien.

city-europe-amsterdam = Amsterdam
city-europe-andorra = Andorra
city-europe-athens = Atene
city-atlantic-azores = Azzorre
city-europe-belgrade = Belgrado
city-europe-berlin = Berlino
city-europe-bratislava = Bratislava
city-europe-brussels = Bruxelles
city-europe-bucharest = Bucarest
city-europe-budapest = Budapest
city-atlantic-canary = Canarie
city-europe-chisinau = Chişinău
city-europe-copenhagen = Copenaghen
city-europe-dublin = Dublino
city-europe-gibraltar = Gibilterra
city-europe-helsinki = Helsinki
city-europe-istanbul = Istanbul
city-europe-kaliningrad = Kaliningrad
city-europe-kyiv = Kiev
city-europe-lisbon = Lisbona
city-europe-ljubljana = Lubiana
city-europe-london = Londra
city-europe-luxembourg = Lussemburgo
city-europe-madrid = Madrid
city-europe-malta = Malta
city-europe-minsk = Minsk
# "Monaco" alone is Munich to many Italians.
city-europe-monaco = Principato di Monaco
city-europe-moscow = Mosca
city-asia-nicosia = Nicosia
city-europe-oslo = Oslo
city-europe-paris = Parigi
city-europe-podgorica = Podgorica
city-europe-prague = Praga
city-atlantic-reykjavik = Reykjavík
city-europe-riga = Riga
city-europe-rome = Roma
city-europe-samara = Samara
city-europe-sarajevo = Sarajevo
city-europe-skopje = Skopje
city-europe-sofia = Sofia
city-europe-stockholm = Stoccolma
city-europe-tallinn = Tallinn
city-europe-tirane = Tirana
city-europe-vienna = Vienna
city-europe-vilnius = Vilnius
city-europe-warsaw = Varsavia
city-europe-zagreb = Zagabria
city-europe-zurich = Zurigo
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
city-america-guatemala = Città del Guatemala
city-america-guayaquil = Guayaquil
city-america-halifax = Halifax
city-america-havana = L'Avana
city-america-jamaica = Giamaica
city-america-la-paz = La Paz
city-america-lima = Lima
city-america-los-angeles = Los Angeles
city-america-mexico-city = Città del Messico
city-america-montevideo = Montevideo
city-america-new-york = New York
city-america-panama = Panama
city-america-phoenix = Phoenix
city-america-puerto-rico = Porto Rico
city-america-regina = Regina
city-america-santiago = Santiago del Cile
city-america-santo-domingo = Santo Domingo
city-america-sao-paulo = San Paolo
city-america-st-johns = St. John's
city-america-tijuana = Tijuana
city-america-toronto = Toronto
city-america-vancouver = Vancouver
city-america-winnipeg = Winnipeg
city-asia-almaty = Almaty
city-asia-amman = Amman
city-asia-baghdad = Baghdad
city-asia-baku = Baku
city-asia-bangkok = Bangkok
city-asia-beirut = Beirut
city-asia-colombo = Colombo
city-asia-dhaka = Dacca
city-asia-dubai = Dubai
city-asia-ho-chi-minh = Città di Ho Chi Minh
city-asia-hong-kong = Hong Kong
city-asia-jakarta = Giacarta
city-asia-jerusalem = Gerusalemme
city-asia-kabul = Kabul
city-asia-karachi = Karachi
city-asia-kathmandu = Kathmandu
city-asia-kolkata = Calcutta
city-asia-kuala-lumpur = Kuala Lumpur
city-asia-manila = Manila
city-asia-novosibirsk = Novosibirsk
city-asia-qatar = Qatar
city-asia-riyadh = Riad
city-asia-seoul = Seul
city-asia-shanghai = Shanghai
city-asia-singapore = Singapore
city-asia-taipei = Taipei
city-asia-tashkent = Tashkent
city-asia-tbilisi = Tbilisi
city-asia-tehran = Teheran
city-asia-tokyo = Tokyo
city-asia-ulaanbaatar = Ulan Bator
city-asia-vladivostok = Vladivostok
city-asia-yangon = Yangon
city-asia-yekaterinburg = Ekaterinburg
city-asia-yerevan = Erevan
city-africa-abidjan = Abidjan
city-africa-accra = Accra
city-australia-adelaide = Adelaide
city-africa-algiers = Algeri
city-pacific-auckland = Auckland
city-australia-brisbane = Brisbane
city-africa-cairo = Il Cairo
city-africa-casablanca = Casablanca
city-africa-dakar = Dakar
city-australia-darwin = Darwin
city-pacific-fiji = Figi
city-australia-hobart = Hobart
city-pacific-honolulu = Honolulu
city-africa-johannesburg = Johannesburg
city-africa-lagos = Lagos
city-indian-mauritius = Mauritius
city-australia-melbourne = Melbourne
city-africa-nairobi = Nairobi
city-pacific-noumea = Nouméa
city-australia-perth = Perth
city-indian-reunion = Riunione
city-australia-sydney = Sydney
city-pacific-tahiti = Tahiti
city-africa-tunis = Tunisi
city-etc-utc = UTC

palette-green = Verde
palette-slate = Ardesia
palette-walnut = Noce

local-player = Giocatore locale
player-locked = Termina l’attività
temporary-guest = Senza salvataggio
player-active = Attivo
player-loading = Caricamento…

share-title = Invio a Lichess
share-ask = Chiedi alla fine
share-always = Sempre
broadcast-sign-in = Consenti trasmissione
broadcast-scope = Accedere di nuovo e consentire la modifica degli studi Lichess?
broadcast-live = Diretta Lichess
broadcast-warning = Chi ha il link può vedere nomi e mosse.
broadcast-start = Trasmetti
broadcast-stop = Interrompi diretta
share-includes = Con nomi e note del tutor
share-enable = Inviare automaticamente le prossime partite?
share-warning = Chi ha il link può leggere i nomi e le note del tutor.
share-confirm = Inviare a Lichess?
share-send = Invia
share-sending = Invio…
share-sent = Partita inviata
share-invalid = Scegli una partita locale conclusa.
share-unavailable = Impossibile leggere la partita.
share-not-saved = Impossibile salvare la scelta di invio.
share-moves = { $n } mosse
vintage-about-cmking05o = ChessMachine DR The King 0.5 (June) (ARM), dalla Sua ROM
vintage-about-cmking05 = ChessMachine DR The King 0.5 (ARM), dalla Sua ROM
vintage-about-cmking10 = ChessMachine DR The King 1.0 (ARM), dalla Sua ROM
vintage-about-cmking20 = ChessMachine DR The King 2.0 (ARM), dalla Sua ROM
vintage-about-cmking220 = ChessMachine DR The King 2.20 (ARM), dalla Sua ROM
vintage-about-cmking254 = ChessMachine DR The King 2.54 (ARM), dalla Sua ROM
vintage-about-cmtking220 = ChessMachine DR The King 2.20 Tasc R30 (ARM), dalla Sua ROM
vintage-about-cmtking223 = ChessMachine DR The King 2.23 Tasc R30 (ARM), dalla Sua ROM
vintage-about-cmtking250 = ChessMachine DR The King 2.50 Tasc R30 (ARM), dalla Sua ROM
vintage-about-cmsrisc103 = ChessMachine DR The King 1.99 Saitek RISC 2500 1.03 (ARM), dalla Sua ROM
vintage-about-cmsrisc104 = ChessMachine DR The King 1.99 Saitek RISC 2500 1.04 (ARM), dalla Sua ROM
vintage-about-cmmontreux = ChessMachine DR The King 2.1 Mephisto Montreux (ARM), dalla Sua ROM
vintage-about-cmmrisc0 = ChessMachine DR Rebel 0.20 Mephisto RISC 1.0 (ARM), dalla Sua ROM
vintage-about-cmmrisc1 = ChessMachine DR Rebel 0.21 Mephisto RISC 1.2 (ARM), dalla Sua ROM
vintage-about-cmmrisc2 = ChessMachine DR Rebel 2.31 Mephisto RISC II (ARM), dalla Sua ROM
vintage-about-cmgideon17 = ChessMachine DR Gideon 1.7 (ARM), dalla Sua ROM
vintage-about-cmgideon21 = ChessMachine DR Gideon 2.1 (ARM), dalla Sua ROM
vintage-about-cmgide21n = ChessMachine DR Gideon 2.1+ (1 MiB) (ARM), dalla Sua ROM
vintage-about-cmgideon30 = ChessMachine DR Gideon 3.0 (ARM), dalla Sua ROM
vintage-about-cmgideon31 = ChessMachine DR Gideon 3.1 Madrid (ARM), dalla Sua ROM
vintage-about-c7010 = Videopac C7010 Chess Module (Z80), dalla Sua ROM
vintage-about-vicsarg2 = VIC-20 Sargon II (6502), dalla Sua ROM
vintage-about-a8chess = Atari 800 Chess (6502), dalla Sua ROM
vintage-about-a8comp = Atari 800 Computer Chess (6502), dalla Sua ROM
vintage-about-schach = Channel F Schach (F8), dalla Sua ROM
vintage-about-zx1k = ZX81 1K ZX Chess (Z80), dalla Sua ROM
vintage-about-zx1ks = ZX81 1K ZX Chess (Sinclair) (Z80), dalla Sua ROM
vintage-about-supchesss = ZX81 Super Chess (Softsync) (Z80), dalla Sua ROM
vintage-about-supchess = ZX81 Super Chess (Z80), dalla Sua ROM
vintage-about-aqchess = Aquarius Chess (Z80), dalla Sua ROM
vintage-about-zxchess1 = ZX81 ZX Chess I (Z80), dalla Sua ROM
vintage-about-zxchess2i = ZX81 ZX Chess II (I.P.S.) (Z80), dalla Sua ROM
vintage-about-zxchess2im = ZX81 ZX Chess II (Improved) (Z80), dalla Sua ROM
vintage-about-zxchess2 = ZX81 ZX Chess II (Z80), dalla Sua ROM
vintage-about-zxchess = ZX81 Chess (Z80), dalla Sua ROM
vintage-about-zxchessmg = ZX81 Chess (Mikro-Gen) (Z80), dalla Sua ROM
vintage-about-zxchessmgo = ZX81 Chess (Orange) (Z80), dalla Sua ROM
vintage-about-zxchesstx = ZX81 Chess (Timex) (Z80), dalla Sua ROM
vintage-about-zxchessty = ZX81 Chess (Typed) (Z80), dalla Sua ROM
vintage-about-spechess = ZX Spectrum Chess (Z80), dalla Sua ROM
vintage-about-m5chess = Sord M5 Masterchess (Z80), dalla Sua ROM
vintage-about-msxchess = MSX Computer Chess (Z80), dalla Sua ROM
vintage-about-segachss = Master System Sega Chess (Z80), dalla Sua ROM
vintage-about-comchess = Atari 2600 Computer Chess (prototype) (6502), dalla Sua ROM
vintage-about-videochs = Atari 2600 Video Chess (6502), dalla Sua ROM
vintage-about-videochse = Atari 2600 Video Chess (PAL) (6502), dalla Sua ROM
vintage-about-videochse1 = Atari 2600 Video Chess (PAL, set 2) (6502), dalla Sua ROM
