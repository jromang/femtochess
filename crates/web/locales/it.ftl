### FemtoChess Web's texts in Italian, one line each. `node tools/web/locales.mjs` makes the
### page's modules from them, with those it takes from the device's own texts (crates/i18n).

## Words used on many views
previous-move = Mossa precedente
next-move = Mossa successiva
toggle-favourite = Aggiungi o rimuovi dai preferiti
test-voice = Prova la voce
starting-position = Posizione iniziale
chessboard = Scacchiera
empty-square = Casella vuota

back = Indietro
next = Avanti
edit = Modifica
delete = Elimina
save = Salva
save-a-copy = Salva una copia
search = Cerca
select = Seleziona
import = Importa
download = Scarica
preview = Anteprima
unavailable = Non disponibile
this-browser = Questo browser
on-device = Sul dispositivo
changes-saved = Salvato
try-again = Riprova
invalid-request = File o richiesta non validi
wins-draws-losses = Vittorie / patte / sconfitte
evaluation-for-white = Valutazione per il Bianco
opening = Apertura
position = Posizione
side = Colore
player = Giocatore
game-over = Partita finita
invalid-position = Posizione non valida
board-busy = Attendi che la scacchiera sia libera
occupancy-only = Sono rilevate solo le case occupate. Controlla pezzi e colori.
physical-board = Scacchiera fisica
board-disconnected = Scacchiera scollegata
keyboard-use = Gioca con la tastiera
keyboard-confirm = Inserire le mosse qui e ignorare le mosse sulla scacchiera?
keyboard-active = Tastiera attiva
keyboard-notation = Mossa · Nf3 o g1f3
keyboard-play = Gioca la mossa
keyboard-return = Torna alla scacchiera
keyboard-handover = La posizione deve corrispondere. Tornare alla scacchiera?
keyboard-mismatch = Disponi i pezzi come sullo schermo e riprova.
keyboard-illegal = Mossa illegale. Usa SAN o coordinate.
calibrate-certabo = Certabo sta riconoscendo i pezzi. Disponili nella posizione iniziale. Se hai donne aggiuntive, mettile in d3 e d6.
show-solution = Mostra soluzione
no-games = Nessuna partita
random = Casuale

## Navigation
confirm-on-device = Conferma sul dispositivo
local-engine = Motore locale
use-engine = Usa
refresh-connections = Aggiorna connessioni

games = Partite
analyse = Analisi
train = Allenamento
vintage = Vintage
duel = Torneo Vintage
duel-guest = Conta solo il tempo di riflessione. Uscendo si perdono i progressi dell’ospite.
duel-points = Punti
duel-openings = Inserisci fino a tre aperture, una per riga in notazione algebrica inglese. Lascia vuoto per giocare dal diagramma. Ogni apertura si ripete a colori invertiti. Il confronto usa la prima riga.
duel-clock = Conta solo il tempo di riflessione. Uscendo si sospende la sfida. I progressi restano in questo browser per questo giocatore.
duel-flag = Tempo scaduto
duel-resigns = Abbandono
duel-limit = Patta al limite di mosse
vintage-failure = Un motore Vintage non ha potuto calcolare una risposta legale. Nessun punto assegnato.
duel-discard = Eliminare il torneo e le partite salvate?
duel-changed = Un’altra scheda ha modificato questo torneo. Riaprilo.
results = Risultati

## Pairing and the connection

connect = Connetti
enter-pin = Inserisci il PIN in Impostazioni › FemtoChess Web.
connected = Connesso
access-ended = La scacchiera non riconosce più questo browser. Associalo di nuovo.
reader-title = Chiavi API di sola lettura
reader-warning = Usa una rete locale fidata. HTTP non è cifrato. Ogni chiave resta valida fino alla revoca o alla disattivazione di FemtoChess Web.
reader-library = Partite salvate (PGN)
reader-progress = Progressi del giocatore
reader-catalogue = Catalogo Vintage
reader-grant = Crea chiave
reader-revoke = Revoca chiave
reader-secret = Copia la chiave nella tua applicazione. Viene mostrata una sola volta.
wrong-pin = PIN errato o scaduto
board-unreachable = La scacchiera non risponde
request-refused = La scacchiera non può farlo adesso
no-answer = La scacchiera è occupata. Riprova.
page-outdated = Questa pagina non corrisponde alla scacchiera. Ricaricala.
online-game = Non durante una partita online
phone-in-use = Un’app del telefono sta usando la scacchiera
interrupted-game = Una partita interrotta attende la tua risposta sul dispositivo
game-changed = Nel frattempo la partita è cambiata. Riprova.
game-paused = Riprendi prima la partita
game-in-progress = Termina prima la partita
not-on-this-device = Questo dispositivo non lo consente
choice-gone = Questa scelta non è più disponibile. Riapri la pagina.
missing-part = Sulla scheda manca un motore, una voce o un libro
transfer-interrupted = Il trasferimento è stato interrotto
no-card = Non c’è una scheda nel dispositivo
card-failed = Impossibile leggere o scrivere la scheda

## The live game

live-game = Partita in corso
phase-waiting = Disponi i pezzi
phase-turn = Tocca a te
phase-thinking = Riflessione
phase-move = Mossa da giocare
pause = Pausa
resume = Riprendi
take-back = Annulla mossa
move-now = Muovi ora
switch-sides = Cambia lato
flip = Ruota
clock = Orologio
scoresheet = Formulario
spectator-link = Link spettatore
invite-player = Invita un giocatore
invite-colour = Colore dell’ospite
invite-scope = Chiunque abbia il link sulla rete locale può giocare con questo colore fino alla fine dell’invito. Condividilo in privato.
invite-link = Link del giocatore
invite-wait = In attesa della scacchiera
invite-stop = Termina invito
invite-confirm = Terminare la partita e disattivare il link del giocatore?
invite-ended = Questo invito è terminato.
broadcast-warning = Chi ha il link vede nomi e mosse. Al termine della diretta la partita rimane su Lichess.
broadcast-delay = Ritardo (secondi)
broadcast-scope = Consenti di modificare gli studi Lichess
broadcast-request = Richiedi diretta
broadcast-starting = Creazione della diretta…
broadcast-failed = Diretta non riuscita. Controlla il dispositivo.
invalid-broadcast = Usa da 3 a 80 caratteri per nome e un ritardo da 0 a 3600 secondi.
club = Pannello del circolo
club-table = Scacchiera
club-project = Proiezione / OBS
club-add = Aggiungi link
club-info = Sola lettura. Un link spettatore per scacchiera. Premi Esc o tocca la proiezione per tornare.
club-invalid = Inserisci un link spettatore locale.
club-duplicate = Scacchiera già presente.
club-limit = Rimuovi una scacchiera per aggiungerne un’altra.
replay = Riproduci
replace-game = Sostituire la partita?

## A new game

opponent = Avversario
level = Livello
module = Modulo
auto = Auto
time-control = Cadenza
tutor = Istruttore
mistakes = Errori
book = Libro
book-choice = Mossa del libro
book-weighted = Estrazione ponderata
book-highest = Peso maggiore
book-minimum = Quota minima
book-moves = Ultima mossa del libro (Bianco e Nero)
book-unlimited = Nessun limite
book-scope = Maia e i computer storici usano le proprie aperture. Se nessuna mossa soddisfa i requisiti, il motore calcola.
off = Disattivato
start = Inizia
duplicate = Duplica
save-on-device = Salva sul dispositivo
profiles = Profili
name-already-used = Nome già usato
invalid-profile-name = Nome profilo non valido (max. 24 caratteri)
profiles-changed = I profili sono cambiati. Riapri Nuova partita.
too-many-profiles = Il dispositivo non può salvare altri profili

## The library of games

collection = Raccolta
tags = Etichette
event = Evento
date = Data
place = Luogo
round = Turno
main-line = Linea principale
files = File
file-not-found = Questo file non è più sulla scheda
file-too-large = Questo file è vuoto o troppo grande
file-exists = La scheda contiene già un file con questo nome
invalid-file-name = La scheda non accetta questo nome di file
invalid-games = Una partita di questo file è illeggibile
choose-a-file = Scegli un file o incolla una partita

## Lichess

destination = Destinazione
lichess-link = Link pubblico a partita, studio o capitolo
lichess-link-invalid = Link Lichess non valido
lichess-private = Privato o non disponibile su Lichess
lichess-too-long = Limite di importazione Lichess superato
lichess-busy = Lichess è occupato. Attendi prima di riprovare.
lichess-unreachable = Lichess non raggiungibile
no-moves = Nessuna mossa
games-only = Solo partite
not-a-repertoire = Repertorio non compatibile. Prova Partite.
chapter = Capitolo

## A replayed game and its analysis

end = Fine
play-from-here = Gioca da qui
move-time = Tempo della mossa
guess-move = Indovina la prossima mossa
guess-notation = Mossa · Nf3 o g1f3
guess-other = Mossa legale. Ne è stata giocata un’altra.
guess-illegal = Mossa illegale in questa posizione.
guess-piece = Mano e cervello · Indica il pezzo
mark-diagram = Annota e condividi
lesson-title = Diagramma condiviso
lesson-share = Condividi diagramma
lesson-stop = Interrompi condivisione
lesson-audience = Chiunque abbia il link per gli spettatori può vedere questa posizione e i suoi segni per due minuti. Condividila di nuovo per aggiornarla.
lesson-shared = Diagramma condiviso.
lesson-stopped = Diagramma rimosso.
mark-example = Casa o freccia · e4 o e2e4
mark-toggle = Aggiungi o rimuovi
analyse-game = Analizza partita
cancel-analysis = Annulla analisi
resume-analysis = Riprendi analisi
analysis-stopped = Analisi interrotta
analysis-complete = Analisi completata
analysing = Analisi in corso…
turning-points = Momenti decisivi
alternative = Alternativa
analysis-too-long = Analisi limitata a 512 semimosse
no-analysis-engine = Il motore di analisi non è sulla scheda
analysis-ended = La scacchiera ha terminato questa analisi
invalid-moves = Queste mosse non si possono rigiocare
add-to-training = Aggiungi all’allenamento

## The position editor

setup = Posiziona pezzi
live = Diretta
copy-fen = Copia FEN
fen-copied = FEN copiata
copy-fen-by-hand = Copia la FEN selezionata.
import-fen-first = Importa prima la FEN.
finish-editing = Seleziona Gioca per terminare.
clear-board = Svuota scacchiera
photo-import = Importa diagramma
photo-local = PNG o JPEG fino a 12 MiB. La foto rimane nel browser.
photo-invalid = Scegli un’immagine PNG o JPEG leggibile.
photo-size = Almeno 96 pixel per lato, fino a 24 megapixel.
photo-frame = Usa l’intera scacchiera o indica i quattro angoli in senso orario iniziando in alto a sinistra
photo-corners = Controlla gli angoli e il loro ordine.
photo-reset = Ripristina angoli
photo-check = Conferma casa
photo-review = Controlla pezzi e orientamento. Imposta il tratto e i diritti di arrocco nell’editor.
photo-edit = Apri editor
en-passant = En passant
guide-placement = Guida al posizionamento
pause-to-set-up = Mettere in pausa la partita per disporre i pezzi?
board-matches = Posizione corretta
explore-variations = Esplora varianti
save-as-puzzle = Salva come problema
analyse-on-device = Analizza sul dispositivo

## Variations

pause-to-explore = Sospendere la partita per esplorare le varianti?
return-to-game = Torna alla partita
arrows = Frecce
clear-arrows = Cancella frecce
no-analysis-available = Analisi non disponibile
variation-limit-reached = Limite di varianti raggiunto
compare-moves = Confronta mosse
compare-engines = Confronta motori
engine-sharing = Scegli i computer associati che riceveranno la posizione e le mosse. Analizzano a turno.
engine-pair = Associa un altro computer nelle impostazioni del dispositivo per confrontare i motori.
engine-arrow = Mostra questa variante sulla scacchiera
engine-queued = In coda
maia-elo = Elo di Maia
played-games = Partite giocate
all-ratings = Tutti i punteggi
same-elo-band = Stessa fascia Elo
move = Mossa
played = Giocata
outside-the-selection = Fuori selezione

## The player's own openings

my-games = Le mie partite
personal-opening-explorer = Le mie aperture
opening-tree = Albero delle aperture
first-departure = Prima deviazione
small-sample = Campione ridotto
top-eight-moves = Le otto mosse più giocate
index-limit-reached = Limite indice raggiunto
skipped = Saltate
leave-exploration = Uscire dall’esplorazione e riprendere la partita?
search-by-player = Cerca per giocatore

## The repertoire editor

new-repertoire = Nuovo repertorio
edit-repertoire = Modifica repertorio
add-a-branch = Gioca una mossa per aggiungere una variante
make-main-line = Rendi linea principale
missing-replies = Risposte mancanti
comment = Commento
discard-changes = Scartare le modifiche?
update-repertoire = Aggiornare questo repertorio?
delete-moves = Eliminare la mossa e i suoi seguiti?
start-on-board = Iniziare sulla scacchiera?
follow-the-board = Segui lo schermo della scacchiera
repertoire-changed = Aggiornamento non riuscito. Ricarica o salva una copia.
unsupported-start = Posizione iniziale non supportata
repertoire-too-long = Repertorio troppo lungo
invalid-comment = Commento non valido
play-a-move-first = Gioca prima una mossa
duplicate-variation = Variante duplicata

## Training

new-player = Nuovo giocatore
to-review = Da ripassare
solved = Risolti
correct = Corretto
repeat-missed = Ripeti gli errori
training-empty = Importa una partita con note del tutor o aggiungi momenti decisivi da una partita analizzata.
no-exercises = Nessun esercizio
exercise-limit-reached = Limite esercizi raggiunto
player-limit-reached = Limite giocatori raggiunto
could-not-save-progress = Impossibile salvare i progressi
on-screen = Sullo schermo
check-move = Verifica mossa
play-then-check = Gioca la mossa e verificala.
reply = Risposta
restore-board = Ripristina la posizione prima di riprendere la partita.

## Puzzles

puzzles = Esercizi
puzzle-collections = Raccolte di problemi
my-puzzles = I miei problemi
teacher-import = Carica la ROM di Novag Chess Teacher
teacher-not-found = Il file selezionato non contiene la ROM di Chess Teacher.
teacher-invalid = Impossibile leggere gli esercizi di Chess Teacher.
new-puzzle = Nuovo problema
goal = Obiettivo
find-the-move = Trova la mossa
win = Vincere
defend = Difendere
endgames = Finali
solution = Soluzione
solution-help = Inserisci le mosse di entrambi i colori e termina con la tua. Massimo 21 semimosse.
invalid-solution = Soluzione non valida
already-in-collection = Già nella raccolta
delete-puzzle = Eliminare il problema?
start-session = Inizia sessione
resume-session = Riprendi sessione
replace-session = Sostituire la sessione salvata?
discard = Scarta
discard-session = Abbandonare la sessione?
session-length = Numero di problemi
scheduled-start = Inizio previsto
schedule = Pianifica
choose-future-time = Scegli un orario futuro

## Results

rated-games = Partite valutate
rating = Punteggio
provisional = Provvisorio
failed = Falliti
streak = Serie
unknown-date = Data sconosciuta
assistance = Aiuti
assisted = Con aiuto
unassisted = Senza aiuto
unknown = Sconosciuto
engine = Motore
unfinished = Incompiute
errors-per-game = Errori segnalati per partita
annotated-games = Partite annotate

## The vintage collection
loading-programs = Caricamento dei computer scacchistici…
processor = Processore
rom-builtin = Integrato
rom-complete = ROM complete
rom-incomplete = ROM incomplete o danneggiate
rom-missing = ROM mancanti

installed = Installati
verify-item = Verifica
item-unchecked = Non verificato
item-verified = Verificato
item-repair = Riparazione inclusa nell’aggiornamento proposto
item-unreadable = Impossibile leggere il file
favourites = Preferiti
share-cid = Inviare CID e percorso a gateway.pinata.cloud?
rom-link-help = Per verificare il CID o usare WebTorrent usa il programma HTTPS e importa qui lo ZIP delle ROM.
rom-link-invalid = Inserisci un link HTTPS o un indirizzo IPFS
rom-direct = Importa il link sul dispositivo
rom-direct-confirm = Scaricare questo archivio HTTPS sulla scheda SD e installare tutti i set completi? I set esistenti vengono conservati.
download-failed = Impossibile scaricare questo file

## Settings and updates

sound = Suono
speech-phone = Su questo telefono
speech-enable = Annuncia le mosse
speech-loading = Caricamento della voce…
speech-card = Usa la voce della scheda SD
speech-index = L’indice della voce è incompleto o non valido. Controlla il pacchetto vocale sulla scheda SD.
speech-card-failed = Impossibile riprodurre la voce della scheda SD. Deseleziona l’opzione per usare una voce locale.
speech-volume = Volume
speech-preview = Ascolta un esempio
speech-handover = Annuncia le mosse solo su questo telefono
speech-local = La voce è locale a questa scheda. Tieni visibile la pagina dopo la prova. I segnali acustici restano sulla scacchiera, che riprende gli annunci entro cinque secondi se cade la connessione.
speech-handover-failed = Impossibile trasferire gli annunci. La scacchiera mantiene la sua voce.
speech-unavailable = Nessuna voce italiana locale. Usa l’audio della scacchiera.
speech-failed = Riproduzione non riuscita. Riattiva gli annunci o usa l’audio della scacchiera.
say-short = arrocco corto
say-long = arrocco lungo
say-takes = prende
say-mate = scacco matto
say-check = scacco
essential = Essenziale
diagnostics = Diagnostica
open-on-device = Apri sul dispositivo
confirm-restart = Conferma il riavvio sul dispositivo.
update-refused = Controlla la selezione attuale e riprova.

## Backup

backup = Backup
backup-contents = Partite, repertori, profili, etichette e modifiche alle intestazioni.
include-in-zip = Includi nello ZIP
device-settings-and-progress = Impostazioni e progressi
personal-roms = ROM personali
optional-files = Seleziona i file opzionali a partita ferma.
zip-is-private = Mantieni privato lo ZIP non cifrato. Usa una rete fidata.
download-zip = Scarica ZIP
restore = Ripristina
restored = Ripristinati
not-restored = Non ripristinati
new-files = Nuovi file
identical = Identici
conflicts = Conflitti
contents = Contenuto
restore-keeps = I file e le modifiche locali esistenti vengono conservati.
invalid-backup = Questo ZIP non è un backup di FemtoChess
invalid-record = Queste impostazioni o questi risultati sono illeggibili
invalid-rom = Questi chip non sono quelli di questa ROM

player-locked = Termina l’attività
temporary-guest = Senza salvataggio
player-active = Attivo
player-loading = Caricamento…
local-players = Giocatori locali
rename-player = Rinomina
select-player = Scegli un giocatore qui o sul dispositivo.
guest-temporary = Le partite e i progressi dell’ospite non vengono salvati.
player-changed = Il giocatore attivo è cambiato. Riprova.
invalid-player-name = Scegli un altro nome di massimo 32 caratteri.
visitor-no-library = L’ospite temporaneo non ha una raccolta salvata.
player-failed = Impossibile caricare o salvare il giocatore.
