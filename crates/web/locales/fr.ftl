### FemtoChess Web's texts in French, one line each. `node tools/web/locales.mjs` makes the
### page's modules from them, with those it takes from the device's own texts (crates/i18n).

## Words used on many views
previous-move = Coup précédent
next-move = Coup suivant
toggle-favourite = Ajouter aux favoris ou retirer
test-voice = Tester la voix
starting-position = Position initiale
chessboard = Échiquier
empty-square = Case vide

back = Retour
next = Suivant
edit = Modifier
delete = Supprimer
save = Enregistrer
save-a-copy = Enregistrer une copie
search = Rechercher
select = Sélectionner
import = Importer
download = Télécharger
preview = Aperçu
unavailable = Indisponible
this-browser = Ce navigateur
on-device = Sur l’appareil
changes-saved = Modifications enregistrées
try-again = Réessayer
invalid-request = Fichier ou action non valide
wins-draws-losses = Victoires / nulles / défaites
evaluation-for-white = Évaluation pour les Blancs
opening = Ouverture
position = Position
side = Couleur
player = Joueur
game-over = Partie terminée
invalid-position = Position illégale
board-busy = Attendez que l’échiquier soit libre
occupancy-only = Seules les cases occupées sont détectées. Vérifiez les pièces et leurs couleurs.
physical-board = Échiquier physique
board-disconnected = Échiquier déconnecté
keyboard-use = Jouer au clavier
keyboard-confirm = Saisir les coups ici et ignorer les mouvements sur le plateau physique ?
keyboard-active = Saisie au clavier
keyboard-notation = Votre coup · Nf3 ou g1f3
keyboard-play = Jouer
keyboard-return = Reprendre sur le plateau
keyboard-handover = La position physique doit correspondre à la partie. Reprendre sur le plateau ?
keyboard-mismatch = Replacez les pièces comme à l’écran, puis réessayez.
keyboard-illegal = Coup illégal. Utilisez la notation SAN ou les coordonnées.
calibrate-certabo = Certabo reconnaît les pièces. Placez-les en position initiale. Si vous avez des dames supplémentaires, posez-les en d3 et d6.
show-solution = Voir la solution
no-games = Aucune partie
random = Aléatoire

## Navigation
confirm-on-device = Confirmez sur la carte
local-engine = Moteur local
use-engine = Utiliser
refresh-connections = Actualiser les connexions

games = Parties
analyse = Analyser
train = Entraînement
vintage = Vintage
duel = Tournoi Vintage
duel-guest = Seul le temps de réflexion compte. En mode invité, quitter efface la progression.
duel-points = Points
duel-openings = Saisissez jusqu’à trois ouvertures, une par ligne en notation algébrique anglaise. Laissez vide pour partir du diagramme. Chaque ouverture se joue deux fois en inversant les couleurs. La comparaison utilise la première ligne.
duel-clock = Seul le temps de réflexion compte. Quitter met le match en pause. La progression reste dans ce navigateur pour ce joueur.
duel-flag = Temps écoulé
duel-resigns = Abandon
duel-limit = Nulle à la limite de coups
vintage-failure = Un moteur Vintage n’a pas pu calculer de coup légal. Aucun point attribué.
duel-discard = Supprimer le tournoi et ses parties enregistrées ?
duel-changed = Un autre onglet a modifié ce tournoi. Rouvrez-le.
results = Résultats

## Pairing and the connection

connect = Connexion
enter-pin = Saisissez le PIN affiché dans Réglages › FemtoChess Web.
connected = Connecté
access-ended = L’échiquier ne reconnaît plus ce navigateur. Associez-le de nouveau.
reader-title = Clés API en lecture seule
reader-warning = Utilisez un réseau local de confiance. HTTP n’est pas chiffré. Chaque clé reste valable jusqu’à sa révocation ou à l’arrêt de FemtoChess Web.
reader-library = Parties enregistrées (PGN)
reader-progress = Progression du joueur
reader-catalogue = Catalogue Vintage
reader-grant = Créer une clé
reader-revoke = Révoquer la clé
reader-secret = Copiez cette clé dans votre application. Elle ne s’affichera qu’une fois.
wrong-pin = PIN incorrect ou expiré
board-unreachable = L’échiquier ne répond pas
request-refused = L’échiquier ne peut pas le faire maintenant
no-answer = L’échiquier est occupé. Réessayez.
page-outdated = Cette page ne correspond pas à l’échiquier. Rechargez-la.
online-game = Impossible pendant une partie en ligne
phone-in-use = Une application de téléphone utilise l’échiquier
interrupted-game = Une partie interrompue attend votre réponse sur l’appareil
game-changed = La partie a changé entre-temps. Réessayez.
game-paused = Reprenez d’abord la partie
game-in-progress = Terminez d’abord la partie
not-on-this-device = Cet appareil ne permet pas cela
choice-gone = Ce choix n’est plus proposé. Rouvrez cette page.
missing-part = Un moteur, une voix ou un livre manque sur la carte
transfer-interrupted = Le transfert a été interrompu
no-card = Il n’y a pas de carte dans l’appareil
card-failed = La carte ne peut pas être lue ou écrite

## The live game

live-game = Partie en direct
phase-waiting = Placer les pièces
phase-turn = À vous de jouer
phase-thinking = Réflexion
phase-move = Coup à jouer
pause = Pause
resume = Reprendre
take-back = Reprendre le coup
move-now = Jouer maintenant
switch-sides = Changer de camp
flip = Retourner
clock = Pendule
scoresheet = Feuille de partie
spectator-link = Lien spectateur
invite-player = Inviter un joueur
invite-colour = Couleur de l’invité
invite-scope = Toute personne disposant du lien sur le réseau local peut jouer cette couleur jusqu’à la fin de l’invitation. Partagez-le en privé.
invite-link = Lien du joueur
invite-wait = En attente de l’échiquier
invite-stop = Terminer l’invitation
invite-confirm = Arrêter la partie et désactiver le lien du joueur ?
invite-ended = Cette invitation a pris fin.
broadcast-warning = Toute personne ayant le lien voit les noms et les coups. Arrêter laisse la partie publiée sur Lichess.
broadcast-delay = Délai (secondes)
broadcast-scope = Autoriser la modification des études Lichess
broadcast-request = Demander la diffusion
broadcast-starting = Création de la diffusion…
broadcast-failed = Échec de la diffusion. Consulte l’appareil.
invalid-broadcast = Choisis des noms de 3 à 80 caractères et un délai de 0 à 3600 secondes.
club = Tableau du club
club-table = Table
club-project = Projection / OBS
club-add = Ajouter un lien
club-info = Lecture seule. Ajoutez un lien spectateur par table. Échap ou un appui sur la projection permet de revenir.
club-invalid = Saisissez un lien spectateur local.
club-duplicate = Cette table figure déjà dans la liste.
club-limit = Retirez une table pour en ajouter une autre.
replay = Rejouer
replace-game = Remplacer la partie en cours ?

## A new game

opponent = Adversaire
level = Niveau
module = Module
auto = Auto
time-control = Cadence
tutor = Tuteur
mistakes = Erreurs
book = Livre
book-choice = Choix du coup
book-weighted = Tirage pondéré
book-highest = Poids le plus élevé
book-minimum = Part minimale
book-moves = Dernier coup du livre (Blancs et Noirs)
book-unlimited = Sans limite
book-scope = Maia et les machines anciennes jouent leurs propres ouvertures. Si aucun coup ne convient, le moteur calcule.
off = Désactivé
start = Commencer
duplicate = Dupliquer
save-on-device = Enregistrer sur l’appareil
profiles = Profils
name-already-used = Nom déjà utilisé
invalid-profile-name = Nom de profil invalide (24 caractères maximum)
profiles-changed = Les profils ont changé. Rouvrez Nouvelle partie.
too-many-profiles = L’appareil ne peut plus enregistrer de profils

## The library of games

collection = Collection
tags = Étiquettes
event = Événement
date = Date
place = Lieu
round = Ronde
main-line = Sans annotations
files = Fichiers
file-not-found = Ce fichier n’est plus sur la carte
file-too-large = Ce fichier est vide ou trop volumineux
file-exists = La carte contient déjà un fichier de ce nom
invalid-file-name = La carte n’accepte pas ce nom de fichier
invalid-games = Une partie de ce fichier est illisible
choose-a-file = Choisissez un fichier ou collez une partie

## Lichess

destination = Destination
lichess-link = Lien public vers une partie, une étude ou un chapitre
lichess-link-invalid = Lien Lichess non valide
lichess-private = Contenu privé ou indisponible sur Lichess
lichess-too-long = Limite d’import Lichess dépassée
lichess-busy = Lichess limite les requêtes. Réessayez dans une minute.
lichess-unreachable = Connexion à Lichess impossible
no-moves = Aucun coup
games-only = Parties uniquement
not-a-repertoire = Répertoire incompatible. Essayez Parties.
chapter = Chapitre

## A replayed game and its analysis

end = Fin
play-from-here = Jouer d’ici
move-time = Temps du coup
guess-move = Deviner le prochain coup
guess-notation = Coup · Nf3 ou g1f3
guess-other = Coup légal. Un autre coup a été joué.
guess-illegal = Coup illégal dans cette position.
guess-piece = Main et Cerveau · Indiquer la pièce
mark-diagram = Annoter et partager
lesson-title = Diagramme partagé
lesson-share = Partager le diagramme
lesson-stop = Arrêter le partage
lesson-audience = Toute personne disposant du lien spectateur peut voir la position et les annotations pendant deux minutes. Partagez à nouveau pour les actualiser.
lesson-shared = Diagramme partagé.
lesson-stopped = Diagramme retiré.
mark-example = Case ou flèche · e4 ou e2e4
mark-toggle = Ajouter ou retirer
analyse-game = Analyser la partie
cancel-analysis = Annuler l’analyse
resume-analysis = Reprendre l’analyse
analysis-stopped = Analyse arrêtée
analysis-complete = Analyse terminée
analysing = Analyse en cours…
turning-points = Tournants de la partie
alternative = Alternative
analysis-too-long = Analyse limitée à 512 demi-coups
no-analysis-engine = Le moteur d’analyse n’est pas sur la carte
analysis-ended = L’échiquier a mis fin à cette analyse
invalid-moves = Ces coups ne peuvent pas être rejoués
add-to-training = Ajouter à l’entraînement

## The position editor

setup = Placer les pièces
live = Direct
copy-fen = Copier la FEN
fen-copied = FEN copiée
copy-fen-by-hand = Copiez la FEN sélectionnée.
import-fen-first = Importez d’abord la FEN.
finish-editing = Sélectionnez Jouer pour terminer le placement.
clear-board = Vider l’échiquier
photo-import = Importer un diagramme
photo-local = PNG ou JPEG jusqu’à 12 Mio. La photo reste dans ce navigateur.
photo-invalid = Choisissez une image PNG ou JPEG lisible.
photo-size = Utilisez une image de 96 pixels de côté minimum et 24 mégapixels maximum.
photo-frame = Utilisez le plateau entier ou indiquez les quatre coins dans le sens horaire en partant du coin supérieur gauche
photo-corners = Vérifiez les coins et leur ordre.
photo-reset = Réinitialiser les coins
photo-check = Confirmer la case
photo-review = Vérifiez les pièces et l’orientation. Réglez le trait et les droits de roque dans l’éditeur.
photo-edit = Ouvrir l’éditeur
en-passant = En passant
guide-placement = Guider le placement
pause-to-set-up = Mettre la partie en pause pour placer les pièces ?
board-matches = Placement correct
explore-variations = Explorer les variantes
save-as-puzzle = Créer un problème
analyse-on-device = Analyser sur l’appareil

## Variations

pause-to-explore = Suspendre la partie pour explorer les variantes ?
return-to-game = Retour à la partie
arrows = Flèches
clear-arrows = Effacer les flèches
no-analysis-available = Analyse indisponible
variation-limit-reached = Limite de variantes atteinte
compare-moves = Comparer les coups
compare-engines = Comparer les moteurs
engine-sharing = Choisis les ordinateurs appairés qui recevront la position et les coups. Ils analysent à tour de rôle.
engine-pair = Associe un autre ordinateur dans les réglages de l’appareil pour comparer les moteurs.
engine-arrow = Afficher cette variante sur l’échiquier
engine-queued = En attente
maia-elo = Elo de Maia
played-games = Parties jouées
all-ratings = Tous les classements
same-elo-band = Même tranche Elo
move = Coup
played = Joué
outside-the-selection = Hors sélection

## The player's own openings

my-games = Mes parties
personal-opening-explorer = Mes ouvertures
opening-tree = Base d’ouvertures
first-departure = Premier écart
small-sample = Petit échantillon
top-eight-moves = Les huit coups les plus joués
index-limit-reached = Limite d’indexation atteinte
skipped = Ignorées
leave-exploration = Quitter l’exploration et reprendre la partie ?
search-by-player = Rechercher par joueur

## The repertoire editor

new-repertoire = Nouveau répertoire
edit-repertoire = Modifier le répertoire
add-a-branch = Jouez un coup pour ajouter une variante
make-main-line = Définir comme ligne principale
missing-replies = Réponses manquantes
comment = Commentaire
discard-changes = Abandonner les modifications ?
update-repertoire = Mettre à jour ce répertoire ?
delete-moves = Supprimer ce coup et ses suites ?
start-on-board = Commencer l’entraînement sur l’échiquier ?
follow-the-board = Suivez les indications de l’échiquier
repertoire-changed = Échec de la mise à jour. Rechargez ou enregistrez une copie.
unsupported-start = Position de départ non prise en charge
repertoire-too-long = Répertoire trop long pour l’échiquier
invalid-comment = Commentaire non valide
play-a-move-first = Jouez d’abord un coup
duplicate-variation = Variante en double

## Training

new-player = Nouveau joueur
to-review = À revoir
solved = Résolus
correct = Correct
repeat-missed = Revoir les erreurs
training-empty = Importez une partie commentée par le tuteur ou ajoutez les tournants d’une partie analysée.
no-exercises = Aucun exercice
exercise-limit-reached = Limite d’exercices atteinte
player-limit-reached = Limite de joueurs atteinte
could-not-save-progress = Enregistrement de la progression impossible
on-screen = À l’écran
check-move = Vérifier le coup
play-then-check = Jouez votre coup, puis vérifiez-le.
reply = Réponse
restore-board = Rétablissez la position avant de reprendre la partie.

## Puzzles

puzzles = Exercices
puzzle-collections = Collections de problèmes
my-puzzles = Mes problèmes
teacher-import = Charger la ROM du Novag Chess Teacher
teacher-not-found = Le fichier choisi ne contient pas la ROM du Chess Teacher.
teacher-invalid = Impossible de lire les exercices du Chess Teacher.
new-puzzle = Nouveau problème
goal = Objectif
find-the-move = Trouver le coup
win = Gagner
defend = Défendre
endgames = Finales
solution = Solution
solution-help = Saisissez les coups des deux camps et terminez par votre coup. 21 demi-coups maximum.
invalid-solution = Solution incorrecte
already-in-collection = Déjà dans la collection
delete-puzzle = Supprimer ce problème ?
start-session = Commencer la séance
resume-session = Reprendre la séance
replace-session = Remplacer la séance enregistrée ?
discard = Abandonner
discard-session = Abandonner la séance ?
session-length = Nombre de problèmes
scheduled-start = Début prévu
schedule = Planifier
choose-future-time = Choisissez une date et une heure futures

## Results

rated-games = Parties comptabilisées
rating = Classement
provisional = Provisoire
failed = Échoués
streak = Série en cours
unknown-date = Date inconnue
assistance = Aides
assisted = Avec aide
unassisted = Sans aide
unknown = Non renseigné
engine = Moteur
unfinished = Inachevées
errors-per-game = Erreurs signalées par partie
annotated-games = Parties annotées

## The vintage collection
loading-programs = Chargement des ordinateurs d’échecs…
processor = Processeur
rom-builtin = Intégré
rom-complete = ROM complètes
rom-incomplete = ROM incomplètes ou endommagées
rom-missing = ROM absentes

installed = Installés
verify-item = Vérifier
item-unchecked = Non vérifié
item-verified = Conforme
item-repair = Réparation proposée dans la mise à jour
item-unreadable = Lecture impossible
favourites = Favoris
share-cid = Communiquer ce CID et ce chemin à gateway.pinata.cloud ?
rom-link-help = Pour vérifier le CID ou utiliser WebTorrent, passez par l’installateur HTTPS puis importez le ZIP ici.
rom-link-invalid = Saisissez un lien HTTPS ou une adresse IPFS
rom-direct = Importer le lien sur l’appareil
rom-direct-confirm = Télécharger cette archive HTTPS sur la carte SD et installer tous les lots complets ? Les lots existants seront conservés.
download-failed = Ce fichier n’a pas pu être téléchargé

## Settings and updates

sound = Son
speech-phone = Sur ce téléphone
speech-enable = Annoncer les coups
speech-loading = Chargement de la voix…
speech-card = Utiliser la voix de la carte SD
speech-index = L’index vocal est incomplet ou invalide. Vérifiez la voix sur la carte SD.
speech-card-failed = Lecture de la voix SD impossible. Décochez l’option pour utiliser une voix locale.
speech-volume = Volume
speech-preview = Écouter un exemple
speech-handover = Annoncer les coups sur ce téléphone uniquement
speech-local = La voix est locale à cet onglet. Après l’essai, gardez la page visible. L’échiquier garde ses signaux sonores et reprend les annonces en cinq secondes si la connexion se coupe.
speech-handover-failed = Impossible de transférer les annonces. L’échiquier conserve sa voix.
speech-unavailable = Aucune voix locale en français. Utilisez le son de l’échiquier.
speech-failed = Lecture impossible. Réactivez les annonces ou utilisez le son de l’échiquier.
say-short = petit roque
say-long = grand roque
say-takes = prend
say-mate = échec et mat
say-check = échec
essential = Essentiel
diagnostics = Diagnostic
open-on-device = Ouvrir sur l’appareil
confirm-restart = Confirmez le redémarrage sur l’appareil.
update-refused = Vérifiez la sélection actuelle et réessayez.

## Backup

backup = Sauvegarde
backup-contents = Parties, répertoires, profils, étiquettes et modifications des en-têtes.
include-in-zip = Inclure dans le ZIP
device-settings-and-progress = Réglages et progression
personal-roms = ROM personnelles
optional-files = Cochez les ajouts souhaités hors partie.
zip-is-private = Gardez ce ZIP non chiffré privé. Utilisez un réseau de confiance.
download-zip = Télécharger le ZIP
restore = Restaurer
restored = Restaurés
not-restored = Non restaurés
new-files = Nouveaux fichiers
identical = Identiques
conflicts = Conflits
contents = Contenu
restore-keeps = Les fichiers et les modifications locales existants sont conservés.
invalid-backup = Ce ZIP n’est pas une sauvegarde FemtoChess
invalid-record = Ces réglages ou résultats sont illisibles
invalid-rom = Ces puces ne sont pas celles de cette ROM

player-locked = Terminez l’activité
temporary-guest = Sans sauvegarde
player-active = Actif
player-loading = Chargement…
local-players = Joueurs locaux
rename-player = Renommer
select-player = Choisissez un joueur sur la carte ou ici.
guest-temporary = Les parties et les progrès de l’invité ne sont pas conservés.
player-changed = Le joueur actif a changé. Réessayez.
invalid-player-name = Choisissez un autre nom de 32 caractères maximum.
visitor-no-library = L’invité temporaire n’a pas de bibliothèque.
player-failed = Impossible de charger ou d’enregistrer le joueur.
