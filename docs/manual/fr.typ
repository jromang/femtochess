#import "layout.typ": *
#show: manual.with("fr", "Guide de prise en main")

= Préparer l’échiquier
#lead[Si FemtoChess est déjà installé et la carte prête, passez à l’étape 3. Vous pouvez jouer en local sans connexion Internet.]

#step(1, [Réunir le matériel])[
  Prévoyez un CoreP4X, un câble USB-C pour les données, un échiquier électronique compatible avec son câble USB, une carte microSD en FAT32 ou exFAT et un lecteur de cartes. L’échiquier, la carte et les câbles sont vendus séparément.

  Le module C6 fournit le Wi-Fi et le Bluetooth. Pour une connexion filaire, branchez un câble réseau sur la prise Ethernet.
]
#step(2, [Installer le logiciel et préparer la carte])[
  Sur un ordinateur, ouvrez #installer dans Chrome ou Edge. Branchez le CoreP4X sur son port *USB-C de débogage*. Lancez l’installation de FemtoChess et sélectionnez le port série.

  Insérez la carte dans le lecteur de l’ordinateur. Choisissez les moteurs, les livres d’ouvertures et les voix dans l’installateur. Sélectionnez la racine de la carte. Attendez la fin de la copie avant de l’éjecter.
]
#step(3, [Brancher l’échiquier])[
  CoreP4X éteint, insérez la carte. Branchez l’échiquier sur le port *USB-A hôte*, puis alimentez le CoreP4X par USB-C. Attendez l’écran d’accueil. Le premier inventaire d’une grande collection peut prendre du temps.
]
#note[*Déjà équipé ?* Une réinstallation par USB efface les réglages. Pour changer de version, utilisez *Réglages → Mises à jour*. Avant de réinstaller, sauvegardez vos parties et vos réglages.]

#pagebreak()
= Jouer une première partie
#lead[Placez les pièces en position initiale, les blancs devant vous pour jouer les blancs. Inversez toute la position pour jouer les noirs.]

#screen("engine-move", "Les noirs répondent en avançant le pion e7 en e6.")[
  == Jouer les deux coups
  Jouez sur l’échiquier et attendez la réponse. Ici, après votre coup *e4*, Turochamp répond *e6*. Déplacez le pion noir de e7 en e6. La flèche indique le trajet. Sur les échiquiers équipés de voyants, les deux cases s’allument.
]
#screen("fix-the-board", "Replacez le cavalier blanc de d5 en g1.")[
  == Corriger la position
  Suivez les indications à côté du diagramme. Ici, libérez d5 et remettez le cavalier blanc en g1. La partie reprend dès que les pièces sont à leur place. En local, les pendules s’arrêtent le temps de la correction.
]
== Reprendre un coup
Tant que la réponse s’affiche, *Reprendre mon coup* annule votre dernier coup. À votre tour, choisissez *Reprise* et suivez les indications. Vous pouvez aussi rétablir une position antérieure de la partie sur l’échiquier.

#note[*Attention à la pendule.* En local, vous avez le temps de jouer la réponse annoncée. En ligne, votre pendule peut déjà tourner. Débrancher l’échiquier ne suspend pas une partie en ligne.]

#pagebreak()
= Choisir sa façon de jouer
#screen("new-game", "Écran Partie avec Turochamp dans la rubrique Rétro.")[
  == Nouvelle partie
  Touchez *Jouer* à l’accueil ou *Nouvelle partie* en cours de jeu. Réglez le niveau Elo de *Maia* avec − et +, choisissez *Gaia* pour un jeu plus fort ou une machine *Rétro*. *Duo* permet de jouer à deux. Choisissez votre couleur ou le disque bicolore pour un tirage au sort, puis *Jouer*.
]
== Régler la pendule ou partir d’un diagramme
Avec Maia ou Gaia, touchez *Pendule*. En 15+10, chaque camp dispose de 15 minutes et gagne 10 secondes par coup. *Autre* permet de définir sa cadence. Certaines machines rétro ont leurs propres niveaux.

Pour partir d’un diagramme, choisissez *Position*. Disposez les pièces sur l’échiquier, indiquez le camp au trait et vérifiez les droits de roque à l’écran avant de commencer.

== Jouer avec une application mobile
Ouvrez *Appli mobile*. Dans une application compatible, recherchez un DGT Pegasus en Bluetooth LE. L’application dirige la partie. Jouez vos coups sur l’échiquier.

== Jouer sur Lichess
Pour le Wi-Fi, scannez le code dans *Réglages → Wi-Fi*. Connectez le téléphone au même réseau. Touchez *En ligne*, scannez le code de connexion et autorisez FemtoChess sur Lichess. Cherchez une partie, acceptez un défi ou jouez contre l’ordinateur.

#note[En ligne, les conseils du moteur et le tuteur sont désactivés. Gardez la connexion et jouez rapidement les coups adverses.]

#pagebreak()
= Réglages et dépannage
== Commander avec les pièces
En position initiale, ajoutez une dame noire sur une case de a3 à h3 pour choisir l’un des huit premiers livres d’ouvertures. Vérifiez le nom affiché, puis retirez la dame supplémentaire. Le choix du livre figure aussi dans *Réglages*.

== Sons et voix
Dans *Réglages → Sons*, choisissez le volume et une voix de la carte. Écoutez les deux camps, l’adversaire seul ou jouez en silence. Avec *Commandes vocales*, vous pouvez poser des questions à voix haute. Si l’échiquier est connecté, jouez avec les pièces.

== L’échiquier n’est pas détecté
Vérifiez son alimentation et le câble de données USB. Rebranchez-le sur le port USB-A. Attendez la connexion et replacez les pièces indiquées à l’écran. Si une partie locale a été interrompue, choisissez de la reprendre et rétablissez la position.

== Le téléphone n’ouvre pas FemtoChess Web
Utilisez le même réseau privé de confiance sur les deux appareils. Activez le service dans *Réglages → FemtoChess Web*. Scannez le code QR ou saisissez l’adresse affichée et le code à dix caractères. Gardez l’onglet ouvert. Pour associer un autre navigateur, désactivez puis réactivez le service.

== Sauvegarder et mettre à jour
Les parties sont sur la carte au format PGN. Copiez-les avant de changer de carte. Avec l’alimentation et le réseau branchés, ouvrez *Réglages → Mises à jour*. Vérifiez les versions proposées pour le logiciel et la carte, puis confirmez votre choix.

#note[Aide et échiquiers compatibles · #link(site + "docs/")[Documentation FemtoChess]]
#licence[Les moteurs, livres et voix ont leurs propres licences.]
