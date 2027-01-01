### FemtoChess's texts in French.
###
### Register: "vous". Typography: a no-break space (U+00A0) before ":", ";", "!", "?" and "%",
### inside « guillemets », and between a number and its unit ("30 s", "3,6 MHz").
### Terms: partie, coup, pendule, cadence, livre d'ouvertures, nulle, mat, pat, échec, abandon,
### roque, prise en passant, promotion; Roi, Dame, Tour, Fou, Cavalier, Pion (lower case inside a
### sentence); the sides are "les Blancs" and "les Noirs"; "to move" is "trait". "Hint" is "Indice",
### "Settings" "Réglages", "Undo" (a move taken back) "Reprendre", "Resume" "Continuer", "Vintage"
### "Rétro", "board" (the device on its chessboard) "échiquier". Lichess: Amicale, Classée, Rapide,
### Classique, IA Lichess, Défi. Days and months in lower case, as French writes them.
### The vintage programs: "X's program for the Y" is "Programme de X pour le Y", "from your ROM"
### "depuis votre ROM", a ROM "set" a "jeu de ROM", a "dump" stays "dump"; the machines are
### masculine ("le Novag Super Expert"), as "un ordinateur d'échecs".

## Startup

boot-tables = Lecture des tables de finales
boot-engine = Démarrage du moteur
boot-openings = Chargement des ouvertures
boot-roms = Vérification des ROM

## Words used on many screens

you = Vous
white = Blancs
black = Noirs
random = Au hasard
start = Jouer
cancel = Annuler
panel-open = Panneau machine
panel-local = Commande locale
panel-web = Commande Web
panel-guided = Jeu guidé
panel-confirm = Réinitialiser la copie ?
panel-more = Autres touches
panel-yes = Confirmer
panel-reset = Réinitialiser
panel-starting = Démarrage…
panel-failed = Panneau indisponible
key-info = Info
key-level = Niveau
key-sound = Son
key-go = Go
key-back = Retour
key-forward = Avancer
key-restore = Restaurer
key-colour = Couleur
key-verify = Vérifier
key-easy = Facile
key-mate = Mat
key-referee = Arbitre
key-sound-info = Info / Son
key-display = Affichage
key-left = −
key-right = +
key-yes = Oui
key-no = Non
key-best = Meilleur
key-priority = Priorité
key-duo = Duo
key-book = Livre
key-moves = Coups
key-list = Liste
key-board = Échiquier
pair-tab = Duo
pair-game = Deux joueurs
pair-detail = Jouez les deux couleurs sur l’échiquier.
cast-off = Diffusion
cast-on = Direct activé
rom-import = Import des ROM
rom-fetch = Téléchargement sur la carte SD
rom-install = Installation des programmes
rom-cancelled = Import annulé
rom-invalid = Aucun lot complet valide
rom-large = Limites de l’archive dépassées
rom-failed = Téléchargement interrompu
rom-finished = Import terminé
rom-existing = déjà présents
rom-hide = Réduire
close = Fermer
undo = Reprise
set-up = Position
try-again = Réessayer
new-game = Nouvelle partie
accept = Accepter
decline = Refuser
forget = Oublier
never = Jamais
setting-chosen = { $name } : { $value }
level = Niveau { $level }

## Home

home = Accueil
play-card = Jouer
or-set-up = ou placez les pièces
analyse = Analyser
online = En ligne
puzzles = Problèmes
openings = Ouvertures
openings-detail = À apprendre
settings-tile = Réglages
settings-detail = Wi-Fi, voix…
# Short for a tile of Home: "Gaia absent de la carte" would be cut off.
no-gaia = Pas de Gaia

## The recorded games of the card, replayed on the screen and on the board

games-title = Parties
games-detail = À rejouer
games-played = Jouées ici
games-files = Fichiers PGN
several-games = Plusieurs parties
unreadable-game = Illisible
more-games = Afficher la suite
no-games-played = Aucune partie enregistrée sur la carte pour l'instant.
no-games-files = Copiez des fichiers PGN dans le dossier « games » de la carte pour les retrouver ici.
replay = Rejouer
replay-cut = La suite de la partie est illisible.
replay-set-up = Placez cette position
replay-set-up-note = La relecture commence dès que les pièces sont en place.
replay-play = Jouez ce coup
replay-end = Fin de la partie
take-over = Continuer la partie d'ici
game-date =
    { $day ->
        [1] 1er
       *[other] { $day }
    } { $month } { $year }

## The puzzles (Lichess's, from the card)

puzzles-missing = À installer
puzzle-theme = Thème
puzzle-any = Un peu de tout
puzzle-any-about = Tous les thèmes mélangés
puzzle-mates = Mats
puzzle-tactics = Tactique
puzzle-stages = Phases de la partie
puzzle-level = Niveau
puzzle-easier = Plus facile
puzzle-mine = Mon niveau
puzzle-harder = Plus dur
puzzle-pieces = Pièces sur l'échiquier
puzzle-pieces-any = Sans limite
puzzle-pieces-few = 10 au plus
puzzle-none = Aucun sur la carte : changez le thème, le niveau ou les pièces.
puzzle-set-up = Placez le problème
puzzle-another = Un autre
puzzle-white-played = Coup blanc
puzzle-black-played = Coup noir
puzzle-find = Trouvez le meilleur coup et jouez-le sur l'échiquier.
puzzle-look = Regardez cette pièce.
puzzle-solution = Solution
puzzle-wrong = Pas ce coup
puzzle-wrong-text = Reprenez-le et cherchez encore.
puzzle-right = Bravo ! La réponse
puzzle-solved = Résolu
puzzle-over = Terminé
puzzle-rated = Cote { $rating }
puzzle-streak = { $count } de suite
puzzle-next = Suivant
theme-mate-in-1 = Mat en 1
theme-mate-in-1-about = Un coup suffit
theme-mate-in-2 = Mat en 2
theme-mate-in-2-about = Deux coups, quoi qu'il arrive
theme-mate-in-3 = Mat en 3
theme-mate-in-3-about = Trois coups, quoi qu'il arrive
theme-mate-in-4 = Mat en 4
theme-mate-in-4-about = Quatre coups à prévoir
theme-mate-in-5 = Mat en 5 ou plus
theme-mate-in-5-about = Un long mat forcé
theme-back-rank-mate = Mat du couloir
theme-back-rank-mate-about = Le roi enfermé sur sa rangée
theme-smothered-mate = Mat à l'étouffée
theme-smothered-mate-about = Un cavalier mate un roi enfermé
theme-fork = Fourchette
theme-fork-about = Une pièce en attaque deux
theme-pin = Clouage
theme-pin-about = Une pièce qui ne peut bouger
theme-skewer = Enfilade
theme-skewer-about = La meilleure pièce est devant
theme-discovered-attack = Attaque à la découverte
theme-discovered-attack-about = Une pièce s'écarte pour l'autre
theme-double-check = Échec double
theme-double-check-about = Deux pièces donnent échec
theme-deflection = Déviation
theme-deflection-about = Éloignez un défenseur
theme-attraction = Attraction
theme-attraction-about = Attirez une pièce sur une case
theme-sacrifice = Sacrifice
theme-sacrifice-about = Donnez pour gagner davantage
theme-hanging-piece = Pièce en prise
theme-hanging-piece-about = Une pièce sans défense
theme-trapped-piece = Pièce enfermée
theme-trapped-piece-about = Une pièce sans issue
theme-capturing-defender = Défenseur éliminé
theme-capturing-defender-about = Prenez ce qui protège la cible
theme-clearance = Dégagement
theme-clearance-about = Libérez une case ou une ligne
theme-intermezzo = Coup intermédiaire
theme-intermezzo-about = Un coup plus fort d'abord
theme-x-ray-attack = Attaque aux rayons X
theme-x-ray-attack-about = Attaquez à travers une pièce
theme-advanced-pawn = Pion avancé
theme-advanced-pawn-about = Un pion proche de la promotion
theme-promotion = Promotion
theme-promotion-about = Un pion devient une pièce
theme-kingside-attack = Attaque à l'aile roi
theme-kingside-attack-about = Contre le roi roqué
theme-quiet-move = Coup tranquille
theme-quiet-move-about = Ni échec ni prise, mais décisif
theme-defensive-move = Coup défensif
theme-defensive-move-about = Le coup qui tient
theme-zugzwang = Zugzwang
theme-zugzwang-about = Tout coup aggrave la position
theme-opening = Ouverture
theme-opening-about = Les premiers coups
theme-middlegame = Milieu de partie
theme-middlegame-about = Avec les dames et les pièces
theme-endgame = Finale
theme-endgame-about = Avec peu de pièces
theme-pawn-endgame = Finale de pions
theme-pawn-endgame-about = Rois et pions seulement
theme-knight-endgame = Finale de cavaliers
theme-knight-endgame-about = Cavaliers et pions
theme-bishop-endgame = Finale de fous
theme-bishop-endgame-about = Fous et pions
theme-rook-endgame = Finale de tours
theme-rook-endgame-about = Tours et pions
theme-queen-endgame = Finale de dames
theme-queen-endgame-about = Dames et pions

## The openings: a repertoire trained on the board, line by line

repertoire = Répertoire
repertoire-known =
    { $count ->
        [one] { $known } ligne sur { $count }
       *[other] { $known } lignes sur { $count }
    }
repertoire-new = Nouveau
repertoire-books = Livres
repertoire-no-files = Copiez des fichiers PGN dans le dossier « repertoires » de la carte, ou choisissez un livre d'ouvertures.
repertoire-no-line = Aucun coup pour ce côté.
repertoire-unreadable = Illisible : choisissez-en un autre.
opening-side = Vous jouez
opening-moves = Vos coups
opening-from-memory = De mémoire
opening-show = Montrer
opening-set-up = Placez les pièces
opening-next-set-up = Ligne suivante
opening-from-start = La ligne commence au premier coup.
opening-back-reply = Retour au coup { $number } : une autre réponse.
opening-back-move = Retour au coup { $number } : un autre de vos coups.
opening-your-move = À vous de jouer
opening-other = Pas celui-ci cette fois : un autre coup.
opening-wrong = Hors du répertoire
opening-leave = Quitter la ligne
opening-done = Ligne terminée
opening-missed =
    { $count ->
        [one] { $count } manqué
       *[other] { $count } manqués
    }
opening-again = Cette ligne reviendra.
opening-play-on = Continuer
opening-next = Ligne suivante

## The set-up screen (no game in progress), and a game a power cut interrupted

set-up-title = Placez les pièces
set-up-hint =
    Position initiale : vous jouez les Blancs.
    Position inversée : vous jouez les Noirs.
board-disconnected = Échiquier déconnecté
board-lost-set-up =
    Échiquier déconnecté.
    Branchez-le pour jouer.
interrupted-title = Partie interrompue
interrupted-hint = Placez ces pièces pour continuer, ou :
resume = Continuer
interrupted-detail =
    Coup { $move } · vous jouez les { $side ->
        [white] Blancs
       *[black] Noirs
    }
set-up-a-position-button = Configurer une position

## New game

# "Nouvelle partie" (240 px) does not fit the title's room (about 190 px).
new-game-title = Partie
human-like = Humain
strong = Fort
vintage = Rétro
elo = Elo
you-rated = vous { $elo }
gaia-about = Le moteur de Jean-François Romang et David Rabel, à pleine puissance
rom-missing = ROM absente de la carte : ajoutez la vôtre avec l'installateur de FemtoChess
vintage-module = Module · { $name }
vintage-no-module = Sans module
vintage-level = Niveau { $level } · { $pace }
vintage-pace-seconds-a-move = { $seconds } s par coup
vintage-pace-minutes-a-move = { $minutes } min par coup
vintage-pace-minutes-a-game = { $minutes } min par partie
vintage-pace-moves-in-hours =
    { $moves ->
        [one] { $moves } coup
       *[other] { $moves } coups
    } en { $hours } h
vintage-pace-moves-in-minutes =
    { $moves ->
        [one] { $moves } coup
       *[other] { $moves } coups
    } en { $minutes } min

## The clock screen

clock = Pendule
per-move = Par coup
depth = Profondeur
nodes = Nœuds
a-move = par coup
depth-unit = prof.
nodes-unit = nœuds
clock-mode-game = Partie
clock-mode-tournament = Tournoi
clock-mode-move = Coup
clock-mode-depth = Prof.
clock-mode-nodes = Nœuds
cadence-depth = profondeur { $depth }
cadence-nodes = { $nodes } nœuds

## The player's own time controls

custom = Autre
custom-clock = Votre cadence
field-minutes = Minutes
field-increment = Incrément
field-moves = Coups
field-then = Puis
unit-minutes = min
unit-seconds = s
custom-exactly = Exactement
custom-on-average = En moyenne
custom-game = { $minutes } min chacun, puis { $increment } s de plus par coup
custom-sudden = { $minutes } min chacun pour toute la partie
custom-tournament = { $moves } coups en { $minutes } min, puis { $then } min
custom-tournament-increment = { $moves } coups en { $minutes } min, puis { $then } min, et { $increment } s de plus par coup
custom-exact = { $seconds } s par coup, jamais plus
custom-average = Environ { $seconds } s par coup : plus si c'est difficile, moins si c'est facile
custom-depth = L'adversaire calcule { $depth } demi-coups à l'avance, sans pendule
custom-nodes = L'adversaire examine { $nodes } positions par coup, sans pendule
custom-use = Choisir { $clock }

## The vintage machines' picker

recent = Récents
strength = Force
maker = Fabricant
near = vers
by-year = par année
other-makers = Autres
not-affiliated = Les noms et les marques appartiennent à leurs propriétaires ; FemtoChess n'a aucun lien avec eux.
no-recent = Les machines choisies apparaissent ici ; avec une étoile, une machine y reste.
recommended = recommandé
on-card = { $count } sur la carte
maker-programs =
    { $count ->
        [one] { $count } programme
       *[other] { $count } programmes
    }
maker-programs-on-card =
    { $count ->
        [0] aucun sur la carte
       *[other] { $count } sur la carte
    }
not-on-card = Pas sur la carte · { $count }

## The set-up screen: the link to the e-board

link-waiting-on-device = En attente de l'échiquier sur le port USB-A…
link-waiting-on-device-or-bluetooth = En attente de l'échiquier sur le port USB-A ou en Bluetooth…
link-waiting-on = En attente de l'échiquier sur { $port }…
link-connected = Échiquier : { $name }
link-lost = Échiquier déconnecté : { $why }
link-unplugged = Échiquier déconnecté
link-unanswered = L'échiquier ne répond pas encore
link-not-supported = Cet échiquier n'est pas encore pris en charge

## The game

to-move = au trait
you-play-white = Vous jouez les Blancs
you-play-black = Vous jouez les Noirs
you-played = Vous avez joué · coup { $move }
played = { $who } a joué · coup { $move }
thinking = { $who } réfléchit…
engine-lost = { $who } ne répond pas…
engine-taking-up = { $who } revoit la partie…
engine-other-game = { $who } ne peut pas continuer
note-taken-back =
    { $count ->
        [one] Un coup repris
       *[other] { $count } coups repris
    }
note-other-move-accepted = Votre coup pour le moteur est gardé
note-board-fixed = Échiquier corrigé
note-board-back = Échiquier reconnecté
note-game-resumed = Partie reprise
board-lost = Échiquier déconnecté : temps arrêté
board-lost-online = Échiquier déconnecté : le temps file
game-end-checkmate = Mat
game-end-stalemate = Pat
game-end-insufficient-material = Matériel insuffisant
game-end-timeout = Temps écoulé
game-end-resignation = Abandon
# The opponent left an online game: "Forfait · vous gagnez".
game-end-abandoned = Forfait
game-end-draw = Nulle
game-end-aborted = Partie annulée
outcome-draw = nulle
outcome-you-win = vous gagnez
outcome-you-lose = vous perdez
plays = { $who } joue
clocks-paused = Pendules arrêtées
undo-my-move = Reprendre mon coup
fix-the-board = Corrigez l'échiquier
put = Posez
# "Videz" "e4": empty the square.
clear = Videz
fix-the-board-hint = Ou remettez une position antérieure de la partie pour reprendre des coups.

## The engine's move said in words: "Knight f6", "d takes e5", "Castles kingside"

piece-pawn = Pion
piece-knight = Cavalier
piece-bishop = Fou
piece-rook = Tour
piece-queen = Dame
piece-king = Roi
spoken-castles-kingside = Petit roque
spoken-castles-queenside = Grand roque
spoken-pawn-takes = { $file } prend { $square }
spoken-piece-takes = { $piece } prend { $square }
spoken-piece-moves = { $piece } { $square }
spoken-promotes =
    , promotion en { $piece ->
        [queen] dame
        [rook] tour
        [bishop] fou
       *[knight] cavalier
    }
spoken-check = , échec
spoken-checkmate = , échec et mat

## Position setup

set-up-position = Configurer une position
to-move-label = Trait
castling = Roque
flip = Tourner l'échiquier
setup-hint = Placez les pièces sur l'échiquier.
position-empty-board = L'échiquier est vide
position-missing-king = Il manque un roi
position-too-many-kings = Trop de rois
position-pawns-on-backrank = Un pion est sur la 1re ou 8e rangée
position-opposite-check = Le camp sans le trait est en échec
position-impossible-check = Cet échec est impossible
position-too-much-material = Trop de pièces
position-illegal = Cette position est illégale

## The game's other actions

move-now = Jouez !
switch-sides = Changer de camp
takes-white = { $who } prend les Blancs
takes-black = { $who } prend les Noirs
switch-back = Annuler le changement
now-white = Vous avez les Blancs
now-black = Vous avez les Noirs
set-up-detail = D'après les pièces posées
sides-switched-white = Le joueur prend les Blancs à partir d'ici.
sides-switched-black = Le joueur prend les Noirs à partir d'ici.

## A phone app on the board

phone-app = Appli mobile
phone-app-connected = Connectée
app-asks = L'appli demande
phone-hint = Jouez sur l'échiquier : l'appli suit.
phone-lights = Les LED de l'échiquier, affichées ici.

## Gaia watching, and the hint

hint = Indice
hint-move = Indice : { $move }
analysis = Analyse
play = Jouer
mode = Mode
best-move = Meilleur coup de Gaia
white-to-move = Trait aux Blancs
black-to-move = Trait aux Noirs
# Abbreviated: the analysis screen's header has little room beside the evaluation.
depth-value = prof. { $depth }
thinking-short = réfléchit…
lichess-cloud = Cloud Lichess
players = Joueurs
games =
    { $count ->
        [one] { $count } partie
        [many] { $count } de parties
       *[other] { $count } parties
    }
percent = { $percent } %

## Lichess

signed-in = Connecté
signed-in-as = Connecté en tant que { $user }
scan = Scannez avec votre téléphone
scan-hint = Puis touchez Autoriser sur Lichess. Même Wi-Fi que l'échiquier.
checking = Connexion à Lichess…
not-signed-in = Non connecté
sign-in = Se connecter
sign-out = Se déconnecter
cannot-sign-in = Connexion impossible
ready-online = Cet échiquier peut jouer sur Lichess.
or-open = PC : { $address }
lichess-denied = L'accès a été refusé sur Lichess.
lichess-no-network = L'échiquier n'est connecté à aucun réseau.
lichess-unreachable = Lichess est injoignable.
lichess-limited = Trop de requêtes à Lichess. Réessayez dans { $minutes } min.
lichess-unexpected = Réponse inattendue de Lichess.
lichess-expired = La connexion n'est plus valable.
lichess-no-page = La page de connexion n'a pas pu s'ouvrir : { $detail }
lichess-not-kept = La connexion n'a pas pu être gardée : { $detail }
lichess-refused = Lichess : { $detail }
lichess-ai = IA Lichess
lichess-ai-level = IA Lichess niveau { $level }
ai-level = IA niveau { $level }
casual = Amicale
rated = Classée
no-engine-help = Aucune aide des moteurs quand vous jouez en ligne.
looking = Recherche d'un adversaire
starting = Lancement de la partie
anonymous = Anonyme
offer-draw = Proposer nulle
accept-draw = Accepter nulle
draw-offered = Votre adversaire propose nulle
opponent-gone = Votre adversaire a quitté la partie
resign = Abandonner
confirm-resign = Abandonner ?
confirm-resign-hint = Touchez encore pour abandonner
abort = Annuler
# Short: it shares the bar with "Proposer nulle" and "Abandonner"; the line above says what it claims.
claim-victory = Réclamer
claim-hint = Adversaire parti : réclamez la victoire
reconnecting = Connexion perdue, reconnexion…
challenge = Défi
random-colours = Couleurs au hasard
your-clock = Votre pendule : { $clock }
speed-ultra-bullet = UltraBullet
speed-bullet = Bullet
speed-blitz = Blitz
speed-rapid = Rapide
speed-classical = Classique

## Settings

playing-profiles = Profils de jeu
playing-profile = Profil
profile-save = Créer un profil
profile-missing = Indisponible
profile-failed = Échec de l’écriture sur la carte
profile-edit = Modifier les réglages
profile-rename = Renommer
profile-copy = Dupliquer
profile-use = Utiliser ce profil
profile-keep = Enregistrer
profile-engine = Adversaire
profile-module = Module
profile-auto = Automatique
profile-colour = Couleur
profile-taken = Nom déjà utilisé
profile-space = Espace
profile-erase = Effacer
profile-letters = ABC
profile-digits = 123
profile-shift = Maj
settings = Réglages
maias-time = Temps de réflexion de Maia
human-time = Comme un humain, selon la pendule
instant = Immédiat
vintage-time = Machines rétro
vintage-live = Allumées, pensent sur votre temps
vintage-real = Temps réel, en pause sur votre temps
vintage-fast = Le plus vite possible
your-rating = Votre classement
rating-lichess =
    Lichess { $pool ->
        [bullet] Bullet
        [blitz] Blitz
        [classical] Classique
       *[rapid] Rapide
    } { $elo }
rating-maia = Niveau de Maia
rating-from-lichess =
    Votre classement Lichess { $pool ->
        [bullet] Bullet
        [blitz] Blitz
        [classical] Classique
       *[rapid] Rapide
    }
rating-settling =
    { $games ->
        [one] 1 partie
       *[other] { $games } parties
    } · encore incertain
rating-games = D'après vos parties : { $games }
rating-beside = D'après vos parties : { $elo }
rating-set = Fixé à la main
rating-none = Après une partie contre Maia
rating-start-over = Effacer
rating-sure = Sûr ?
rating-from = D'où il vient
rating-automatic = Automatique
rating-by-hand = À la main
maia-as-set = Fixe
maia-follows = Me suit
your-level = votre Elo
result-won = gagnée
result-drawn = nulle
result-lost = perdue
not-counted =
    Non comptée : { $why ->
        [guest] invité
        [hint] indice
        [takeback] coup repris
        [sides] autre camp
        [now] coup forcé
        [position] position
       *[short] trop courte
    }
guest = Invité
guest-plays = Un invité joue
guest-detail = Non comptée pour vous
who-played = Qui a joué cette partie ?
who-played-detail = Celle d'un invité ne compte pas
who-me = Moi
who-guest = Un invité
kept-unused = { $choice } · { $why }

## Settings › Language

language = Langue
language-in-use = Utilisée
language-name-en = Anglais
language-name-fr = Français
language-name-de = Allemand
language-name-nl = Néerlandais
language-name-es = Espagnol
language-name-it = Italien

## Settings › Mode (PicoChess's modes)

mode-normal = Normal
mode-pgn-replay = Relecture PGN
mode-analysis = Analyse
mode-kibitz = Kibitz
mode-observe = Observer
mode-ponder = Ponder
mode-training = Entraînement
mode-remote = À distance
mode-brain = Brain
mode-unavailable = { $mode } : pas encore disponible
mode-needs-gaia = { $mode } : nécessite Gaia sur la carte

## Settings › Tutor, the tutor's screen, its news and its comments in the saved game

tutor = Tuteur
tutor-level-off = Désactivé
tutor-level-mistakes = Vos erreurs
tutor-level-players = Erreurs et joueurs
tutor-about-off = Rien de dit, rien d'écrit
tutor-about-mistakes = ? et ?? arrêtent la partie
tutor-about-players = Et ce que jouent ceux de votre niveau
tutor-in-use = Utilisé
tutor-row-no-gaia = nécessite Gaia
tutor-row-no-room = mémoire insuffisante
tutor-row-tree-only = ouvertures seules
tutor-notice-no-gaia = Tuteur : aucun verdict sans Gaia
tutor-notice-no-room = Tuteur : mémoire insuffisante
tutor-notice-tree-only = Tuteur : joueurs dans les ouvertures
tutor-blunder = Gaffe
tutor-mistake = Erreur
tutor-dubious = Coup douteux
tutor-allows-mate = permet le mat
tutor-misses-mate = manque un mat
tutor-loses-queen = perd la dame
tutor-loses-rook = perd une tour
tutor-loses-exchange = perd la qualité
tutor-loses-piece = perd une pièce
tutor-loses-pawn = perd un pion
tutor-loses-advantage = laisse filer votre avantage
tutor-better-move = il y avait mieux
tutor-threat = Menace { $move }
tutor-better = Mieux : { $move }
tutor-players-share = { $percent } des joueurs de { $rating } le jouent
tutor-take-back = Reprendre
tutor-keep = Garder
tutor-pgn-better = Mieux : { $move } ({ $eval })

## Settings › Sound and voice

sound-and-voice = Sons et voix
sounds = Sons
sounds-off = Désactivés
voice-off = Aucune
voice = Voix
voice-in-use = Utilisée
no-voices = Aucune de cette langue sur la carte
moves-said = Coups annoncés
essential = Essentiels
all = Tous
man = Homme
woman = Femme
opponents = Adversaire
both-sides = Les deux
try-voice = Essayer
no-voice = pas de voix

## Settings › Opening book

opening-book = Livre d'ouvertures
no-book = Aucun livre
not-for-maia = non utilisé par Maia
no-books-on-card = Aucun sur la carte

## Settings › Computer engine

computer-engine = Moteur sur ordinateur
board-only = Cet échiquier seulement
in-use = Utilisé
in-use-not-found = Utilisé · introuvable pour l'instant
paired = Associé
tap-to-pair = Touchez pour associer
tap-to-pair-again = Touchez pour réassocier
pairing = Association…
search-again = Rechercher à nouveau
no-computer = Lancez femtochess-bridge sur un PC
pairing-code = Code { $code }
accept-on = Acceptez sur { $computer }
tap-to-cancel = Touchez pour annuler
not-paired = Non associé : { $why }
pairing-cancelled = annulé
pairing-not-in-time = pas accepté à temps
pairing-refused = refusé sur l'ordinateur
pairing-busy = l'ordinateur est occupé
pairing-not-found = absent du réseau
pairing-no-answer = pas de réponse
pairing-not-a-bridge = réponse inconnue
pairing-old-bridge = mettez à jour femtochess-bridge
pairing-old-board = mettez FemtoChess à jour
pairing-not-kept = enregistrement impossible

## Settings › Wi-Fi

wifi = Wi-Fi
checking-wifi = Recherche de votre réseau…
not-set-up = Non configuré
no-network-in-range = Aucun réseau à portée
setting-up = Configuration…
on-it = connecté
connecting = Connexion…
offline = Hors ligne
wifi-connected = Connecté
none-in-range = Aucun de vos réseaux n'est à portée.
wifi-why = Configurez le Wi-Fi avec votre téléphone, pour jouer sur Lichess sans lui.
set-up-a-network = Configurer un réseau
another-network = Autre réseau
scan-wifi-hint = Il rejoint le réseau de l'échiquier, puis une page s'ouvre pour choisir le vôtre.
on-your-phone = Sur votre téléphone
choose-on-phone = Choisissez votre réseau sur la page et tapez son mot de passe.
try-again-on-phone = Réessayez sur votre téléphone.
wrong-password = mot de passe incorrect
not-in-range = hors de portée
no-address = aucune adresse reçue du réseau
wifi-failed = { $ssid } : { $why }
connecting-to = Connexion à « { $ssid } »…
could-not-join = Impossible de rejoindre « { $ssid } » : { $why }.
# "clé" (the Wi-Fi key), shorter than "mot de passe", for the narrow column beside the QR code.
own-network = { $network } · clé { $password }
page-address = Pas de page ? Ouvrez { $address }

## Settings › FemtoChess Web

web-enable = Activer
web-allow = Autoriser
web-forget-network = Oublier ce réseau Wi-Fi ? La connexion Web peut être coupée.
web-sign-out = Déconnecter ce compte Lichess ?
web-forget-engine = Oublier cet ordinateur associé ?
web-switch-engine = Utiliser ce moteur à la prochaine partie ?
web-disable = Désactiver
web-disable-pin = Désactiver le PIN
web-stop = Arrêter le Web
web-pin-required = PIN requis
web-require-pin = Exiger le PIN
web-no-pin = PIN désactivé
web-pin-warning = Quand le Web est actif, toute personne sur ce réseau peut contrôler FemtoChess et accéder à vos données.
web-pin-not-saved = Impossible d’enregistrer le réglage du PIN.
web-trusted = Réseau local de confiance uniquement
web-paired = Associé
web-restart = Relancer pour associer

## Settings › Date and time, the time zones, the time set by hand, the clock at rest

date-and-time = Date et heure
time-zone = Fuseau horaire
time = Heure
format-label = Format
screen-off = Éteindre l’écran
clock-at-rest = Horloge en veille
in-the-top-bar = Dans la barre du haut
time-and-date = Heure et date
bar-off = Rien
from-network = par le réseau
# Feminine, as "not-set": they qualify "l'heure".
set-by-hand = réglée à la main
not-set = pas encore réglée
time-not-set = Heure pas encore réglée
sets-itself = Elle se règle seule avec le Wi-Fi
set-it-by-hand = Régler à la main
move-or-touch = Bougez une pièce ou touchez l'écran
set-the-time = Régler l'heure
set = Régler
time-field-hour = Heure
time-field-minute = Min
time-field-day = Jour
time-field-month = Mois
time-field-year = Année
time-format-auto = 24 h · selon la langue
time-format-24 = 24 h
time-format-12 = 12 h
clock-at-rest-after = Après { $minutes } min · hors partie
board-ready = Échiquier prêt · { $opponent } · { $cadence }
region-europe = Europe
region-americas = Amériques
region-asia = Asie
region-other = Autres
time-am = AM
time-pm = PM
date-short =
    { $weekday } { $day ->
        [1] 1er
       *[other] { $day }
    } { $month }
date-long =
    { $weekday } { $day ->
        [1] 1er
       *[other] { $day }
    } { $month }
date-full =
    { $weekday } { $day ->
        [1] 1er
       *[other] { $day }
    } { $month } { $year }
weekday-sunday = dimanche
weekday-monday = lundi
weekday-tuesday = mardi
weekday-wednesday = mercredi
weekday-thursday = jeudi
weekday-friday = vendredi
weekday-saturday = samedi
weekday-short-sunday = dim.
weekday-short-monday = lun.
weekday-short-tuesday = mar.
weekday-short-wednesday = mer.
weekday-short-thursday = jeu.
weekday-short-friday = ven.
weekday-short-saturday = sam.
month-january = janvier
month-february = février
month-march = mars
month-april = avril
month-may = mai
month-june = juin
month-july = juillet
month-august = août
month-september = septembre
month-october = octobre
month-november = novembre
month-december = décembre
month-short-january = janv.
month-short-february = févr.
month-short-march = mars
month-short-april = avr.
month-short-may = mai
month-short-june = juin
month-short-july = juil.
month-short-august = août
month-short-september = sept.
month-short-october = oct.
month-short-november = nov.
month-short-december = déc.

## The voice commands: what the player says, at a touch of the microphone, and their settings

voice-commands = Commandes vocales
voice-commands-missing = Fichiers absents de la carte
touch-to-speak = Toucher pour parler
touch-to-speak-about = Le micro s'ouvre à chaque appui
after-femto = Après « Femto »
always-listening = Toujours à l'écoute
later = Plus tard
voice-commands-off = Désactivées
voice-commands-off-about = Le micro reste éteint
what-to-say = Ce qu'on peut dire
say-a-move = Un coup
say-letters = Les lettres, plus sûres
say-a-question = Une question
say-an-order = Un ordre
touch-and-speak = Toucher et parler
listening = Je vous écoute
may-say = « { $one } », « { $two } », « { $three } »…
not-understood = Je n'ai pas compris
try-radio = Essayez « { $phrase } », avec les mots radio
which-move = { $first } ou { $second } ?
neither-move = Aucun des deux
said-words = « { $phrase } »
not-what-i-said = Non, ce n'est pas ça
resign-sure = Abandonner la partie ?
resign-yes = Oui, abandonner
draw-sure = Partie nulle ?
draw-yes = Oui, nulle
yes-or-no = Dites « { $yes } » ou « { $no } »
time-left = Il vous reste { $clock }
queens = Votre dame : { $yours } · la sienne : { $theirs }

## Settings › Lend your voice, and the voice recorder's screens

voice-title = Prêter ma voix
voice-summary = Aidez à comprendre la voix
voice-intro = FemtoChess apprend à comprendre les coups dits à voix haute. Lisez 89 lignes courtes : il faut une dizaine de minutes.
voice-restarts = L'appareil redémarre pour enregistrer. Les fichiers restent sur la carte SD : c'est vous qui les envoyez.
voice-go-on = Continuer
voice-you = Vous
voice-native = Le français est votre langue maternelle
voice-yes = Oui
voice-no = Non
voice-age = Votre âge
voice-age-1 = < 13
voice-age-2 = 13-17
voice-age-3 = 18-59
voice-age-4 = 60 et +
voice-gender = Vous êtes (facultatif)
voice-woman = Femme
voice-man = Homme
voice-skip = Je passe
voice-next = Suivant
voice-agreement = Votre accord
voice-agree = Mes enregistrements servent à entraîner et à tester la reconnaissance vocale de FemtoChess. Je peux changer d'avis : ils sont alors effacés.
voice-parent = Parent de la personne qui lit, j'accepte que ces enregistrements servent à entraîner et à tester la reconnaissance vocale de FemtoChess. Je peux changer d'avis.
voice-publish = Ils peuvent aussi être publiés (CC BY 4.0)
voice-accept = J'accepte
voice-table = L'appareil sur la table
voice-distance = À 30 à 50 cm de vous. Ne parlez pas : il écoute la pièce.
voice-quiet = Ne parlez pas, ne bougez pas
voice-hint-1 = Un mot à la fois.
voice-hint-2 = Des coups spéciaux, puis des ordres, comme à quelqu'un en face de vous.
voice-hint-3 = Des coups. « Foxtrot 3 » se dit « foxtrot trois ».
voice-hint-4 = « Femto » servira à réveiller l'appareil.
voice-hint-5 = Lisez ce texte comme si vous le racontiez à un ami. Touchez l'écran pour faire une pause.
voice-hint-6 = Vingt secondes de la pièce, sans parler ni bouger.
voice-redo = Refaire
voice-pause = Pause
voice-paused = En pause
voice-paused-text = Vous pouvez éteindre l'appareil et reprendre plus tard, depuis les réglages.
voice-play = Jouer
voice-erase = Effacer
voice-erase-sure = Effacer ?
voice-carry-on = Reprendre
voice-listen = Écouter
voice-reviewing = Touchez une ratée
voice-asked = Tout est bon ?
voice-stop = Arrêter
voice-again = Réécouter
voice-all-good = Tout est bon
voice-redo-red = Refaire ({ $n })
voice-faint = trop faible
voice-too-loud = trop fort
voice-short = très court
voice-thanks = Merci !
voice-on-card = { $size } Mo, sur la carte SD
voice-send = Dites bonjour sur le forum. Vous recevez un message privé : répondez-y avec ce fichier, depuis un ordinateur.
voice-problem = La carte SD n'a pas pu être écrite.

## Settings › Updates: the firmware's version, a new release, its download and its install

updates = Mises à jour
updates-not-checked = { $version } · non vérifié
updates-checking = { $version } · vérification…
updates-up-to-date = { $version } · à jour
updates-available = { $release } disponible
updates-downloading = Téléchargement : { $percent }
updates-ready = { $release } prêt à installer
updates-ready-files = Nouveaux fichiers prêts
updates-failed = { $version } · pas mis à jour
updates-notice = FemtoChess { $release } disponible : Réglages › Mises à jour
updates-updated = FemtoChess mis à jour en { $version }
# Home, at the start: a file of the player's on the card could not be read whole.
files-damaged = Fichier abîmé, copie gardée : { $files }

crash-error = Dernier plantage : { $message }
crash-frozen = L'appareil ne répondait plus : il a redémarré tout seul.
crash-unknown = Le dernier démarrage a planté.
crash-report = Rapport de plantage sur la carte : { $path }
crash-card-left-out = Démarré sans lire la carte. Redémarrez pour la relire.

updates-firmware = FemtoChess { $version }
updates-release = FemtoChess { $release } est disponible
updates-text-not-checked = Pas encore vérifié.
updates-text-checking = Recherche d'une nouvelle version…
updates-text-up-to-date = À jour : la version { $release } est la dernière.
updates-text-available = Vous avez la { $version }. Rien ne change avant le redémarrage.
updates-text-offered = À jour. Nouveau dans la version { $release } : cochez ce que vous voulez ajouter.
updates-downloading-release = Téléchargement de FemtoChess { $release }
updates-progress = { $done } sur { $total }
updates-ready-headline = FemtoChess { $release } est prêt
updates-text-ready = Il s'installe au redémarrage de l'échiquier, en une minute environ : laissez l'échiquier sous tension jusqu'à la fin.
updates-ready-files-headline = Les nouveaux fichiers sont sur la carte
updates-text-ready-files = Ils serviront dès que l'échiquier aura redémarré.
updates-installing = Installation de FemtoChess { $release }
updates-text-installing = L'échiquier redémarre pour l'installer. Laissez-le sous tension jusqu'à la fin.
updates-text-writing = N'éteignez pas l'échiquier. Il redémarre de lui-même dans une minute environ.
updates-firmware-row = Logiciel { $version }
updates-files =
    { $count ->
        [one] { $count } fichier
       *[other] { $count } fichiers
    }
updates-withdrawn = Retirés
updates-removed =
    { $count ->
        [one] Un fichier quitte la carte
       *[other] { $count } fichiers quittent la carte
    }
updates-check-now = Vérifier
updates-download = Télécharger { $size }
updates-restart-to-install = Redémarrer et installer
updates-restart-to-use = Redémarrer
updates-after-the-game = Les mises à jour attendent la fin de la partie.
megabytes = { $size } Mo
update-failed-offline = Le serveur des mises à jour est injoignable : le Wi-Fi a-t-il accès à Internet ?
update-failed-server = Le serveur des mises à jour a répondu par une erreur ({ $status }).
update-failed-signature = Cette version n'est pas signée par FemtoChess : refusée.
update-failed-manifest = La liste des fichiers de cette version est illisible.
update-failed-later = Cette version demande un FemtoChess plus récent : installez-la avec l'installateur de FemtoChess.
update-failed-space = Pas assez de place sur la carte : { $needed } nécessaires, { $free } libres.
update-failed-file = Un fichier n'était pas le bon ({ $file }) : rien n'a changé.
update-failed-cut = La connexion a été coupée : rien n'a changé.
update-failed-card = Impossible d'écrire sur la carte.
update-failed-install = Le nouveau logiciel n'a pas pu être installé.

## What the board asks on its squares, as notices

book-chosen = Livre : { $name }
book-chosen-not-for-maia = Livre : { $name } ({ not-for-maia })
maia-level-chosen = Maia joue à { $elo } Elo
full-strength = Gaia joue à pleine puissance
engine-chosen = Moteur : { $name }
mode-chosen = Mode : { $mode }
switching-off = Extinction
restarting = Redémarrage

## Why what needs a part of the device is greyed: it has none, or the part did not start

part-absent-eboard = Pas de liaison d'échiquier ici
part-absent-card = Pas de carte SD
part-absent-ble = Pas de Bluetooth sur cet appareil
part-absent-wifi = Pas de Wi-Fi sur cet appareil
part-absent-audio-out = Pas de son sur cet appareil
part-absent-microphone = Pas de micro sur cet appareil
part-failed-eboard = Port d'échiquier non démarré
part-failed-card = Impossible de lire la carte SD
part-failed-ble = Le Bluetooth n'a pas démarré
part-failed-wifi = Le module radio n'a pas démarré
part-failed-audio-out = La puce audio n'a pas démarré
part-failed-microphone = Les micros n'ont pas démarré
part-absent-short-eboard = Pas d'échiquier
part-absent-short-card = Pas de carte
part-absent-short-ble = Pas de Bluetooth
part-absent-short-wifi = Pas de Wi-Fi
part-absent-short-audio-out = Pas de son
part-absent-short-microphone = Pas de micro
part-failed-short-eboard = Port USB en panne
part-failed-short-card = Erreur carte
part-failed-short-ble = Bluetooth en panne
part-failed-short-wifi = Erreur Wi-Fi
part-failed-short-audio-out = Son en panne
part-failed-short-microphone = Micros en panne

## The phone's page on the board's own network, to choose a network (Wi-Fi set-up)

wifi-page-title = Wi-Fi de FemtoChess
wifi-page-choose = Choisissez le réseau que votre échiquier doit utiliser, puis tapez son mot de passe.
wifi-page-choose-one = Choisissez un réseau ou tapez son nom.
wifi-page-none-seen = L'échiquier ne voit aucun réseau : tapez son nom ci-dessous.
wifi-page-other = Autre réseau
wifi-page-password = Mot de passe
wifi-page-show = Afficher le mot de passe
wifi-page-join = Rejoindre
wifi-page-keep-open = Gardez cette page ouverte.
wifi-page-done = Vous pouvez fermer cette page : votre téléphone retourne sur son propre réseau.
wifi-page-joining = Connexion à « { $ssid } »…
wifi-page-joined = Votre échiquier est sur « { $ssid } ».
wifi-page-failed = Impossible de rejoindre « { $ssid } » : { $why }.
wifi-page-wrong-password = mot de passe incorrect
wifi-page-not-found = l'échiquier ne le voit pas
wifi-page-no-address = il n'a donné aucune adresse à l'échiquier
wifi-page-signal = signal { $percent } %

## The phone's page that signs in to Lichess

signin-page-outdated = Ce lien de connexion a expiré
signin-page-cancelled = Connexion annulée
signin-page-failed = La connexion a échoué
signin-page-scan-again = Scannez à nouveau le code sur l'échiquier.
signin-page-done = Votre échiquier peut maintenant jouer sur Lichess. Vous pouvez fermer cette page.
signin-page-signed-in-as = Connecté en tant que { $user }
signin-page-not-found = Page introuvable

## The vintage programs: what each is, under its name (never translated), on New game for a program without levels.
## Names of people, makers, machines and places stay as they are.

vintage-about-microchess = Programme de Peter Jennings pour le KIM-1, le premier vendu pour un ordinateur personnel
vintage-about-sargon25 = Sargon de Dan et Kathe Spracklen sur l'Auto Response Board d'AVE, depuis votre ROM
vintage-about-gms30 = Sargon 3.0 des Spracklen, module Grand Master Series d'AVE pour l'Auto Response Board, depuis votre ROM
vintage-about-gms40 = Sargon 4.0 des Spracklen, module Grand Master Series d'AVE pour l'Auto Response Board, depuis votre ROM
vintage-about-sargon35 = Sargon 3.5 des Spracklen, un module pour l'Auto Response Board, depuis votre ROM
vintage-about-arbv2 = Sargon 4.0 des Spracklen sur l'ARB V2 de Steve Braid (2012), depuis votre ROM
vintage-about-rebel5 = Programme d'Ed Schröder pour l'échiquier modulaire Mephisto, depuis votre ROM
vintage-about-mm4 = Programme d'Ed Schröder pour l'échiquier modulaire Mephisto, depuis votre ROM
vintage-about-mm5 = Programme d'Ed Schröder pour l'échiquier modulaire Mephisto, depuis votre ROM
vintage-about-ssensor4 = Premier programme de David Kittinger pour l'échiquier à pression de Novag, depuis votre ROM
vintage-about-const = Nouveau programme de David Kittinger pour l'échiquier à pression de Novag, depuis votre ROM
vintage-about-const36 = Programme amélioré du Constellation, sur un 65C02 à 3,6 MHz, depuis votre ROM
vintage-about-constq = Le dernier Constellation, sur un 65C02 à 4 MHz, depuis votre ROM
vintage-about-supercon = Programme tactique de David Kittinger pour l'échiquier à pression de Novag, depuis votre ROM
vintage-about-fexcel12a = Premier programme de l'Excellence, modèle EP12, depuis votre ROM
vintage-about-fexcel12 = Autre programme du modèle EP12, sur un 65C02 à 4 MHz, depuis votre ROM
vintage-about-fexcela = Programme de Dan et Kathe Spracklen pour l'échiquier à pression de Fidelity, depuis votre ROM
vintage-about-fexcel = Programme plus récent de l'Excellence, aussi celui du Voice Excellence, depuis votre ROM
vintage-about-fexcelp = Programme de Dan et Kathe Spracklen pour l'échiquier à pression de Fidelity, depuis votre ROM
vintage-about-granits = Par Excellence de Peter Reckwitz sur un 65C02 à 8 MHz, par Remote Control Systems, depuis votre ROM
vintage-about-glasgow = Champion du monde des micro-ordinateurs 1984 de Thomas Nitsche et Elmar Henne, un Mephisto 68000, depuis votre ROM
vintage-about-amsterd = Champion du monde des micro-ordinateurs 1985 de Richard Lang, un Mephisto 68000, depuis votre ROM
vintage-about-amsterdg = Amsterdam de Richard Lang sur le matériel du Glasgow, depuis votre ROM
vintage-about-dallas16 = Champion du monde des micro-ordinateurs 1986 de Richard Lang, un Mephisto 68000, depuis votre ROM
vintage-about-dallas16g = Dallas de Richard Lang sur le matériel du Glasgow, depuis votre ROM
vintage-about-roma16 = Champion du monde des micro-ordinateurs 1987 de Richard Lang, un Mephisto 68000, depuis votre ROM
vintage-about-roma16g = Roma de Richard Lang sur le matériel du Glasgow, depuis votre ROM
vintage-about-dallas32 = Dallas de Richard Lang sur un 68020 à 14 MHz, un Mephisto 32 bits, depuis votre ROM
vintage-about-dallas32a = Autre version du Dallas 68020 de Richard Lang, depuis votre ROM
vintage-about-roma32 = Roma de Richard Lang sur un 68020 à 14 MHz, un Mephisto 32 bits, depuis votre ROM
vintage-about-const36a = Programme Quattro de David Kittinger pour le Novag Constellation à 3,6 MHz, depuis votre ROM
vintage-about-cexpert = Programme de David Kittinger pour le Novag Constellation Expert, depuis votre ROM
vintage-about-cfortea = Programme de David Kittinger pour le Novag Constellation Forte, version A, depuis votre ROM
vintage-about-cfortea1 = Programme de David Kittinger pour le Novag Constellation Forte, version A (deuxième jeu de ROM), depuis votre ROM
vintage-about-cforteb = Programme de David Kittinger pour le Novag Constellation Forte, version B, depuis votre ROM
vintage-about-cforteb1 = Programme de David Kittinger pour le Novag Constellation Forte, version B (deuxième jeu de ROM), depuis votre ROM
vintage-about-sexperta = Programme de David Kittinger pour le Novag Super Expert, version A, depuis votre ROM
vintage-about-sexperta1 = Programme de David Kittinger pour le Novag Super Expert, version A (deuxième jeu de ROM), depuis votre ROM
vintage-about-sexperta2 = Programme de David Kittinger pour le Novag Super Expert, version A (troisième jeu de ROM), depuis votre ROM
vintage-about-sexpertb = Programme de David Kittinger pour le Novag Super Expert, version B, depuis votre ROM
vintage-about-sexpertc = Programme de David Kittinger pour le Novag Super Expert, version C 3.6, depuis votre ROM
vintage-about-sexpertc1 = Programme de David Kittinger pour le Novag Super Expert, version C 3.0, depuis votre ROM
vintage-about-sexpertc2 = Programme de David Kittinger pour le Novag Super Expert, version C 1.2, depuis votre ROM
vintage-about-sfortea = Programme de David Kittinger pour le Novag Super Forte, version A, depuis votre ROM
vintage-about-sfortea1 = Programme de David Kittinger pour le Novag Super Forte, version A (deuxième jeu de ROM), depuis votre ROM
vintage-about-sfortea2 = Programme de David Kittinger pour le Novag Super Forte, version A (troisième jeu de ROM), depuis votre ROM
vintage-about-sforteb = Programme de David Kittinger pour le Novag Super Forte, version B, depuis votre ROM
vintage-about-sfortec = Programme de David Kittinger pour le Novag Super Forte, version C 3.6, depuis votre ROM
vintage-about-sfortec1 = Programme de David Kittinger pour le Novag Super Forte, version C 1.2, depuis votre ROM
vintage-about-sgalaxyb = Programme de Frans Morsch pour le CXG Sphinx Galaxy (version 1.03), depuis votre ROM
vintage-about-sgalaxya = Programme de Frans Morsch pour le CXG Sphinx Galaxy (version 2.00), depuis votre ROM
vintage-about-sgalaxy = Programme de Frans Morsch pour le CXG Sphinx Galaxy, depuis votre ROM
vintage-about-sdtora = Programme de Frans Morsch pour le CXG Sphinx Dominator (version 2.04), depuis votre ROM
vintage-about-sdtor = Programme de Frans Morsch pour le CXG Sphinx Dominator, depuis votre ROM
vintage-about-scmder = Programme de Frans Morsch pour le CXG Sphinx Commander, depuis votre ROM
vintage-about-y532xl = Programme d'Ulf Rathsman pour le Yeno 532 XL, depuis votre ROM
vintage-about-mondial = Nona de Frans Morsch pour le Mephisto Mondial, depuis votre ROM
vintage-about-bup = Module de blitz et de problèmes d'Ulf Rathsman pour les échiquiers modulaires Mephisto, depuis votre ROM
vintage-about-bupa = Module de blitz et de problèmes d'Ulf Rathsman pour les échiquiers modulaires Mephisto, depuis votre ROM
vintage-about-bupb = Module de blitz et de problèmes d'Ulf Rathsman pour les échiquiers modulaires Mephisto, depuis votre ROM
vintage-about-bupp = Prototype du B&P d'Ulf Rathsman à 2 MHz, depuis votre ROM
vintage-about-mm2 = Programme d'Ulf Rathsman pour le Mephisto MM II (v4.00), depuis votre ROM
vintage-about-mm2a = Programme d'Ulf Rathsman pour le Mephisto MM II (v3.00), depuis votre ROM
vintage-about-mm2b = Programme d'Ulf Rathsman pour le Mephisto MM II (v2.00), depuis votre ROM
vintage-about-mm2c = Programme d'Ulf Rathsman pour le Mephisto MM II, un jeu de ROM plus ancien, depuis votre ROM
vintage-about-mm2d = Programme d'Ulf Rathsman pour le Mephisto MM II, un jeu de ROM plus ancien, depuis votre ROM
vintage-about-mm2e = Programme d'Ulf Rathsman pour le Mephisto MM II, un jeu de ROM plus ancien, depuis votre ROM
vintage-about-mm2f = Programme d'Ulf Rathsman pour le Mephisto MM II, un jeu de ROM plus ancien, depuis votre ROM
vintage-about-mm2nona = Nona de Frans Morsch sur le matériel du Mephisto MM II, champion des Pays-Bas 1985, depuis votre ROM
vintage-about-smondial = Programme de Frans Morsch pour le Mephisto Super Mondial, depuis votre ROM
vintage-about-smondialab = Programme de Frans Morsch pour le Mephisto Super Mondial (AB), depuis votre ROM
vintage-about-smondialb = Programme de Frans Morsch pour le Mephisto Super Mondial (B), depuis votre ROM
vintage-about-rebel5a = Programme d'Ed Schröder pour le Mephisto Rebell 5,0, autre jeu de ROM, depuis votre ROM
vintage-about-rebel5b = Programme d'Ed Schröder pour le Mephisto Rebell 5,0, autre jeu de ROM, depuis votre ROM
vintage-about-mm4a = Programme d'Ed Schröder pour le Mephisto MM IV (v7.00), depuis votre ROM
vintage-about-mm4b = Programme d'Ed Schröder pour le Mephisto MM IV (v6.00), depuis votre ROM
vintage-about-mm4tk = Programme MM IV d'Ed Schröder, modifié pour le TurboKit à 18 MHz, depuis votre ROM
vintage-about-montec = Programme de Frans Morsch pour le Mephisto Monte Carlo, depuis votre ROM
vintage-about-monteca = Programme de Frans Morsch pour le Mephisto Monte Carlo (MC2), depuis votre ROM
vintage-about-mondial2 = Programme de Frans Morsch pour le Mephisto Mondial II, depuis votre ROM
vintage-about-mega4 = Programme d'Ed Schröder pour le Mephisto Mega IV, depuis votre ROM
vintage-about-mega4a = Programme d'Ed Schröder pour le Mephisto Mega IV, autre jeu de ROM, depuis votre ROM
vintage-about-smondial2 = Programme d'Ed Schröder pour le Mephisto Super Mondial II, depuis votre ROM
vintage-about-academy = Programme d'Ed Schröder pour le Mephisto Academy, depuis votre ROM
vintage-about-academyg = Programme d'Ed Schröder pour le Mephisto Academy, en allemand, depuis votre ROM
vintage-about-academyga = Programme d'Ed Schröder pour le Mephisto Academy, en allemand, depuis votre ROM
vintage-about-academygb = Programme d'Ed Schröder pour le Mephisto Academy, en allemand, depuis votre ROM
vintage-about-academyd = Programme d'Ed Schröder pour le Mephisto Academy, en néerlandais, depuis votre ROM
vintage-about-academytt = Programme Polgar d'Ed Schröder sur le Mephisto Academy (prototype), depuis votre ROM
vintage-about-mm4rebel = Programme Polgar d'Ed Schröder sur un module Mephisto MM IV, champion du monde 1989, depuis votre ROM
vintage-about-montec4 = Programme d'Ed Schröder pour le Mephisto Monte Carlo IV, depuis votre ROM
vintage-about-polgara = Programme d'Ed Schröder pour le Mephisto Polgar (v1.10), depuis votre ROM
vintage-about-polgar = Programme d'Ed Schröder pour le Mephisto Polgar, depuis votre ROM
vintage-about-polgar10 = Programme d'Ed Schröder pour le Mephisto Polgar 10 MHz, depuis votre ROM
vintage-about-polgar101 = Programme d'Ed Schröder pour le Mephisto Polgar 10 MHz (v10.1), depuis votre ROM
vintage-about-montec4le = Programme d'Ed Schröder pour le Mephisto Monte Carlo IV Limited Edition, depuis votre ROM
vintage-about-mm5a = Programme d'Ed Schröder pour le Mephisto MM V (v5.0), depuis votre ROM
vintage-about-milano = Programme d'Ed Schröder pour le Mephisto Milano, depuis votre ROM
vintage-about-milano10 = Programme d'Ed Schröder pour le Mephisto Milano (v1.02, 10 MHz), depuis votre ROM
vintage-about-milanoa = Programme d'Ed Schröder pour le Mephisto Milano (v1.01), depuis votre ROM
vintage-about-milanoa10 = Programme d'Ed Schröder pour le Mephisto Milano (v1.01, 10 MHz), depuis votre ROM
vintage-about-modena = Programme de Frans Morsch pour le Mephisto Modena, depuis votre ROM
vintage-about-modenaa = Programme de Frans Morsch pour le Mephisto Modena, autre jeu de ROM, depuis votre ROM
vintage-about-modenab = Programme de Frans Morsch pour le Mephisto Modena, autre jeu de ROM, depuis votre ROM
vintage-about-nshort = Programme d'Ed Schröder pour le Mephisto Nigel Short (Milano 2.00), depuis votre ROM
vintage-about-nshort20 = Programme d'Ed Schröder pour le Mephisto Nigel Short (Milano 2.00, 20 MHz), depuis votre ROM
vintage-about-nshort10 = Programme d'Ed Schröder pour le Mephisto Nigel Short (Milano 2.00, 10 MHz), depuis votre ROM
vintage-about-bup25 = Mise à jour 2025 par Lars Hjorth du module B&P d'Ulf Rathsman pour les échiquiers modulaires Mephisto, depuis votre ROM
vintage-about-mondl68k = Programme Dallas de Richard Lang pour le Mephisto Mondial 68000XL, depuis votre ROM
vintage-about-alm16 = Programme de Richard Lang pour le module Mephisto Almeria 16 Bit (v0.13), depuis votre ROM
vintage-about-alm16a = Programme de Richard Lang pour le module Mephisto Almeria 16 Bit (v0.121), depuis votre ROM
vintage-about-alm32 = Programme de Richard Lang pour le module Mephisto Almeria 32 Bit (v0.12), depuis votre ROM
vintage-about-alm32_oc = Programme de Richard Lang pour le module Mephisto Almeria 32 Bit (24 MHz, CB-Emu), depuis votre ROM
vintage-about-alm32_oc_alt = Programme de Richard Lang pour le module Mephisto Almeria 32 Bit (24 MHz, MessChess), depuis votre ROM
vintage-about-roma2 = Programme Roma de Richard Lang pour le module Mephisto Roma II, depuis votre ROM
vintage-about-port16 = Programme de Richard Lang pour le module Mephisto Portorose 16 Bit, depuis votre ROM
vintage-about-port32 = Programme de Richard Lang pour le module Mephisto Portorose 32 Bit (v1.04), depuis votre ROM
vintage-about-port32_oc = Programme de Richard Lang pour le module Mephisto Portorose 32 Bit (v1.04, 24 MHz), depuis votre ROM
vintage-about-port32a = Programme de Richard Lang pour le module Mephisto Portorose 32 Bit (v1.03), depuis votre ROM
vintage-about-port32a_oc = Programme de Richard Lang pour le module Mephisto Portorose 32 Bit (v1.03, 24 MHz), depuis votre ROM
vintage-about-port32b = Programme de Richard Lang pour le module Mephisto Portorose 32 Bit (v1.01), depuis votre ROM
vintage-about-port32b_oc = Programme de Richard Lang pour le module Mephisto Portorose 32 Bit (v1.01, 24 MHz), depuis votre ROM
vintage-about-port32t = Programme Portorose de Richard Lang sur la machine de tournoi Mephisto 68030 (version grand public, 36 MHz), depuis votre ROM
vintage-about-lyon16 = Programme de Richard Lang pour le module Mephisto Lyon 16 Bit (v2.09), depuis votre ROM
vintage-about-lyon16a = Programme de Richard Lang pour le module Mephisto Lyon 16 Bit (v2.07), depuis votre ROM
vintage-about-lyon32 = Programme de Richard Lang pour le module Mephisto Lyon 32 Bit, depuis votre ROM
vintage-about-lyon32_oc = Programme de Richard Lang pour le module Mephisto Lyon 32 Bit (24 MHz), depuis votre ROM
vintage-about-lyon32t = Programme Lyon de Richard Lang sur la machine de tournoi Mephisto 68030 (version grand public), depuis votre ROM
vintage-about-lyon32t8 = Programme Lyon de Richard Lang sur la machine de tournoi Mephisto (50 MHz, 8 Mo), depuis votre ROM
vintage-about-van16 = Programme de Richard Lang pour le module Mephisto Vancouver 16 Bit, depuis votre ROM
vintage-about-van32 = Programme de Richard Lang pour le module Mephisto Vancouver 32 Bit, depuis votre ROM
vintage-about-van32_oc = Programme de Richard Lang pour le module Mephisto Vancouver 32 Bit (24 MHz), depuis votre ROM
vintage-about-van32t = Programme Vancouver de Richard Lang sur la machine de tournoi Mephisto 68030 (version grand public), depuis votre ROM
vintage-about-van32t8 = Programme Vancouver de Richard Lang sur la machine de tournoi Mephisto (50 MHz, 8 Mo), depuis votre ROM
vintage-about-berl32t8p = Programme TM Berlin inédit de Richard Lang pour la machine de tournoi Mephisto, depuis votre ROM
vintage-about-berl16 = Programme de Richard Lang pour le Mephisto Berlin 68000 (v0.03), depuis votre ROM
vintage-about-berl16_oc = Programme de Richard Lang pour le Mephisto Berlin 68000 (v0.03, 24 MHz), depuis votre ROM
vintage-about-berl16a = Programme de Richard Lang pour le Mephisto Berlin 68000 (v0.02), depuis votre ROM
vintage-about-berl16a_oc = Programme de Richard Lang pour le Mephisto Berlin 68000 (v0.02, 24 MHz), depuis votre ROM
vintage-about-gen32 = Programme de Richard Lang pour le module Mephisto Genius 68030 (v4.01), depuis votre ROM
vintage-about-gen32_oc = Programme de Richard Lang pour le module Mephisto Genius 68030 (v4.01, 66 MHz), depuis votre ROM
vintage-about-gen32a = Programme de Richard Lang pour le module Mephisto Genius 68030 (v4.00), depuis votre ROM
vintage-about-gen32a_oc = Programme de Richard Lang pour le module Mephisto Genius 68030 (v4.00, 66 MHz), depuis votre ROM
vintage-about-montreal = Programme Roma de Richard Lang pour le Mephisto Montreal 68000, depuis votre ROM
vintage-about-berlinp = Programme de Richard Lang, celui du Genius, pour le Mephisto Berlin Professional 68020, depuis votre ROM
vintage-about-lond16 = Programme London de Richard Lang, la mise à niveau des modules Mephisto 16 Bit, depuis votre ROM
vintage-about-lond32 = Programme London de Richard Lang, la mise à niveau des modules Mephisto 32 Bit, depuis votre ROM
vintage-about-lond32_oc = Programme London de Richard Lang, la mise à niveau des modules Mephisto 32 Bit (24 MHz), depuis votre ROM
vintage-about-lond32t = Programme London de Richard Lang sur la machine de tournoi Mephisto 68030 (version grand public), depuis votre ROM
vintage-about-lond32t8 = Programme London de Richard Lang sur la machine de tournoi Mephisto (50 MHz, 8 Mo), depuis votre ROM
vintage-about-gen32l = Programme London de Richard Lang, la mise à niveau du module Mephisto Genius 68030, depuis votre ROM
vintage-about-gen32l_oc = Programme London de Richard Lang, la mise à niveau du module Mephisto Genius 68030 (66 MHz), depuis votre ROM
vintage-about-berl16l = Programme London de Richard Lang, la mise à niveau du Mephisto Berlin 68000, depuis votre ROM
vintage-about-berl16l_oc = Programme London de Richard Lang, la mise à niveau du Mephisto Berlin 68000 (24 MHz), depuis votre ROM
vintage-about-berlinpl = Programme London de Richard Lang, la mise à niveau du Mephisto Berlin Professional, depuis votre ROM
vintage-about-fex68k = Programme de Dan et Kathe Spracklen pour le Fidelity Excel 68000, depuis votre ROM
vintage-about-fex68ka = Autre dump du programme des Spracklen pour le Fidelity Excel 68000, depuis votre ROM
vintage-about-fex68kb = Troisième dump du programme des Spracklen pour le Fidelity Excel 68000, depuis votre ROM
vintage-about-fdes2000d = Programme de Dan et Kathe Spracklen pour le Fidelity Designer 2000 Display, depuis votre ROM
vintage-about-fdes2100d = Programme de Dan et Kathe Spracklen pour le Fidelity Designer 2100 Display, avec son livre d'ouvertures, depuis votre ROM
vintage-about-fdes2100da = Programme de Dan et Kathe Spracklen pour le Fidelity Designer 2100 Display, avec une autre ROM de livre, depuis votre ROM
vintage-about-fex68km2 = Programme de Dan et Kathe Spracklen pour le Fidelity Excel 68000 Mach II, depuis votre ROM
vintage-about-fex68km2a = Programme de Dan et Kathe Spracklen pour le Fidelity Excel 68000 Mach II, autre dump, depuis votre ROM
vintage-about-fex68km3 = Programme de Dan et Kathe Spracklen pour le Fidelity Excel 68000 Mach III Master 2265, depuis votre ROM
vintage-about-fex68km3a = Programme de Dan et Kathe Spracklen pour le Fidelity Excel 68000 Mach III Master 2265, autre dump, depuis votre ROM
vintage-about-fex68km3b = Programme de Dan et Kathe Spracklen pour le Fidelity Excel 68000 Mach III Master 2265, troisième dump, depuis votre ROM
vintage-about-feagv2 = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde V2 (128 Kio), depuis votre ROM
vintage-about-feagv6 = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde V6 (20 MHz, 512 Kio), depuis votre ROM
vintage-about-feagv6_oc = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde V6 (25 MHz, 512 Kio), depuis votre ROM
vintage-about-feagv7a_oc = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde V7 (2) (28 MHz, 1024 Kio), depuis votre ROM
vintage-about-feagv7c_oc = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde V7 (4) (28 MHz, 1024 Kio), depuis votre ROM
vintage-about-feagv9 = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde V9 (1) 32 MHz (68030, 1024 Kio), depuis votre ROM
vintage-about-feagv9_oc = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde V9 (1) 40 MHz (68030, 1024 Kio), depuis votre ROM
vintage-about-feagv9a = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde V9 (2) 32 MHz (68030, 1024 Kio), depuis votre ROM
vintage-about-feagv9a_oc = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde V9 (2) 40 MHz (68030, 1024 Kio), depuis votre ROM
vintage-about-feagv9b = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde V9 (3) 32 MHz (68030, 1024 Kio), depuis votre ROM
vintage-about-feagv9b_oc = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde V9 (3) 40 MHz (68030, 1024 Kio), depuis votre ROM
vintage-about-feagv9c = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde V9 (4) 32 MHz (68030, 1024 Kio), depuis votre ROM
vintage-about-feagv9c_oc = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde V9 (4) 40 MHz (68030, 1024 Kio), depuis votre ROM
vintage-about-feagv3 = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde V3 (512 Kio), depuis votre ROM
vintage-about-feagv4 = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde 2265, depuis votre ROM
vintage-about-feagv4a = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde 2265, autre dump, depuis votre ROM
vintage-about-feagv4b = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde 2265, troisième dump, depuis votre ROM
vintage-about-feagv5 = Programme des Spracklen sur les deux 68000 du Fidelity Elite Avant Garde V5, depuis votre ROM
vintage-about-feagv7 = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde 2325 sur un 68020, depuis votre ROM
vintage-about-feagv7a = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde 2325, autre dump, depuis votre ROM
vintage-about-feagv7b = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde 2325, troisième dump, depuis votre ROM
vintage-about-feagv7c = Programme de Dan et Kathe Spracklen pour le Fidelity Elite Avant Garde 2325, quatrième dump, depuis votre ROM
vintage-about-fdes2265 = Programme de Dan et Kathe Spracklen pour le Fidelity Designer Mach III Master 2265, depuis votre ROM
vintage-about-fdes2265a = Programme de Dan et Kathe Spracklen pour le Fidelity Designer Mach III Master 2265, autre dump, depuis votre ROM
vintage-about-fex68km4 = Programme de Dan et Kathe Spracklen pour le Fidelity Excel 68020 Mach IV Master 2325, depuis votre ROM
vintage-about-fex68km4a = Programme de Dan et Kathe Spracklen pour le Fidelity Excel 68020 Mach IV Master 2325, autre dump, depuis votre ROM
vintage-about-feagv10 = Programme des Spracklen pour le Fidelity Elite Avant Garde V10 sur un 68040, depuis votre ROM
vintage-about-fdes2325 = Programme de Dan et Kathe Spracklen pour le Fidelity Designer Mach IV 68020 Master 2325, depuis votre ROM
vintage-about-premiere = Programme Vancouver de Richard Lang pour le Fidelity Elite Premiere, depuis votre ROM
vintage-about-feagv11 = Fidelity Elite Avant Garde sur 68060 de Wilfried Bucke, avec le programme V10 des Spracklen, depuis votre ROM
vintage-about-diablo68 = Programme de David Kittinger pour le Novag Diablo 68000, depuis votre ROM
vintage-about-diablo68a = Programme de David Kittinger pour le Novag Diablo 68000, autre dump, depuis votre ROM
vintage-about-diablo68b = Programme de David Kittinger pour le Novag Diablo 68000, troisième dump, depuis votre ROM
vintage-about-diablo68c = Programme de David Kittinger pour le Novag Diablo 68000, quatrième dump, depuis votre ROM
vintage-about-scorpio68 = Programme de David Kittinger pour le Novag Scorpio 68000, depuis votre ROM
vintage-about-sphinx40 = Cyrus 68K de Mark Taylor, conseillé par David Levy, pour le CXG Sphinx 40, depuis votre ROM
vintage-about-chmate = MicroChess de Peter Jennings, amélioré, pour le Commodore Chessmate, depuis votre ROM
vintage-about-prodigy = Morphy, d'après Sargon 2.5, pour l'Applied Concepts Destiny Prodigy, depuis votre ROM
vintage-about-ssystem3 = Programme de Mike Johnson (Philidor Software) pour le SciSys Chess Champion Super System III, depuis votre ROM
vintage-about-ssystem4 = Programme de Mike Johnson (Philidor Software) pour le SciSys Chess Champion Super System IV, depuis votre ROM
vintage-about-intchess = Programme d'Intelligent Games pour son Intelligent Chess, fabriqué par SciSys, depuis votre ROM
vintage-about-cncchess2 = Programme du Computer Chess de Conic (modèle 7012), depuis votre ROM
vintage-about-cncchess2x = Programme du Computer Chess de Conic (modèle 7012, version modifiée), depuis votre ROM
vintage-about-cncchess3 = Programme du Computer Chess de Conic (modèle 7013 Korchnoi), depuis votre ROM
vintage-about-schess = Programme de Julio Kaplan et Craig Barnes pour le SciSys Sensor Chess, depuis votre ROM
vintage-about-ccmk5 = Programme de David Broughton et Mark Taylor (Philidor Software) pour le SciSys Chess Champion Mark V, depuis votre ROM
vintage-about-prschess = Programme de Julio Kaplan et Craig Barnes pour le SciSys President Chess, depuis votre ROM
vintage-about-compan = Programme de Julio Kaplan et Craig Barnes pour le SciSys Chess Companion, depuis votre ROM
vintage-about-ccmk6 = Programme de David Broughton et Mark Taylor (Philidor Software) pour le SciSys Chess Champion Mark VI, depuis votre ROM
vintage-about-conc = Programme d'Ulf Rathsman pour le module standard du Conchess, depuis votre ROM
vintage-about-conca = Programme d'Ulf Rathsman pour le module standard du Conchess, autre dump, depuis votre ROM
vintage-about-sstar28k = Programme de Julio Kaplan et Craig Barnes pour le SciSys Superstar 28K, depuis votre ROM
vintage-about-concgla = Glasgow d'Ulf Rathsman pour le Conchess Princhess, depuis votre ROM
vintage-about-concglap = Glasgow Plus d'Ulf Rathsman pour le Conchess Plymate, depuis votre ROM
vintage-about-concglapa = Glasgow Plus d'Ulf Rathsman pour le Conchess Plymate, autre dump, depuis votre ROM
vintage-about-tstar432 = Programme de Julio Kaplan et Craig Barnes pour le SciSys Kasparov Turbostar 432, depuis votre ROM
vintage-about-tstar432a = Programme de Julio Kaplan et Craig Barnes pour le SciSys Kasparov Turbostar 432, extrait d'un Superstar 36K, depuis votre ROM
vintage-about-tstar432b = Programme de Julio Kaplan et Craig Barnes pour le SciSys Kasparov Turbostar 432, autre dump, depuis votre ROM
vintage-about-concams = Amsterdam d'Ulf Rathsman pour le Conchess Plymate, depuis votre ROM
vintage-about-concams5 = Amsterdam d'Ulf Rathsman pour le Conchess Plymate, son module à 5,5 MHz, depuis votre ROM
vintage-about-concams8 = Amsterdam d'Ulf Rathsman pour le Conchess Plymate A2/8, son module à 8 MHz, depuis votre ROM
vintage-about-stratos = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Stratos, depuis votre ROM
vintage-about-stratosa = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Stratos, autre révision, depuis votre ROM
vintage-about-tkinga = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Turbo King (version B), depuis votre ROM
vintage-about-tkingb = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Turbo King (version B, autre révision), depuis votre ROM
vintage-about-cc2150 = Programme de Julio Kaplan et Craig Barnes pour le Chess Champion 2150, fabriqué par Saitek, depuis votre ROM
vintage-about-coronaa = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Corona (version C), depuis votre ROM
vintage-about-coronab = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Corona (version C, autre révision), depuis votre ROM
vintage-about-simultanoa = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Simultano (version B), depuis votre ROM
vintage-about-simultano = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Simultano (version C), depuis votre ROM
vintage-about-tking = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Turbo King (version D), depuis votre ROM
vintage-about-tkingx = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Turbo King II (version D++ modifiée), depuis votre ROM
vintage-about-corona = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Corona (version D+), depuis votre ROM
vintage-about-coronax = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Corona II (version D++ modifiée), depuis votre ROM
vintage-about-concvicp = Victoria d'Ulf Rathsman pour le Conchess Plymate (prototype), depuis votre ROM
vintage-about-csc = Programme de Dan et Kathe Spracklen pour le Fidelity Champion Sensory Chess Challenger, depuis votre ROM
vintage-about-csce = Programme des Spracklen pour le Fidelity Elite Champion Challenger, depuis votre ROM
vintage-about-cscet = Le Fidelity Elite Champion qui a gagné le championnat du monde 1981 à Travemünde, depuis votre ROM
vintage-about-fpres = Programme de Dan et Kathe Spracklen pour le Fidelity Prestige Challenger, depuis votre ROM
vintage-about-fpresa = Autre jeu de ROM du programme d'origine du Fidelity Prestige Challenger, par Dan et Kathe Spracklen, depuis votre ROM
vintage-about-fpresb = Autre jeu de ROM du programme d'origine du Fidelity Prestige Challenger, par Dan et Kathe Spracklen, depuis votre ROM
vintage-about-fpresc = Autre jeu de ROM du programme d'origine du Fidelity Prestige Challenger, par Dan et Kathe Spracklen, depuis votre ROM
vintage-about-fpresd = Autre jeu de ROM du programme d'origine du Fidelity Prestige Challenger, par Dan et Kathe Spracklen, depuis votre ROM
vintage-about-fprese = Autre jeu de ROM du programme d'origine du Fidelity Prestige Challenger, par Dan et Kathe Spracklen, depuis votre ROM
vintage-about-fscc9b = Programme de Dan et Kathe Spracklen pour le Fidelity Sensory Chess Challenger « 9 », révision B, depuis votre ROM
vintage-about-fscc9c = Programme de Dan et Kathe Spracklen pour le Fidelity Sensory Chess Challenger « 9 », révision C, depuis votre ROM
vintage-about-fscc9 = Programme de Dan et Kathe Spracklen pour le Fidelity Sensory Chess Challenger « 9 » (rév. D), depuis votre ROM
vintage-about-super9cc = Programme de l'Elite A/S sur le Fidelity Super « 9 » Sensory Chess Challenger, depuis votre ROM
vintage-about-feas = Programme de Dan et Kathe Spracklen pour le Fidelity Elite A/S Challenger, depuis votre ROM
vintage-about-fpresbu = Programme Budapest des Spracklen pour le Fidelity Prestige Challenger, depuis votre ROM
vintage-about-feasbu = Programme Budapest des Spracklen pour le Fidelity Elite A/S Challenger, depuis votre ROM
vintage-about-feasbua = Programme Budapest sur le Fidelity Elite A/S modèle EWC (3,58 MHz), depuis votre ROM
vintage-about-fscc9ps = Sensory 9 de Fidelity Deutschland sur un échiquier à aimants, depuis votre ROM
vintage-about-fpresgla = Programme Glasgow des Spracklen pour le Fidelity Prestige Challenger, depuis votre ROM
vintage-about-feasgla = Programme Glasgow des Spracklen pour le Fidelity Elite A/S Challenger, depuis votre ROM
vintage-about-feasglaa = Programme Glasgow des Spracklen pour le Fidelity Elite A/S Challenger, autre jeu de ROM, depuis votre ROM
vintage-about-feasglab = Programme Glasgow des Spracklen pour le Fidelity Elite A/S Challenger, troisième jeu de ROM, depuis votre ROM
vintage-about-fscc12a = Programme des Spracklen pour le Fidelity Sensory Chess Challenger « 12 », depuis votre ROM
vintage-about-felega = Programme des Spracklen pour le Fidelity Elegance Chess Challenger (modèle AS12), depuis votre ROM
vintage-about-felega1 = Programme des Spracklen pour le Fidelity Elegance Chess Challenger (modèle AS12), autre jeu de ROM, depuis votre ROM
vintage-about-felega2 = Programme des Spracklen pour le Fidelity Elegance Chess Challenger (modèle AS12), troisième jeu de ROM, depuis votre ROM
vintage-about-felega3 = Programme des Spracklen pour le Fidelity Elegance Chess Challenger (modèle AS12), quatrième jeu de ROM, depuis votre ROM
vintage-about-feasx = Prototype à 5 MHz du Fidelity Elite A/S, depuis votre ROM
vintage-about-fexceld = Programme Excellence 1987 des Spracklen dans le Fidelity Excel Display, depuis votre ROM
vintage-about-fexcelv = Programme Excellence 1987 des Spracklen dans le Fidelity Voice Excellence, depuis votre ROM
vintage-about-fexcelpa = Autre ROM du Fidelity Par Excellence, depuis votre ROM
vintage-about-feag = Programme des Spracklen pour le Fidelity Elite Avant Garde (modèle 6081), depuis votre ROM
vintage-about-feagpriv = Conversion de l'Elite Avant Garde par Fidelity Deutschland, depuis votre ROM
vintage-about-feag2100 = Programme des Spracklen pour le Fidelity Elite Avant Garde 2100, depuis votre ROM
vintage-about-feag2100a = Programme des Spracklen pour le Fidelity Elite Avant Garde 2100, autre jeu de ROM, depuis votre ROM
vintage-about-feleg = Programme des Spracklen pour le Fidelity Elegance Chess Challenger (modèle 6085), depuis votre ROM
vintage-about-fscc12 = Programme des Spracklen pour le Fidelity Sensory Chess Challenger « 12 B » (modèle 6086), depuis votre ROM
vintage-about-chesstera = Le Chesster Challenger de Fidelity, un ordinateur parlant, depuis votre ROM
vintage-about-chesster = Le Chesster Challenger de Fidelity, un ordinateur parlant, version 1.3, depuis votre ROM
vintage-about-grandmas = Le Grand Master de Milton Bradley déplace ses pièces avec un aimant sous l’échiquier, depuis votre ROM
vintage-about-fphantom = Le Phantom de Fidelity déplace ses pièces avec un aimant sous l’échiquier, depuis votre ROM
vintage-about-cphantom = Le Chesster Phantom de Fidelity déplace ses pièces avec un aimant sous l’échiquier, depuis votre ROM
vintage-about-emirage = Le Mirage d’Excalibur déplace ses pièces avec un aimant sous l’échiquier, depuis votre ROM
vintage-about-kishona = Le Kishon Chesster allemand (Fidelity), version 2.2, depuis votre ROM
vintage-about-kishon = Le Kishon Chesster allemand (Fidelity), version 2.3, depuis votre ROM
vintage-about-compan2 = LogiChess de Kaare Danielsen pour le SciSys Chess Companion II, depuis votre ROM
vintage-about-expchess = LogiChess de Kaare Danielsen pour le SciSys Explorer Chess, depuis votre ROM
vintage-about-turbo16k = Programme de Julio Kaplan et Craig Barnes pour le SciSys Kasparov Turbo 16K, depuis votre ROM
vintage-about-t1850 = Programme à 16 niveaux de Julio Kaplan et Craig Barnes pour le 1850 Deluxe Table Chess de Tandy, fabriqué par SciSys, depuis votre ROM
vintage-about-leonardob = Programme de Julio Kaplan et Craig Barnes pour le SciSys Kasparov Leonardo (version 1.0), depuis votre ROM
vintage-about-leonardoa = Programme de Julio Kaplan et Craig Barnes pour le SciSys Kasparov Leonardo (version 1.2), depuis votre ROM
vintage-about-leonardo = Programme de Julio Kaplan et Craig Barnes pour le SciSys Kasparov Leonardo, depuis votre ROM
vintage-about-turbos24k = Programme de Julio Kaplan et Craig Barnes pour le SciSys Kasparov Turbo S-24K, depuis votre ROM
vintage-about-galileo = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Galileo, depuis votre ROM
vintage-about-conquist = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Conquistador, depuis votre ROM
vintage-about-renaissa = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Renaissance, depuis votre ROM
vintage-about-renaissaa = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Renaissance, deuxième ROM, depuis votre ROM
vintage-about-renaissab = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Renaissance, troisième ROM, depuis votre ROM
vintage-about-constjr = Programme de David Kittinger pour le Novag Constellation Junior, depuis votre ROM
vintage-about-nvip = Programme de David Kittinger pour le Novag VIP, une machine à clavier, depuis votre ROM
vintage-about-nprimo = Programme de David Kittinger pour le Novag Primo, depuis votre ROM
vintage-about-accord = Programme de David Kittinger pour le Novag Accord, depuis votre ROM
vintage-about-supremo = Programme de David Kittinger pour le Novag Supremo, depuis votre ROM
vintage-about-nsvipc = Programme de David Kittinger pour le Novag Super VIP (version 1.01), depuis votre ROM
vintage-about-nsvipb = Programme de David Kittinger pour le Novag Super VIP (version 1.03), depuis votre ROM
vintage-about-nsvipa = Programme de David Kittinger pour le Novag Super VIP (version 3.6), depuis votre ROM
vintage-about-nsvip = Programme de David Kittinger pour le Novag Super VIP, depuis votre ROM
vintage-about-mentor16 = Programme de David Kittinger pour le Novag Mentor 16, depuis votre ROM
vintage-about-beluga = Programme de David Kittinger pour le Novag Beluga, depuis votre ROM
vintage-about-nsnova = Programme de David Kittinger pour le Novag Super Nova, depuis votre ROM
vintage-about-nsnovaa = Programme de David Kittinger pour le Novag Super Nova, deuxième ROM, depuis votre ROM
vintage-about-enterp = LogiChess de Kaare Danielsen pour le CXG Enterprise « S » de Newcrest, depuis votre ROM
vintage-about-senterp = Programme de Kaare Danielsen pour le Super Enterprise de CXG (modèle 210), depuis votre ROM
vintage-about-senterpc = Programme de Kaare Danielsen pour le Super Enterprise de CXG (modèle 210.C), depuis votre ROM
vintage-about-scprof = Programme de Frans Morsch pour le Sphinx Chess Professor de CXG, depuis votre ROM
vintage-about-y301xl = Programme d'Intelligent Chess Software pour le Yeno 301 XL, depuis votre ROM
vintage-about-y416xl = Programme de Frans Morsch pour le Yeno 416 XL, depuis votre ROM
vintage-about-europa = Programme monopuce de Frans Morsch pour le Mephisto Europa, depuis votre ROM
vintage-about-triomphe = Programme d'Intelligent Chess Software pour le Chess King Triomphe, depuis votre ROM
vintage-about-cmpchess = Programme de DataCash Systems pour le CompuChess, joué au clavier, depuis votre ROM
vintage-about-ccmk1 = Programme du CompuChess dans le Chess Champion MK I de Novag, depuis votre ROM
vintage-about-cmpchess2 = Programme de DataCash Systems pour le CompuChess Second Edition, depuis votre ROM
vintage-about-borisa = Premier programme d'Applied Concepts pour Boris, joué au clavier, depuis votre ROM
vintage-about-boris = Programme d'Applied Concepts pour Boris (rév. 01), joué au clavier, depuis votre ROM
vintage-about-borisdpl = Programme d'Applied Concepts pour le Boris Diplomat, joué au clavier, depuis votre ROM
vintage-about-cncchess = CompuChess Second Edition remanié par Conic pour son Computer Chess (modèle 7011), depuis votre ROM
vintage-about-chesstrv = Programme de Philidor Software pour le Chess Traveler de SciSys (Novag Pocket Chess), depuis votre ROM
vintage-about-ccdelta1 = Boris Master remanié par SciSys pour le Chess Champion Delta-1, depuis votre ROM
vintage-about-cp2000 = Programme de Philidor Software pour le Chess Partner 2000 de SciSys, depuis votre ROM
vintage-about-mchess = Programme de Julio Kaplan (Teletape Productions) pour le Computer Chess de Mattel, depuis votre ROM
vintage-about-exechess = Programme de Philidor Software pour l'Executive Chess de SciSys, depuis votre ROM
vintage-about-tchess = Programme Electronic Chess de Tryom, depuis votre ROM
vintage-about-chesstrvi = Programme de Philidor Software pour le Chess Intercontinental Traveler de SciSys, depuis votre ROM
vintage-about-nmicro = Programme Micro Chess de Novag, depuis votre ROM
vintage-about-nmicro2 = Programme de Heuristic Software pour le Novag Micro II, depuis votre ROM
vintage-about-mephisto = Programme de Thomas Nitsche et Elmar Henne pour le premier Mephisto, depuis votre ROM
vintage-about-mephistoa = Programme de Thomas Nitsche et Elmar Henne pour le premier Mephisto, deuxième jeu de ROM, depuis votre ROM
vintage-about-mephisto1x = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto 1X, depuis votre ROM
vintage-about-mephisto2 = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto II, depuis votre ROM
vintage-about-mephisto2a = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto II, jeu de ROM 2, depuis votre ROM
vintage-about-mephisto2b = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto II, jeu de ROM 3, depuis votre ROM
vintage-about-mephistoe2o = Programme de Thomas Nitsche et Elmar Henne pour le premier Mephisto ESB II, depuis votre ROM
vintage-about-mephistoe2 = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto ESB II (échiquier ESB 6000), depuis votre ROM
vintage-about-mephistoe2a = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto ESB II, jeu de ROM 2, depuis votre ROM
vintage-about-mephistoj = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto Junior, depuis votre ROM
vintage-about-mephisto3 = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto III, sur son échiquier ESB 6000, depuis votre ROM
vintage-about-mephisto3a = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto III, jeu de ROM 2, depuis votre ROM
vintage-about-mephisto3b = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto III, jeu de ROM 3, depuis votre ROM
vintage-about-mephisto3c = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto III, jeu de ROM 4, depuis votre ROM
vintage-about-mephisto3d = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto III, jeu de ROM 5, depuis votre ROM
vintage-about-mm1 = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto MM I modulaire, depuis votre ROM
vintage-about-mm1a = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto MM I modulaire, version A, depuis votre ROM
vintage-about-mmirage = Programme de Thomas Nitsche et Elmar Henne pour le Mephisto Mirage, depuis votre ROM
vintage-about-miniscc = Programme de Ron Nelson pour le Fidelity Mini Sensory Chess Challenger (version MCS-48), depuis votre ROM
vintage-about-miniscco = Programme de Ron Nelson pour le Fidelity Mini Sensory Chess Challenger (version Z8), depuis votre ROM
vintage-about-cac_z8 = Programme de Ron Nelson pour le Fidelity Mini Sensory · Challenger Advanced Chess (version Z8), depuis votre ROM
vintage-about-cbo_z8 = Programme de Ron Nelson pour le Fidelity Mini Sensory · Challenger Book Openings (version Z8), depuis votre ROM
vintage-about-classica = Programme de Ron Nelson pour le Fidelity Classic (modèle CC8), depuis votre ROM
vintage-about-classic = Programme de Ron Nelson pour le Fidelity Classic (modèle 6079), aussi celui du Gambit, depuis votre ROM
vintage-about-gambitv = Programme de Ron Nelson pour le Fidelity Gambit Voice, depuis votre ROM
vintage-about-feldo = Programme de Ron Nelson pour le Fidelity Eldorado Chess Challenger, fabriqué par CXG, depuis votre ROM
vintage-about-im01 = Programme de l'Elektronika IM-01 soviétique de Svetlana, depuis votre ROM
vintage-about-im01t = Programme amélioré de l'Elektronika IM-01T de Svetlana, depuis votre ROM
vintage-about-im05 = Programme de l'Elektronika IM-05 de Svetlana, depuis votre ROM
vintage-about-debutm = Programme Mirage de Vladimir Rybinkin pour le Debut-M d'Energopribor, depuis votre ROM
vintage-about-diogenes501 = Programme DOS de Jörg Burwitz avec sa bibliothèque d’ouvertures, depuis votre archive
vintage-about-rex230 = Programme DOS de Larry Kaufman et Don Dailey, depuis votre archive
vintage-about-zarkov304 = Programme DOS de John Stanback, depuis votre archive
vintage-about-psion213 = Programme DOS de Richard Lang, depuis votre archive
vintage-about-sargon5 = Programme DOS de Dan et Kathe Spracklen, depuis votre archive
vintage-about-battle = Programme DOS d’Interplay, depuis votre archive
vintage-about-battle4000 = { vintage-about-battle }
vintage-about-kgambit = Programme DOS de Heuristic Software, depuis votre archive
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
vintage-about-rebel12 = Programme DOS d’Ed Schröder, depuis votre archive
vintage-about-cstal = Programme DOS de Chris Whittington, depuis votre archive
vintage-about-tascbase = Programme DOS de Johan de Koning, depuis votre archive
vintage-about-gideon = Programme DOS d’Ed Schröder, depuis votre archive
vintage-about-mchess171 = Programme DOS de Marty Hirsch, depuis votre archive
vintage-about-cm2100 = Programme DOS de The Software Toolworks, depuis votre archive
vintage-about-mcp5 = Programme DOS de Marty Hirsch, depuis votre archive
vintage-about-tiger10 = Programme DOS de Christophe Théron, depuis votre archive
vintage-about-nimzo35 = Programme DOS de Chrilly Donninger, depuis votre archive
vintage-about-zeus31 = Programme DOS de Gerardo Castaño, depuis votre archive
vintage-about-wchess105 = Programme DOS de David Kittinger, depuis votre archive
vintage-about-comet = Programme DOS d’Ulrich Türke, depuis votre archive
vintage-about-kallisto2 = Programme DOS de Bart Weststrate, depuis votre archive
vintage-about-socrates95 = Programme DOS de Don Dailey & Larry Kaufman, depuis votre archive
vintage-about-fritz2 = Programme DOS de Frans Morsch, depuis votre archive
vintage-about-fritz3 = Programme DOS de Frans Morsch, depuis votre archive
vintage-about-kchess12 = Ark Angles a diffusé K-Chess de Rob McDonell en shareware en Australie. Ces éditions DOS jouent à une seconde par coup sans la bibliothèque d’ouvertures facultative.
vintage-about-kchess15 = { vintage-about-kchess12 }
vintage-about-kchess20 = { vintage-about-kchess12 }
vintage-about-kchess22 = { vintage-about-kchess12 }
vintage-about-siberian106 = Eugene Nalimov a diffusé Siberian Chess en shareware. FemtoChess règle la cadence à 60 coups en cinq minutes et désactive le jeu aléatoire et le calcul pendant votre tour.
vintage-about-siberian201 = { vintage-about-siberian106 }
vintage-about-siberian215 = { vintage-about-siberian106 }
vintage-about-wappler = En Autriche, Thomas Mally a écrit Wappler pour DOS. FemtoChess utilise l’édition allemande et demande un coup avec la touche Échap après deux secondes de temps émulé.
vintage-about-chess88 = Dans Chess88 de Don Berg, les flèches déplacent le curseur depuis le roi. Suppr prend la pièce et Inser la pose. FemtoChess envoie ces touches au niveau un.
vintage-about-mychess = David Kittinger a écrit MyChess. Roy Gillogly a conçu l’affichage de cette édition pour IBM PC. FemtoChess utilise la version haute résolution au niveau un.
vintage-about-power53 = PowerChess était diffusé en shareware sous DOS. La version 5.3 utilise les touches de fonction pour changer de camp et régler le temps par coup. Dans la version 6.0, ces commandes se trouvent dans le menu Play.
vintage-about-power60 = { vintage-about-power53 }
vintage-about-ychess108 = En 1995, Roman Antonczyk invitait les joueurs de YChess pour DOS à lui envoyer une carte postale. Le programme permet de saisir les coordonnées des coups au clavier ou de sélectionner les cases avec le curseur.
vintage-about-ychess109 = { vintage-about-ychess108 }
vintage-about-ychess110 = { vintage-about-ychess108 }
vintage-about-chessfiz14 = Andreas Herrmann a écrit ChessFiz en Turbo Pascal. Il calcule deux demi-coups sans bibliothèque d’ouvertures.
vintage-about-chessfiz16 = { vintage-about-chessfiz14 }
vintage-about-now100 = Le partagiciel DOS de Mark Lefler joue à une profondeur de deux demi-coups sans bibliothèque d’ouvertures.
vintage-about-nova100 = Nova Chess de Thomas Starke se joue à la souris. FemtoChess règle la profondeur de calcul à deux demi-coups.
vintage-about-nova111 = { vintage-about-nova100 }
vintage-about-nova112 = { vintage-about-nova100 }
vintage-about-edchess202 = EdChess utilise sa bibliothèque d’ouvertures et joue en moyenne en cinq secondes par coup. Il ne réfléchit pas pendant le tour adverse.
vintage-about-edchess230 = { vintage-about-edchess202 }
vintage-about-edchess3 = { vintage-about-edchess202 }
vintage-about-bluebush = Bluebush joue au premier de ses huit niveaux, Novice.
vintage-about-cyrus = Cyrus joue au niveau 1 avec ses bibliothèques d’ouvertures.
vintage-about-kstalker = KnightStalker est l’édition américaine de Fritz 1, de Frans Morsch.
vintage-about-mephadv = Mephisto Advantage utilise le moteur d’Ed Schröder et la bibliothèque d’ouvertures MEPH.
vintage-about-patzer = Patzer de Roland Pfister utilise sa bibliothèque d’ouvertures et ses tables de finales.
vintage-about-spoc = SPOC joue au niveau 1. Son interface d’origine utilise les flèches pour sélectionner les deux cases.
vintage-about-bftc = Affrontez BFTC Trainer de Richard Lang, le moteur fourni avec les leçons.
vintage-about-mirage174 = Mirage 17.40 utilise sa propre bibliothèque d’ouvertures au niveau trois minutes.
vintage-about-gandalf21 = Gandalf 2.1 pour DOS, de Steen Suurballe, inclut une base de parties.
vintage-about-diep140 = Vincent Diepeveen a engagé cette version de Diep au championnat ouvert des Pays-Bas d’échecs sur ordinateur.
vintage-about-vchess = Virtua Chess de Titus, édition DOS de 1995. L’ordinateur peut jouer avec les blancs ou les noirs.
vintage-about-phil1360 = Philidor de David Broughton joue en mode blitz à une seconde par coup. Il ne réfléchit pas pendant le tour de son adversaire.
vintage-about-phil1420 = { vintage-about-phil1360 }
vintage-about-phil1502 = { vintage-about-phil1360 }
vintage-about-wcc87 = World Class Chess de Softcorp Software est sorti en 1987. L’échiquier pivote pour que le joueur ait toujours ses pièces en bas.
vintage-about-quest31 = { vintage-about-fritz3 }
vintage-about-hiarcs71 = Programme DOS de Mark Uniacke, depuis votre archive
vintage-about-hiarcs6 = Programme DOS de Mark Uniacke, depuis votre archive
vintage-about-hiarcs3 = Programme DOS de Mark Uniacke, depuis votre archive
vintage-about-isichess25 = Programme DOS de Gerd Isenberg, depuis votre archive
vintage-about-genius1 = Programme DOS de Richard Lang, depuis votre archive
vintage-about-genius5 = Programme DOS de Richard Lang, depuis votre archive
vintage-about-genius3 = Programme DOS de Richard Lang, depuis votre archive
vintage-about-centaur3 = Programme DOS de Viktor Vikhrev, depuis votre archive
vintage-about-colossus = Programme DOS de Martin Bryant, depuis votre archive
vintage-about-hiarcs1 = Programme DOS de Mark Uniacke, depuis votre archive
vintage-about-nero53 = Programme DOS de Jari Huikari, depuis votre archive
vintage-about-chesskng = Programme d'échecs du Chess King de poche d'I-Star, depuis votre ROM
vintage-about-cc1 = Programme de Ron Nelson pour le Fidelity Chess Challenger, le premier ordinateur d'échecs vendu, depuis votre ROM
vintage-about-cc1x = Programme de Ron Nelson pour le Fidelity Chess Challenger 1 (affichage modifié des coordonnées), depuis votre ROM
vintage-about-cc3 = Programme de Ron Nelson pour le Fidelity Chess Challenger amélioré (3 niveaux), depuis votre ROM
vintage-about-cc10a = Premier programme de Ron Nelson pour le Fidelity Chess Challenger « 10 », depuis votre ROM
vintage-about-cc10 = Programme de Ron Nelson pour le Fidelity Chess Challenger « 10 » (modèle CCX, rév. B), depuis votre ROM
vintage-about-cc10c = Programme de Ron Nelson pour le Fidelity Chess Challenger UCC10 (10 niveaux), depuis votre ROM
vintage-about-cc7a = Programme de Ron Nelson pour le Fidelity Chess Challenger « 7 » (révision B), depuis votre ROM
vintage-about-vcca = Programme de Ron Nelson pour le Fidelity Voice Chess Challenger, sa première ROM (sans la voix), depuis votre ROM
vintage-about-vcc = Programme de Ron Nelson pour le Fidelity Voice Chess Challenger (sans la voix), depuis votre ROM
vintage-about-cc7 = Programme de Ron Nelson pour le Fidelity Chess Challenger « 7 », depuis votre ROM
vintage-about-avcc = Programme de Ron Nelson pour le Fidelity Advanced Voice Chess Challenger (sans la voix), depuis votre ROM
vintage-about-fscc8 = Programme de Ron Nelson pour le Fidelity Sensory Chess Challenger « 8 », le premier échiquier sensitif, depuis votre ROM
vintage-about-vsc = Programme de Ron Nelson pour le Fidelity Voice Sensory Chess Challenger (sans la voix), depuis votre ROM
vintage-about-sc2a = Programme du Chess Challenger 10 C de Fidelity, adapté pour le Schachcomputer SC 2 de la RDA, sa première ROM, depuis votre ROM
vintage-about-sc2 = Programme du Chess Challenger 10 C de Fidelity, adapté pour le Schachcomputer SC 2 de la RDA (rév. E), depuis votre ROM
vintage-about-regence = Cyrus de Richard Lang pour La Régence de France Double R, depuis votre ROM
vintage-about-chessmsta = Programme de Rüdiger Worbs et Dieter Schultze pour le Chess-Master de la RDA, sur son premier modèle (2,46 MHz), depuis votre ROM
vintage-about-chessmst = Programme de Rüdiger Worbs et Dieter Schultze pour le Chess-Master de la RDA, depuis votre ROM
vintage-about-chessmstdm = Programme de Rüdiger Worbs et Dieter Schultze pour le Chess-Master Diamond de la RDA, depuis votre ROM
vintage-about-lc80e = SC-80 sur la version export du micro-ordinateur pédagogique LC 80
vintage-about-poly880s = Programme d’échecs SC 1 pour le Poly-Computer 880
vintage-about-slc1a = SC 1 v2, le second programme du kit SLC 1
vintage-about-slc1 = Kit Schach- und Lerncomputer SLC 1 de Dieter Scheuschner, avec le programme du Sensory Chess Challenger 8, depuis votre ROM
vintage-about-ch2001 = Cyrus de Richard Lang pour le Chess 2001 de Newcrest (CXG), depuis votre ROM
vintage-about-savant = MyChess de David Kittinger pour le Novag Savant, depuis votre ROM
vintage-about-savant2 = MyChess de David Kittinger pour le Novag Savant II, avec son livre d'ouvertures plus grand, depuis votre ROM
vintage-about-robotadv = MyChess de David Kittinger pour le Novag Chess Robot Adversary, qui joue ses coups avec son bras robot, depuis votre ROM
vintage-about-avrmax = micro-Max de H.G. Muller sur l'AVR-Max Chess Computer d'Elektor, depuis votre ROM
vintage-about-avrmaxg = micro-Max de H.G. Muller sur l'AVR-Max-Schachzwerg d'Elektor (en allemand), depuis votre ROM
vintage-about-atm18mcc = micro-Max de H.G. Muller sur l'ATM18 Mini Chess Computer d'Elektor, depuis votre ROM
vintage-about-cc2schach = micro-Max de H.G. Muller sur le CC2-Schachzwerg d'Elektor (en allemand), depuis votre ROM
vintage-about-smchess = Programme de Mark Taylor pour le SciSys Mini Chess, depuis votre ROM
vintage-about-tschess = Programme de Mark Taylor pour le SciSys Travel Sensor Chess, depuis votre ROM
vintage-about-strong = Programme de Julio Kaplan et Craig Barnes pour le SciSys Sensor Chess (Strong Play), depuis votre ROM
vintage-about-csss = Programme de Julio Kaplan et Craig Barnes pour le SciSys Sensor Chess (Classical Style Super Strong), depuis votre ROM
vintage-about-hmss = Programme de Julio Kaplan et Craig Barnes pour le SciSys Sensor Chess (Hyper Modern Super Strong), depuis votre ROM
vintage-about-fscc6 = Programme de Ron Nelson pour le Fidelity Sensory Chess Challenger 6, depuis votre ROM
vintage-about-cac = Programme de Ron Nelson pour le Fidelity Mini Sensory II (Challenger Advanced Chess), depuis votre ROM
vintage-about-compan3 = Programme de Julio Kaplan et Craig Barnes pour le SciSys Kasparov Companion III, depuis votre ROM
vintage-about-tmate = Programme de Julio Kaplan et Craig Barnes pour le Saitek Kasparov Team-Mate, depuis votre ROM
vintage-about-scpchess = CXG Sensor Computachess, depuis votre ROM
vintage-about-scpchessa = CXG Sensor Computachess, depuis votre ROM
vintage-about-ch3008 = CXG Chess 3008, depuis votre ROM
vintage-about-master = Chess King Master, depuis votre ROM
vintage-about-excal = Mephisto Excalibur, depuis votre ROM
vintage-about-excaltm = Mephisto Excalibur WCCC, depuis votre ROM
vintage-about-boris25 = Applied Concepts GGM Boris 2.5, depuis votre ROM
vintage-about-morphy = Applied Concepts GGM Morphy, depuis votre ROM
vintage-about-sandy = Applied Concepts GGM Sandy, depuis votre ROM
vintage-about-steinitz = Applied Concepts GGM Steinitz, depuis votre ROM
vintage-about-chess = BREA Intellect-02 (3 niveaux), depuis votre ROM
vintage-about-chess2 = BREA Intellect-02 (4 niveaux), depuis votre ROM
vintage-about-kblitz = Saitek Kasparov Blitz, depuis votre ROM
vintage-about-kblitza = Saitek Kasparov Blitz (première version), depuis votre ROM
vintage-about-kblitzx = Saitek Kasparov Blitz X, depuis votre ROM
vintage-about-kblitzxa = Saitek Kasparov Blitz X (première version), depuis votre ROM
vintage-about-prisma = Saitek Kasparov Prisma, depuis votre ROM
vintage-about-gk2000a = Saitek Kasparov GK 2000, depuis votre ROM
vintage-about-gk2100 = Saitek Kasparov GK 2100, depuis votre ROM
vintage-about-gk2000 = Saitek Kasparov GK 2000, depuis votre ROM
vintage-about-centurion = Saitek Kasparov Centurion, depuis votre ROM
vintage-about-cougar = Saitek Kasparov Cougar, depuis votre ROM
vintage-about-tatraina = Saitek Turbo Advanced Trainer, depuis votre ROM
vintage-about-tatrain = Saitek Turbo Advanced Trainer, depuis votre ROM
vintage-about-chessac = Saitek Kasparov Chess Academy, depuis votre ROM
vintage-about-schachak = Mephisto Schachakademie, depuis votre ROM
vintage-about-mm6 = Mephisto MM VI, depuis votre ROM
vintage-about-sapphire = Novag Sapphire, depuis votre ROM
vintage-about-sapphire2 = Novag Sapphire II, depuis votre ROM
vintage-about-diamond = Novag Diamond, depuis votre ROM
vintage-about-diamond2 = Novag Diamond II, depuis votre ROM
vintage-about-zircon2 = Novag Zircon II, depuis votre ROM
vintage-about-emerclp = Novag Emerald Classic Plus, depuis votre ROM
vintage-about-obsidian = Novag Obsidian, depuis votre ROM
vintage-about-ivanto = Excalibur Ivan the Terrible, depuis votre ROM
vintage-about-ivant = Excalibur Ivan the Terrible, depuis votre ROM
vintage-about-igor = Excalibur Igor, depuis votre ROM
vintage-about-egrandmas = Excalibur Grandmaster, depuis votre ROM
vintage-about-slegend = CXG Sphinx Legend, depuis votre ROM
vintage-about-kchala = Krypton Challenge, depuis votre ROM
vintage-about-kchal = Krypton Challenge, depuis votre ROM
vintage-about-regency = Krypton Regency, depuis votre ROM
vintage-about-cpchess2 = CXG Computachess II, depuis votre ROM
vintage-about-pchess = CXG Pocketchess, depuis votre ROM
vintage-about-electrio = SciSys Electronic Trio, depuis votre ROM
vintage-about-mk12 = SciSys Kasparov Mk 12, depuis votre ROM
vintage-about-pmicrodx = Chess King Pocket Micro De-Luxe, depuis votre ROM
vintage-about-sdiamond = Novag Star Diamond, depuis votre ROM
vintage-about-ssapphire = Novag Star Sapphire, depuis votre ROM
vintage-about-fcc20 = Tasc The Final ChessCard 2.0 (G65SC02, 5 MHz), depuis votre ROM
vintage-about-fcc36 = Tasc The Final ChessCard 3.6 (G65SC02, 5 MHz), depuis votre ROM
vintage-about-fcc10 = Tasc The Final ChessCard 1.0 (G65SC02, 5 MHz), depuis votre ROM
vintage-about-fcc15 = Tasc The Final ChessCard 1.5 (G65SC02, 5 MHz), depuis votre ROM
vintage-about-sjunior = CXG Sphinx Junior, depuis votre ROM
vintage-about-sroyal = CXG Sphinx Royal, depuis votre ROM
vintage-about-granada = CXG Sphinx Granada, depuis votre ROM
vintage-about-supra = CXG Sphinx Supra, depuis votre ROM
vintage-about-osa_maestroa = Saitek Maestro A1 (Galileo, OSA), depuis votre ROM
vintage-about-osa_maestro = Saitek Maestro D1 (Galileo, OSA), depuis votre ROM
vintage-about-osa_maestroa2 = Saitek Maestro A2 (Galileo, OSA), depuis votre ROM
vintage-about-osa_maestrob1 = Saitek Maestro B1 (Galileo, OSA), depuis votre ROM
vintage-about-osa_maestrob2 = Saitek Maestro B2 (Galileo, OSA), depuis votre ROM
vintage-about-osa_maestrob3 = Saitek Maestro B3 (Galileo, OSA), depuis votre ROM
vintage-about-osa_maestroc1 = Saitek Maestro C1 (Galileo, OSA), depuis votre ROM
vintage-about-osa_maestroc2 = Saitek Maestro C2 (Galileo, OSA), depuis votre ROM
vintage-about-osa_maestroc3 = Saitek Maestro C3 (Galileo, OSA), depuis votre ROM
vintage-about-osa_maestrod2 = Saitek Maestro D2 (Galileo, OSA), depuis votre ROM
vintage-about-osa_maestrodp = Saitek Maestro D+ (Galileo, OSA), depuis votre ROM
vintage-about-osa_maestrodpp = Saitek Maestro D++ (Galileo, OSA), depuis votre ROM
vintage-about-osa_analystb = Saitek Analyst B (Renaissance, OSA), depuis votre ROM
vintage-about-osa_analystc1 = Saitek Analyst C1 (Galileo, OSA), depuis votre ROM
vintage-about-osa_analystc2 = Saitek Analyst C2 (Galileo, OSA), depuis votre ROM
vintage-about-osa_analystc3 = Saitek Analyst C3 (Galileo, OSA), depuis votre ROM
vintage-about-osa_analystd1 = Saitek Analyst D1 (Galileo, OSA), depuis votre ROM
vintage-about-osa_analyst = Saitek Analyst D2 (Galileo, OSA), depuis votre ROM
vintage-about-osa_analystdp = Saitek Analyst D+ (Galileo, OSA), depuis votre ROM
vintage-about-osa_analystdpp = Saitek Analyst D++ (Galileo, OSA), depuis votre ROM
vintage-about-osa_bforce = Saitek Brute Force (Galileo, OSA), depuis votre ROM
vintage-about-osa_sparc = Saitek Kasparov SPARC 518 (Galileo, OSA), depuis votre ROM
vintage-about-osa_sparc512a = Saitek Kasparov SPARC 512A (Galileo, OSA), depuis votre ROM
vintage-about-risc2500 = Saitek RISC 2500 1.04 (ARM2), depuis votre ROM
vintage-about-risc2500a = Saitek RISC 2500 1.03 (ARM2), depuis votre ROM
vintage-about-montreux = Mephisto Montreux (ARM2), depuis votre ROM
vintage-about-chessm31 = Tasc ChessMachine DR (ARM2), The King 2.2, depuis votre disquette
vintage-about-tascr30 = Tasc R30 King 2.50 (ARM60), depuis votre ROM
vintage-about-tascr30a = Tasc R30 King 2.20 (ARM60), depuis votre ROM
vintage-about-tascr30b = Tasc R30 King 2.23 (ARM60), depuis votre ROM
vintage-about-tascr30g = Tasc R30 Gideon (ARM60), depuis votre ROM
vintage-about-tascr40 = Tasc R40 King 2.50 (ARM60, 40 MHz), depuis votre ROM
vintage-about-tascr40a = Tasc R40 King 2.20 (ARM60, 40 MHz), depuis votre ROM
vintage-about-tascr40b = Tasc R40 King 2.23 (ARM60, 40 MHz), depuis votre ROM
vintage-about-tascr40g = Tasc R40 Gideon (ARM60, 40 MHz), depuis votre ROM
vintage-about-mrisc = Mephisto RISC 1.2 (ARM2), depuis votre ROM
vintage-about-mrisca = Mephisto RISC 1.0 (ARM2), depuis votre ROM
vintage-about-mrisc2 = Mephisto RISC II (ARM2), depuis votre ROM
vintage-about-turochamp = Machine de papier de Turing et Champernowne : pour débutants

## The time zones' cities, by their IANA names (Europe/Paris: city-europe-paris).
## A language may use its own names for them: Munich, München; Vienna, Vienne, Wien.

city-europe-amsterdam = Amsterdam
city-europe-andorra = Andorre
city-europe-athens = Athènes
city-atlantic-azores = Açores
city-europe-belgrade = Belgrade
city-europe-berlin = Berlin
city-europe-bratislava = Bratislava
city-europe-brussels = Bruxelles
city-europe-bucharest = Bucarest
city-europe-budapest = Budapest
city-atlantic-canary = Canaries
city-europe-chisinau = Chişinău
city-europe-copenhagen = Copenhague
city-europe-dublin = Dublin
city-europe-gibraltar = Gibraltar
city-europe-helsinki = Helsinki
city-europe-istanbul = Istanbul
city-europe-kaliningrad = Kaliningrad
city-europe-kyiv = Kyiv
city-europe-lisbon = Lisbonne
city-europe-ljubljana = Ljubljana
city-europe-london = Londres
city-europe-luxembourg = Luxembourg
city-europe-madrid = Madrid
city-europe-malta = Malte
city-europe-minsk = Minsk
city-europe-monaco = Monaco
city-europe-moscow = Moscou
city-asia-nicosia = Nicosie
city-europe-oslo = Oslo
city-europe-paris = Paris
city-europe-podgorica = Podgorica
city-europe-prague = Prague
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
city-europe-vienna = Vienne
city-europe-vilnius = Vilnius
city-europe-warsaw = Varsovie
city-europe-zagreb = Zagreb
city-europe-zurich = Zurich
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
city-america-havana = La Havane
city-america-jamaica = Jamaïque
city-america-la-paz = La Paz
city-america-lima = Lima
city-america-los-angeles = Los Angeles
city-america-mexico-city = Mexico
city-america-montevideo = Montevideo
city-america-new-york = New York
city-america-panama = Panama
city-america-phoenix = Phoenix
city-america-puerto-rico = Porto Rico
city-america-regina = Regina
city-america-santiago = Santiago
city-america-santo-domingo = Saint-Domingue
city-america-sao-paulo = São Paulo
city-america-st-johns = Saint-Jean de Terre-Neuve
city-america-tijuana = Tijuana
city-america-toronto = Toronto
city-america-vancouver = Vancouver
city-america-winnipeg = Winnipeg
city-asia-almaty = Almaty
city-asia-amman = Amman
city-asia-baghdad = Bagdad
city-asia-baku = Bakou
city-asia-bangkok = Bangkok
city-asia-beirut = Beyrouth
city-asia-colombo = Colombo
city-asia-dhaka = Dacca
city-asia-dubai = Dubaï
city-asia-ho-chi-minh = Hô Chi Minh-Ville
city-asia-hong-kong = Hong Kong
city-asia-jakarta = Jakarta
city-asia-jerusalem = Jérusalem
city-asia-kabul = Kaboul
city-asia-karachi = Karachi
city-asia-kathmandu = Katmandou
city-asia-kolkata = Calcutta
city-asia-kuala-lumpur = Kuala Lumpur
city-asia-manila = Manille
city-asia-novosibirsk = Novossibirsk
city-asia-qatar = Qatar
city-asia-riyadh = Riyad
city-asia-seoul = Séoul
city-asia-shanghai = Shanghai
city-asia-singapore = Singapour
city-asia-taipei = Taipei
city-asia-tashkent = Tachkent
city-asia-tbilisi = Tbilissi
city-asia-tehran = Téhéran
city-asia-tokyo = Tokyo
city-asia-ulaanbaatar = Oulan-Bator
city-asia-vladivostok = Vladivostok
city-asia-yangon = Rangoun
city-asia-yekaterinburg = Iekaterinbourg
city-asia-yerevan = Erevan
city-africa-abidjan = Abidjan
city-africa-accra = Accra
city-australia-adelaide = Adélaïde
city-africa-algiers = Alger
city-pacific-auckland = Auckland
city-australia-brisbane = Brisbane
city-africa-cairo = Le Caire
city-africa-casablanca = Casablanca
city-africa-dakar = Dakar
city-australia-darwin = Darwin
city-pacific-fiji = Fidji
city-australia-hobart = Hobart
city-pacific-honolulu = Honolulu
city-africa-johannesburg = Johannesburg
city-africa-lagos = Lagos
city-indian-mauritius = Maurice
city-australia-melbourne = Melbourne
city-africa-nairobi = Nairobi
city-pacific-noumea = Nouméa
city-australia-perth = Perth
city-indian-reunion = La Réunion
city-australia-sydney = Sydney
city-pacific-tahiti = Tahiti
city-africa-tunis = Tunis
city-etc-utc = UTC

palette-green = Vert
palette-slate = Ardoise
palette-walnut = Noyer

local-player = Joueur local
player-locked = Terminez l’activité
temporary-guest = Sans sauvegarde
player-active = Actif
player-loading = Chargement…

share-title = Envoi sur Lichess
share-ask = Demander à la fin
share-always = Toujours
broadcast-sign-in = Autoriser la diffusion
broadcast-scope = Se reconnecter et autoriser la modification des études Lichess ?
broadcast-live = Diffusion Lichess
broadcast-warning = Les noms et les coups seront visibles par toute personne ayant le lien.
broadcast-start = Diffuser
broadcast-stop = Arrêter la diffusion
share-includes = Noms et notes du tuteur inclus
share-enable = Envoyer les prochaines parties automatiquement ?
share-warning = Toute personne ayant le lien pourra lire les noms et les notes du tuteur.
share-confirm = Envoyer sur Lichess ?
share-send = Envoyer
share-sending = Envoi…
share-sent = Partie envoyée
share-invalid = Choisissez une partie locale terminée.
share-unavailable = Lecture de la partie impossible.
share-not-saved = Impossible de mémoriser le choix d’envoi.
share-moves = { $n } coups
vintage-about-cmking05o = ChessMachine DR The King 0.5 (June) (ARM), depuis votre ROM
vintage-about-cmking05 = ChessMachine DR The King 0.5 (ARM), depuis votre ROM
vintage-about-cmking10 = ChessMachine DR The King 1.0 (ARM), depuis votre ROM
vintage-about-cmking20 = ChessMachine DR The King 2.0 (ARM), depuis votre ROM
vintage-about-cmking220 = ChessMachine DR The King 2.20 (ARM), depuis votre ROM
vintage-about-cmking254 = ChessMachine DR The King 2.54 (ARM), depuis votre ROM
vintage-about-cmtking220 = ChessMachine DR The King 2.20 Tasc R30 (ARM), depuis votre ROM
vintage-about-cmtking223 = ChessMachine DR The King 2.23 Tasc R30 (ARM), depuis votre ROM
vintage-about-cmtking250 = ChessMachine DR The King 2.50 Tasc R30 (ARM), depuis votre ROM
vintage-about-cmsrisc103 = ChessMachine DR The King 1.99 Saitek RISC 2500 1.03 (ARM), depuis votre ROM
vintage-about-cmsrisc104 = ChessMachine DR The King 1.99 Saitek RISC 2500 1.04 (ARM), depuis votre ROM
vintage-about-cmmontreux = ChessMachine DR The King 2.1 Mephisto Montreux (ARM), depuis votre ROM
vintage-about-cmmrisc0 = ChessMachine DR Rebel 0.20 Mephisto RISC 1.0 (ARM), depuis votre ROM
vintage-about-cmmrisc1 = ChessMachine DR Rebel 0.21 Mephisto RISC 1.2 (ARM), depuis votre ROM
vintage-about-cmmrisc2 = ChessMachine DR Rebel 2.31 Mephisto RISC II (ARM), depuis votre ROM
vintage-about-cmgideon17 = ChessMachine DR Gideon 1.7 (ARM), depuis votre ROM
vintage-about-cmgideon21 = ChessMachine DR Gideon 2.1 (ARM), depuis votre ROM
vintage-about-cmgide21n = ChessMachine DR Gideon 2.1+ (1 MiB) (ARM), depuis votre ROM
vintage-about-cmgideon30 = ChessMachine DR Gideon 3.0 (ARM), depuis votre ROM
vintage-about-cmgideon31 = ChessMachine DR Gideon 3.1 Madrid (ARM), depuis votre ROM
vintage-about-c7010 = Videopac C7010 Chess Module (Z80), depuis votre ROM
vintage-about-vicsarg2 = VIC-20 Sargon II (6502), depuis votre ROM
vintage-about-a8chess = Atari 800 Chess (6502), depuis votre ROM
vintage-about-a8comp = Atari 800 Computer Chess (6502), depuis votre ROM
vintage-about-schach = Channel F Schach (F8), depuis votre ROM
vintage-about-zx1k = ZX81 1K ZX Chess (Z80), depuis votre ROM
vintage-about-zx1ks = ZX81 1K ZX Chess (Sinclair) (Z80), depuis votre ROM
vintage-about-supchesss = ZX81 Super Chess (Softsync) (Z80), depuis votre ROM
vintage-about-supchess = ZX81 Super Chess (Z80), depuis votre ROM
vintage-about-aqchess = Aquarius Chess (Z80), depuis votre ROM
vintage-about-zxchess1 = ZX81 ZX Chess I (Z80), depuis votre ROM
vintage-about-zxchess2i = ZX81 ZX Chess II (I.P.S.) (Z80), depuis votre ROM
vintage-about-zxchess2im = ZX81 ZX Chess II (Improved) (Z80), depuis votre ROM
vintage-about-zxchess2 = ZX81 ZX Chess II (Z80), depuis votre ROM
vintage-about-zxchess = ZX81 Chess (Z80), depuis votre ROM
vintage-about-zxchessmg = ZX81 Chess (Mikro-Gen) (Z80), depuis votre ROM
vintage-about-zxchessmgo = ZX81 Chess (Orange) (Z80), depuis votre ROM
vintage-about-zxchesstx = ZX81 Chess (Timex) (Z80), depuis votre ROM
vintage-about-zxchessty = ZX81 Chess (Typed) (Z80), depuis votre ROM
vintage-about-spechess = ZX Spectrum Chess (Z80), depuis votre ROM
vintage-about-m5chess = Sord M5 Masterchess (Z80), depuis votre ROM
vintage-about-msxchess = MSX Computer Chess (Z80), depuis votre ROM
vintage-about-segachss = Master System Sega Chess (Z80), depuis votre ROM
vintage-about-comchess = Atari 2600 Computer Chess (prototype) (6502), depuis votre ROM
vintage-about-videochs = Atari 2600 Video Chess (6502), depuis votre ROM
vintage-about-videochse = Atari 2600 Video Chess (PAL) (6502), depuis votre ROM
vintage-about-videochse1 = Atari 2600 Video Chess (PAL, set 2) (6502), depuis votre ROM
