#!/usr/bin/env python3
"""The recording guides of the voice commands (#104), a page a language: `guides/<code>.md`.

    python3 guides.py          # writes them, and what the web page shows
    python3 guides.py --check  # fails if one is not up to date

The web page that records (`tools/installer/voice/`) has the same lines: `lines.json` there.

Every guide has the same parts, line for line, so that a recording is known by its language, its
part and its list. The moves of lists A to D are drawn from a fixed seed: in each list every file
letter comes three times (once as a radio word) and so does every digit.
"""

import json
import random
import sys
from pathlib import Path
from typing import Any

# Where the volunteers come forward; the recordings go in the private message they get there.
FORUM = "https://femtochess.discourse.group/"
PAGE = "https://jromang.github.io/femtochess/voice/"
LINES = Path(__file__).parent.parent / "installer/voice/lines.json"
FILES = "abcdefgh"
RADIO = ["Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel"]
LISTS = "ABCD"
# In each list: the piece of each move (None a pawn), and whether it takes.
PLAIN = [
    ("N", 0),
    ("N", 1),
    ("B", 0),
    ("B", 1),
    ("R", 0),
    ("R", 1),
    ("Q", 0),
    ("Q", 1),
    ("K", 0),
    ("K", 1),
    (None, 0),
    (None, 0),
    (None, 0),
    (None, 0),
    ("N", 0),
    ("B", 0),
]
SPELT = [("N", 0), ("N", 1), ("B", 0), ("R", 1), ("Q", 0), ("K", 0), (None, 0), (None, 0)]


def squares(rng: random.Random) -> list[tuple[tuple[str | None, int], tuple[str, str]]]:
    """24 squares, the last eight for the radio words; the pawns' are where a push can end."""
    kinds = PLAIN + SPELT
    while True:
        files = list(FILES * 2)
        rng.shuffle(files)
        spelt = list(FILES)
        rng.shuffle(spelt)
        digits = list("12345678" * 3)
        rng.shuffle(digits)
        found = list(zip(files + spelt, digits))
        pawns = [d for (piece, _), (_, d) in zip(kinds, found) if piece is None]
        if len(set(found)) == 24 and all(d in "34567" for d in pawns):
            return list(zip(kinds, found))


def moves(lang: dict[str, Any], letter: str) -> list[str]:
    rng = random.Random(f"femtochess-104-{letter}")
    lines = []
    for i, ((piece, takes), (file, digit)) in enumerate(squares(rng)):
        spelt = i >= len(PLAIN)
        square = f"{RADIO[FILES.index(file)]} {digit}" if spelt else file + digit
        name = lang["pieces"][piece] if piece else ""
        lines.append(" ".join(w for w in (name, lang["takes"] if takes else "", square) if w))
    rng.shuffle(lines)
    return lines


def words(lang: dict[str, Any]) -> list[list[str]]:
    return [
        [lang["pieces"][k] for k in "KQRBNP"],
        list(FILES),
        RADIO,
        list("12345678"),
        [lang["takes"], lang["check"], "Femto"],
    ]


def page_lines() -> str:
    """What the web page shows: the lines, the parts' names and the agreement."""
    return (
        json.dumps(
            {
                code: {
                    "title": lang["title"],
                    "intro": lang["intro"],
                    "parts": [part[0] for part in lang["parts"]],
                    "digits": lang["digits"].split(),
                    "words": [word for row in words(lang) for word in row],
                    "commands": lang["commands"],
                    "lists": {letter: moves(lang, letter) for letter in LISTS},
                    "femto": lang["femto"],
                    "talk": lang["talk"],
                    "agreement": lang["agree"][2:-1],
                }
                for code, lang in LANGS.items()
            },
            ensure_ascii=False,
            indent=1,
        )
        + "\n"
    )


def guide(code: str) -> str:
    lang = LANGS[code]

    def numbered(lines: list[str], first: int) -> str:
        return "\n".join(f"{first + i}. {line}" for i, line in enumerate(lines))

    out = [f"# {lang['title']}", "", lang["intro"], ""]
    out += [lang["page"].replace("{page}", f"{PAGE}?lang={code}"), ""]
    out += [f"## {lang['before'][0]}", ""] + [f"- {x}" for x in lang["before"][1:]] + [""]
    out += [f"## {lang['how'][0]}", ""] + [f"- {x}" for x in lang["how"][1:]] + [""]
    heads = lang["parts"]
    out += [f"## {heads[0][0]}", "", heads[0][1], ""]
    out += ["\n\n".join("> " + " · ".join(row) for row in words(lang)), ""]
    out += [f"## {heads[1][0]}", "", heads[1][1], "", numbered(lang["commands"], 1), ""]
    n = len(lang["commands"])
    out += [f"## {heads[2][0]}", "", heads[2][1], ""]
    for letter in LISTS:
        out += [f"### {lang['list']} {letter}", "", numbered(moves(lang, letter), n + 1), ""]
    n += len(PLAIN) + len(SPELT)
    out += [f"## {heads[3][0]}", "", heads[3][1], "", numbered(lang["femto"], n + 1), ""]
    out += [f"## {heads[4][0]}", "", heads[4][1], "", "> " + lang["talk"], ""]
    out += [f"## {heads[5][0]}", "", heads[5][1], ""]
    send = [x.replace("{code}", code).replace("{forum}", FORUM) for x in lang["send"]]
    out += [f"## {send[0]}", "", send[1], ""] + [f"- {x}" for x in send[2:-1]] + ["", send[-1], ""]
    agree = lang["agree"]
    out += [f"## {agree[0]}", "", agree[1], ""] + [f"> {x}\n>" for x in agree[2:-2]]
    out += [f"> {agree[-2]}", "", agree[-1], ""]
    return "\n".join(out)


LANGS: dict[str, dict[str, Any]] = {
    "en": {
        "title": "Lend your voice to FemtoChess",
        "intro": "FemtoChess will understand moves and commands spoken aloud. To learn, and above all to be tested, it needs real voices: yours, with your accent and your usual way of speaking. It takes about ten minutes, with a phone. You do not need to be a good chess player.",
        "page": "**The easiest way is the [web page]({page})**: it shows each line, records it and makes the file to send. This guide is for those who prefer their phone's voice recorder.",
        "digits": "one two three four five six seven eight",
        "before": [
            "Before you start",
            "Choose a quiet room, without music or television.",
            "Use your phone's voice recorder. If its settings offer a quality, take the best one, except WAV, whose files are too large for the forum; turn off any noise reduction.",
            "Put the phone on the table, 30 to 50 cm from you, as a chess computer would be. Do not hold it.",
            "Turn on airplane mode, so that no call cuts the recording.",
            "Record a few words and listen to them: they must be clear.",
        ],
        "how": [
            "How to read",
            "**One recording for each part**: six in all.",
            "Speak as you would to someone across the board: neither slowly nor loudly.",
            "Leave about **two seconds of silence** between two lines.",
            "Do not read the line numbers.",
            'Say the letters and the digits as in your language: "f3" is "f three".',
            "A mistake? Pause, read the line again and go on. Do not start over.",
        ],
        "parts": [
            ("Part 1: words", "One word at a time, with a short pause at each dot."),
            (
                "Part 2: special moves and commands",
                "One line at a time, as to someone across the board.",
            ),
            (
                "Part 3: moves",
                'Read **one list only**: the one you were given, else the one you like. "Foxtrot 3" is said "foxtrot three".',
            ),
            ("Part 4: Femto", '"Femto" will wake the device up.'),
            (
                "Part 5: a text",
                "Read it as if you were telling it to a friend. It teaches the device when **not** to answer.",
            ),
            ("Part 6: silence", "Record 20 seconds of the room, without speaking or moving."),
        ],
        "list": "List",
        "pieces": dict(K="king", Q="queen", R="rook", B="bishop", N="knight", P="pawn"),
        "takes": "takes",
        "check": "check",
        "commands": [
            "castles kingside",
            "castles queenside",
            "e8, promotes to queen",
            "knight g f3",
            "rook 1 e2, check",
            "yes",
            "no",
            "hint",
            "take back",
            "move now",
            "repeat",
            "draw",
            "I resign",
            "cancel",
            "how much time do I have?",
            "where is the queen?",
            "what was the last move?",
            "new game",
            "give me a hint",
            "let me take that move back",
        ],
        "femto": [
            "Femto",
            "Femto",
            "Femto",
            "Hey Femto",
            "Hey Femto",
            "Femto, knight f3",
            "Femto, hint",
            "Femto, take back",
            "Hey Femto, e4",
            "Hey Femto, how much time do I have?",
        ],
        "talk": "Yesterday evening I played chess with my neighbour. He took my queen by the tenth move, and I thought the game was over. For a moment I wanted to give up, then I saw that his king had no way out. My daughter took a photo of the board. We looked like two phantoms bent over the table! He asked me for a hint, I said no, and we laughed about it. Tomorrow we play again, at eight, if he is on time.",
        "send": [
            "What to send",
            "Six files, named with the language, a nickname of your choice, and the part. For part 3, add the letter of your list:",
            "`{code}-nickname-1`, `{code}-nickname-2`, `{code}-nickname-3-A`, `{code}-nickname-4`, `{code}-nickname-5`, `{code}-nickname-6`",
            "with a few words: your region or accent, whether it is your mother tongue, your age group (under 13, 13 to 17, 18 to 59, 60 and over), your phone's model; and, only if you wish, whether you are a woman or a man",
            "and the agreement below.",
            'How to send them: on the [forum]({forum}), say in the topic "Lend your voice to FemtoChess" that you want to help, and in which language. You get a private message with the letter of your list: **reply to it with your files**. If you answer YES to the last line of the agreement, you may post them in the topic instead. Under 18: by private message only.',
        ],
        "agree": [
            "Your agreement",
            "Copy this text into your message, with your answer to the last line:",
            "I agree that my recordings are used to train and test the speech recognition of FemtoChess, a free chess program. The model made from them is distributed with it; the recordings are not.",
            "I can change my mind at any time: my recordings are then deleted, and the next model is made without them.",
            "My recordings may also be published under a free licence (CC BY 4.0), under my nickname, for other projects: YES / NO",
            "Under 18, a parent or guardian writes and sends this message. Thank you!",
        ],
    },
    "fr": {
        "title": "Prêtez votre voix à FemtoChess",
        "intro": "FemtoChess va comprendre les coups et les ordres dits à voix haute. Pour apprendre, et surtout pour être testé, il lui faut de vraies voix : la vôtre, avec votre accent et votre façon de parler. Il faut une dizaine de minutes et un téléphone. Pas besoin de bien jouer aux échecs.",
        "page": "**Le plus simple est la [page web]({page})** : elle affiche chaque ligne, l'enregistre et prépare le fichier à envoyer. Ce guide est pour ceux qui préfèrent le dictaphone de leur téléphone.",
        "digits": "un deux trois quatre cinq six sept huit",
        "before": [
            "Avant de commencer",
            "Choisissez une pièce calme, sans musique ni télévision.",
            "Utilisez le dictaphone de votre téléphone. S'il propose une qualité, prenez la meilleure, sauf le WAV, dont les fichiers sont trop gros pour le forum ; coupez la réduction de bruit.",
            "Posez le téléphone sur la table, à 30 à 50 cm de vous, comme le serait un ordinateur d'échecs. Ne le tenez pas en main.",
            "Passez en mode avion, pour qu'aucun appel ne coupe l'enregistrement.",
            "Enregistrez quelques mots et réécoutez-les : ils doivent être nets.",
        ],
        "how": [
            "Comment lire",
            "**Un enregistrement par partie** : six en tout.",
            "Parlez comme à quelqu'un assis en face de vous : ni lentement, ni fort.",
            "Laissez environ **deux secondes de silence** entre deux lignes.",
            "Ne lisez pas les numéros des lignes.",
            "Dites les lettres et les chiffres normalement : « f3 » se dit « f trois ».",
            "Une erreur ? Faites une pause, relisez la ligne et continuez. Ne recommencez pas tout.",
        ],
        "parts": [
            ("Partie 1 : les mots", "Un mot à la fois, avec une courte pause à chaque point."),
            (
                "Partie 2 : coups spéciaux et ordres",
                "Une ligne à la fois, comme à quelqu'un en face de vous.",
            ),
            (
                "Partie 3 : les coups",
                "Lisez **une seule liste** : celle qu'on vous a donnée, sinon celle de votre choix. « Foxtrot 3 » se dit « foxtrot trois ».",
            ),
            ("Partie 4 : Femto", "« Femto » servira à réveiller l'appareil."),
            (
                "Partie 5 : un texte",
                "Lisez-le comme si vous le racontiez à un ami. Il apprend à l'appareil quand **ne pas** répondre.",
            ),
            (
                "Partie 6 : le silence",
                "Enregistrez 20 secondes de la pièce, sans parler ni bouger.",
            ),
        ],
        "list": "Liste",
        "pieces": dict(K="roi", Q="dame", R="tour", B="fou", N="cavalier", P="pion"),
        "takes": "prend",
        "check": "échec",
        "commands": [
            "petit roque",
            "grand roque",
            "e8, promotion en dame",
            "cavalier g f3",
            "tour 1 e2, échec",
            "oui",
            "non",
            "indice",
            "reprends le coup",
            "joue maintenant",
            "répète",
            "nulle",
            "j'abandonne",
            "annule",
            "combien de temps il me reste ?",
            "où est la dame ?",
            "quel était le dernier coup ?",
            "nouvelle partie",
            "donne-moi un indice",
            "je voudrais reprendre mon coup",
        ],
        "femto": [
            "Femto",
            "Femto",
            "Femto",
            "Dis Femto",
            "Dis Femto",
            "Femto, cavalier f3",
            "Femto, indice",
            "Femto, reprends le coup",
            "Dis Femto, e4",
            "Dis Femto, combien de temps il me reste ?",
        ],
        "talk": "Hier soir, j'ai joué aux échecs avec mon voisin. Il a pris ma dame au dixième coup, et j'ai cru que la partie était finie. Un moment, j'ai voulu abandonner, puis j'ai vu que son roi ne pouvait plus sortir. Ma fille a fait une photo de l'échiquier. On aurait dit deux fantômes penchés sur la table ! Il m'a demandé un indice, j'ai dit non, et on a bien ri. Demain on rejoue, à huit heures, s'il est à l'heure.",
        "send": [
            "Ce qu'il faut envoyer",
            "Six fichiers, nommés avec la langue, un pseudonyme de votre choix et la partie. Pour la partie 3, ajoutez la lettre de votre liste :",
            "`{code}-pseudo-1`, `{code}-pseudo-2`, `{code}-pseudo-3-A`, `{code}-pseudo-4`, `{code}-pseudo-5`, `{code}-pseudo-6`",
            "avec quelques mots : votre région ou votre accent, si c'est votre langue maternelle, votre tranche d'âge (moins de 13 ans, 13 à 17, 18 à 59, 60 et plus), le modèle de votre téléphone ; et, seulement si vous le voulez, si vous êtes une femme ou un homme",
            "et l'accord ci-dessous.",
            "Comment les envoyer : sur le [forum]({forum}), dites dans le sujet « Lend your voice to FemtoChess » que vous voulez aider, et dans quelle langue. Vous recevez un message privé avec la lettre de votre liste : **répondez-y avec vos fichiers**. Si vous répondez OUI à la dernière ligne de l'accord, vous pouvez aussi les poster dans le sujet. Avant 18 ans : par message privé seulement.",
        ],
        "agree": [
            "Votre accord",
            "Recopiez ce texte dans votre message, avec votre réponse à la dernière ligne :",
            "J'accepte que mes enregistrements servent à entraîner et à tester la reconnaissance vocale de FemtoChess, un programme d'échecs libre. Le modèle qui en est tiré est distribué avec lui ; les enregistrements ne le sont pas.",
            "Je peux changer d'avis à tout moment : mes enregistrements sont alors effacés, et le modèle suivant est fait sans eux.",
            "Mes enregistrements peuvent aussi être publiés sous licence libre (CC BY 4.0), sous mon pseudonyme, pour d'autres projets : OUI / NON",
            "Avant 18 ans, c'est un parent ou un tuteur qui écrit et envoie ce message. Merci !",
        ],
    },
    "de": {
        "title": "Leihen Sie FemtoChess Ihre Stimme",
        "intro": "FemtoChess soll gesprochene Züge und Befehle verstehen. Zum Lernen und vor allem zum Testen braucht es echte Stimmen: Ihre, mit Ihrem Akzent und Ihrer Art zu sprechen. Es dauert etwa zehn Minuten, ein Handy genügt. Sie müssen nicht gut Schach spielen.",
        "page": "**Am einfachsten geht es mit der [Webseite]({page})**: Sie zeigt jede Zeile, nimmt sie auf und erstellt die Datei zum Verschicken. Diese Anleitung ist für alle, die lieber die Aufnahme-App ihres Handys benutzen.",
        "digits": "eins zwei drei vier fünf sechs sieben acht",
        "before": [
            "Bevor Sie anfangen",
            "Wählen Sie einen ruhigen Raum, ohne Musik oder Fernseher.",
            "Benutzen Sie die Aufnahme-App Ihres Handys. Lässt sich die Qualität einstellen, nehmen Sie die beste, nur nicht WAV: Diese Dateien sind zu groß für das Forum. Schalten Sie die Rauschunterdrückung aus.",
            "Legen Sie das Handy auf den Tisch, 30 bis 50 cm entfernt, so wie ein Schachcomputer stehen würde. Halten Sie es nicht in der Hand.",
            "Schalten Sie den Flugmodus ein, damit kein Anruf die Aufnahme unterbricht.",
            "Nehmen Sie ein paar Wörter auf und hören Sie sie an: Sie müssen deutlich sein.",
        ],
        "how": [
            "So lesen Sie",
            "**Eine Aufnahme pro Teil**: sechs insgesamt.",
            "Sprechen Sie wie mit jemandem, der Ihnen gegenübersitzt: weder langsam noch laut.",
            "Lassen Sie zwischen zwei Zeilen etwa **zwei Sekunden Stille**.",
            "Lesen Sie die Zeilennummern nicht mit.",
            "Sagen Sie Buchstaben und Ziffern ganz normal: „f3“ heißt „f drei“.",
            "Versprochen? Kurz warten, die Zeile noch einmal lesen und weitermachen. Nicht von vorn anfangen.",
        ],
        "parts": [
            (
                "Teil 1: Wörter",
                "Ein Wort nach dem anderen, mit einer kurzen Pause bei jedem Punkt.",
            ),
            (
                "Teil 2: besondere Züge und Befehle",
                "Eine Zeile nach der anderen, wie zu jemandem gegenüber.",
            ),
            (
                "Teil 3: Züge",
                "Lesen Sie **nur eine Liste**: die Ihnen genannte, sonst eine beliebige. „Foxtrot 3“ heißt „Foxtrot drei“.",
            ),
            ("Teil 4: Femto", "„Femto“ soll das Gerät aufwecken."),
            (
                "Teil 5: ein Text",
                "Lesen Sie ihn so, als würden Sie ihn einem Freund erzählen. Das Gerät lernt daraus, wann es **nicht** antworten soll.",
            ),
            (
                "Teil 6: Stille",
                "Nehmen Sie 20 Sekunden lang den Raum auf, ohne zu sprechen oder sich zu bewegen.",
            ),
        ],
        "list": "Liste",
        "pieces": dict(K="König", Q="Dame", R="Turm", B="Läufer", N="Springer", P="Bauer"),
        "takes": "schlägt",
        "check": "Schach",
        "commands": [
            "kurze Rochade",
            "lange Rochade",
            "e8, wird Dame",
            "Springer g f3",
            "Turm 1 e2, Schach",
            "ja",
            "nein",
            "Tipp",
            "Zug zurück",
            "zieh jetzt",
            "wiederhole",
            "Remis",
            "ich gebe auf",
            "abbrechen",
            "wie viel Zeit habe ich noch?",
            "wo steht die Dame?",
            "was war der letzte Zug?",
            "neue Partie",
            "gib mir einen Tipp",
            "ich möchte den Zug zurücknehmen",
        ],
        "femto": [
            "Femto",
            "Femto",
            "Femto",
            "Hey Femto",
            "Hey Femto",
            "Femto, Springer f3",
            "Femto, Tipp",
            "Femto, Zug zurück",
            "Hey Femto, e4",
            "Hey Femto, wie viel Zeit habe ich noch?",
        ],
        "talk": "Gestern Abend habe ich mit meinem Nachbarn Schach gespielt. Er nahm mir im zehnten Zug die Dame, und ich dachte, die Partie sei vorbei. Einen Moment lang wollte ich aufgeben, dann sah ich, dass sein König nicht mehr herauskam. Meine Tochter hat ein Foto vom Brett gemacht. Wir sahen aus wie zwei Phantome, über den Tisch gebeugt! Er bat mich um einen Tipp, ich sagte nein, und wir haben gelacht. Morgen spielen wir wieder, um acht, wenn er pünktlich ist.",
        "send": [
            "Was Sie schicken",
            "Sechs Dateien, benannt nach Sprache, einem Spitznamen Ihrer Wahl und Teil. Bei Teil 3 kommt der Buchstabe Ihrer Liste dazu:",
            "`{code}-spitzname-1`, `{code}-spitzname-2`, `{code}-spitzname-3-A`, `{code}-spitzname-4`, `{code}-spitzname-5`, `{code}-spitzname-6`",
            "dazu ein paar Angaben: Ihre Region oder Ihr Akzent, ob es Ihre Muttersprache ist, Ihre Altersgruppe (unter 13, 13 bis 17, 18 bis 59, ab 60), das Modell Ihres Handys; und nur, wenn Sie möchten, ob Sie eine Frau oder ein Mann sind",
            "und die Einwilligung unten.",
            "So schicken Sie sie: Schreiben Sie im [Forum]({forum}), im Thema „Lend your voice to FemtoChess“, dass Sie mithelfen möchten und in welcher Sprache. Sie bekommen eine private Nachricht mit dem Buchstaben Ihrer Liste: **Antworten Sie darauf mit Ihren Dateien**. Wenn Sie die letzte Zeile der Einwilligung mit JA beantworten, können Sie sie auch im Thema veröffentlichen. Unter 18: nur per privater Nachricht.",
        ],
        "agree": [
            "Ihre Einwilligung",
            "Kopieren Sie diesen Text in Ihre Nachricht, mit Ihrer Antwort in der letzten Zeile:",
            "Ich bin einverstanden, dass meine Aufnahmen zum Trainieren und Testen der Spracherkennung von FemtoChess, einem freien Schachprogramm, verwendet werden. Das daraus entstandene Modell wird mit dem Programm verbreitet, die Aufnahmen nicht.",
            "Ich kann es mir jederzeit anders überlegen: Meine Aufnahmen werden dann gelöscht, und das nächste Modell entsteht ohne sie.",
            "Meine Aufnahmen dürfen auch unter einer freien Lizenz (CC BY 4.0) und unter meinem Spitznamen für andere Projekte veröffentlicht werden: JA / NEIN",
            "Bei Personen unter 18 schreibt und schickt ein Elternteil oder Vormund diese Nachricht. Vielen Dank!",
        ],
    },
    "nl": {
        "title": "Leen uw stem aan FemtoChess",
        "intro": "FemtoChess gaat gesproken zetten en opdrachten begrijpen. Om te leren, en vooral om getest te worden, zijn echte stemmen nodig: die van u, met uw accent en uw manier van praten. Het duurt ongeveer tien minuten, met een telefoon. U hoeft niet goed te kunnen schaken.",
        "page": "**Het makkelijkst is de [webpagina]({page})**: die toont elke regel, neemt hem op en maakt het bestand om op te sturen. Deze handleiding is voor wie liever de recorder van zijn telefoon gebruikt.",
        "digits": "een twee drie vier vijf zes zeven acht",
        "before": [
            "Voordat u begint",
            "Kies een rustige kamer, zonder muziek of televisie.",
            "Gebruik de recorder van uw telefoon. Kunt u de kwaliteit kiezen, neem dan de beste, behalve WAV: die bestanden zijn te groot voor het forum. Zet ruisonderdrukking uit.",
            "Leg de telefoon op tafel, op 30 tot 50 cm afstand, zoals een schaakcomputer zou staan. Houd hem niet in de hand.",
            "Zet de vliegtuigstand aan, zodat geen telefoontje de opname onderbreekt.",
            "Neem een paar woorden op en luister ze terug: ze moeten duidelijk zijn.",
        ],
        "how": [
            "Hoe u leest",
            "**Eén opname per deel**: zes in totaal.",
            "Praat zoals tegen iemand die tegenover u zit: niet langzaam en niet hard.",
            "Laat ongeveer **twee seconden stilte** tussen twee regels.",
            "Lees de regelnummers niet voor.",
            'Zeg de letters en cijfers gewoon: "f3" is "f drie".',
            "Een fout? Wacht even, lees de regel opnieuw en ga door. Begin niet helemaal opnieuw.",
        ],
        "parts": [
            ("Deel 1: woorden", "Eén woord tegelijk, met een korte pauze bij elke punt."),
            (
                "Deel 2: bijzondere zetten en opdrachten",
                "Eén regel tegelijk, zoals tegen iemand tegenover u.",
            ),
            (
                "Deel 3: zetten",
                'Lees **maar één lijst**: de lijst die u kreeg, of anders een lijst naar keuze. "Foxtrot 3" is "foxtrot drie".',
            ),
            ("Deel 4: Femto", 'Met "Femto" wordt het apparaat wakker.'),
            (
                "Deel 5: een tekst",
                "Lees hem alsof u het aan een vriend vertelt. Zo leert het apparaat wanneer het **niet** moet antwoorden.",
            ),
            ("Deel 6: stilte", "Neem 20 seconden de kamer op, zonder te praten of te bewegen."),
        ],
        "list": "Lijst",
        "pieces": dict(K="koning", Q="dame", R="toren", B="loper", N="paard", P="pion"),
        "takes": "slaat",
        "check": "schaak",
        "commands": [
            "korte rokade",
            "lange rokade",
            "e8, promoveert tot dame",
            "paard g f3",
            "toren 1 e2, schaak",
            "ja",
            "nee",
            "tip",
            "zet terug",
            "speel nu",
            "herhaal",
            "remise",
            "ik geef op",
            "annuleer",
            "hoeveel tijd heb ik nog?",
            "waar staat de dame?",
            "wat was de laatste zet?",
            "nieuwe partij",
            "geef me een tip",
            "ik wil mijn zet terugnemen",
        ],
        "femto": [
            "Femto",
            "Femto",
            "Femto",
            "Hé Femto",
            "Hé Femto",
            "Femto, paard f3",
            "Femto, tip",
            "Femto, zet terug",
            "Hé Femto, e4",
            "Hé Femto, hoeveel tijd heb ik nog?",
        ],
        "talk": "Gisteravond heb ik met mijn buurman geschaakt. Hij pakte mijn dame bij de tiende zet, en ik dacht dat de partij voorbij was. Even wilde ik opgeven, toen zag ik dat zijn koning geen kant meer op kon. Mijn dochter maakte een foto van het bord. We leken wel twee fantomen, zo over de tafel gebogen! Hij vroeg me om een tip, ik zei nee, en we hebben erom gelachen. Morgen spelen we weer, om acht uur, als hij op tijd is.",
        "send": [
            "Wat u opstuurt",
            "Zes bestanden, met de taal, een bijnaam naar keuze en het deel in de naam. Voeg bij deel 3 de letter van uw lijst toe:",
            "`{code}-bijnaam-1`, `{code}-bijnaam-2`, `{code}-bijnaam-3-A`, `{code}-bijnaam-4`, `{code}-bijnaam-5`, `{code}-bijnaam-6`",
            "met een paar gegevens: uw streek of accent, of het uw moedertaal is, uw leeftijdsgroep (onder 13, 13 tot en met 17, 18 tot en met 59, 60 en ouder), het model van uw telefoon; en alleen als u dat wilt, of u een vrouw of een man bent",
            "en de toestemming hieronder.",
            'Zo stuurt u ze op: meld op het [forum]({forum}), in het onderwerp "Lend your voice to FemtoChess", dat u wilt helpen en in welke taal. U krijgt een privébericht met de letter van uw lijst: **antwoord daarop met uw bestanden**. Antwoordt u JA op de laatste regel van de toestemming, dan mag u ze ook in het onderwerp plaatsen. Onder de 18: alleen per privébericht.',
        ],
        "agree": [
            "Uw toestemming",
            "Kopieer deze tekst in uw bericht, met uw antwoord op de laatste regel:",
            "Ik ga ermee akkoord dat mijn opnamen worden gebruikt om de spraakherkenning van FemtoChess, een vrij schaakprogramma, te trainen en te testen. Het model dat ermee gemaakt wordt, wordt met het programma verspreid; de opnamen niet.",
            "Ik kan me altijd bedenken: mijn opnamen worden dan gewist, en het volgende model wordt zonder die opnamen gemaakt.",
            "Mijn opnamen mogen ook onder een vrije licentie (CC BY 4.0) en onder mijn bijnaam worden gepubliceerd, voor andere projecten: JA / NEE",
            "Onder de 18 schrijft en verstuurt een ouder of voogd dit bericht. Bedankt!",
        ],
    },
    "es": {
        "title": "Preste su voz a FemtoChess",
        "intro": "FemtoChess va a entender las jugadas y las órdenes dichas en voz alta. Para aprender, y sobre todo para ponerlo a prueba, hacen falta voces reales: la suya, con su acento y su forma de hablar. Se tarda unos diez minutos, con un teléfono. No hace falta jugar bien al ajedrez.",
        "page": "**Lo más fácil es la [página web]({page})**: muestra cada línea, la graba y prepara el archivo para enviar. Esta guía es para quien prefiera la grabadora de su teléfono.",
        "digits": "uno dos tres cuatro cinco seis siete ocho",
        "before": [
            "Antes de empezar",
            "Elija una habitación tranquila, sin música ni televisión.",
            "Use la grabadora de su teléfono. Si permite elegir la calidad, tome la mejor, salvo WAV, cuyos archivos son demasiado grandes para el foro; desactive la reducción de ruido.",
            "Deje el teléfono en la mesa, a entre 30 y 50 cm, como estaría un ordenador de ajedrez. No lo sostenga en la mano.",
            "Active el modo avión, para que ninguna llamada corte la grabación.",
            "Grabe unas palabras y escúchelas: deben oírse con claridad.",
        ],
        "how": [
            "Cómo leer",
            "**Una grabación por parte**: seis en total.",
            "Hable como a alguien sentado enfrente: ni despacio ni fuerte.",
            "Deje unos **dos segundos de silencio** entre dos líneas.",
            "No lea los números de las líneas.",
            "Diga las letras y las cifras con normalidad: «f3» es «efe tres».",
            "¿Un error? Haga una pausa, repita la línea y siga. No empiece de nuevo.",
        ],
        "parts": [
            ("Parte 1: palabras", "Una palabra cada vez, con una pausa corta en cada punto."),
            (
                "Parte 2: jugadas especiales y órdenes",
                "Una línea cada vez, como a alguien sentado enfrente.",
            ),
            (
                "Parte 3: jugadas",
                "Lea **una sola lista**: la que le hayan dado o, si no, la que prefiera. «Foxtrot 3» se dice «foxtrot tres».",
            ),
            ("Parte 4: Femto", "«Femto» servirá para despertar el aparato."),
            (
                "Parte 5: un texto",
                "Léalo como si se lo contara a un amigo. Enseña al aparato cuándo **no** debe responder.",
            ),
            ("Parte 6: silencio", "Grabe 20 segundos de la habitación, sin hablar ni moverse."),
        ],
        "list": "Lista",
        "pieces": dict(K="rey", Q="dama", R="torre", B="alfil", N="caballo", P="peón"),
        "takes": "toma",
        "check": "jaque",
        "commands": [
            "enroque corto",
            "enroque largo",
            "e8, corona dama",
            "caballo g f3",
            "torre 1 e2, jaque",
            "sí",
            "no",
            "pista",
            "deshacer la jugada",
            "juega ya",
            "repite",
            "tablas",
            "abandono",
            "cancelar",
            "¿cuánto tiempo me queda?",
            "¿dónde está la dama?",
            "¿cuál fue la última jugada?",
            "nueva partida",
            "dame una pista",
            "quiero deshacer mi jugada",
        ],
        "femto": [
            "Femto",
            "Femto",
            "Femto",
            "Oye Femto",
            "Oye Femto",
            "Femto, caballo f3",
            "Femto, pista",
            "Femto, deshacer la jugada",
            "Oye Femto, e4",
            "Oye Femto, ¿cuánto tiempo me queda?",
        ],
        "talk": "Ayer por la noche jugué al ajedrez con mi vecino. Me quitó la dama en la décima jugada, y pensé que la partida había terminado. Por un momento quise rendirme, pero vi que su rey ya no podía salir. Mi hija hizo una foto del tablero. ¡Parecíamos dos fantasmas inclinados sobre la mesa! Me pidió una pista, le dije que no, y nos reímos mucho. Mañana jugamos otra vez, a las ocho, si llega a tiempo.",
        "send": [
            "Qué hay que enviar",
            "Seis archivos, con el idioma, un apodo a su elección y la parte en el nombre. En la parte 3, añada la letra de su lista:",
            "`{code}-apodo-1`, `{code}-apodo-2`, `{code}-apodo-3-A`, `{code}-apodo-4`, `{code}-apodo-5`, `{code}-apodo-6`",
            "con algunos datos: su región o acento, si es su lengua materna, su grupo de edad (menos de 13, de 13 a 17, de 18 a 59, 60 o más), el modelo de su teléfono; y, solo si lo desea, si es mujer u hombre",
            "y la autorización de abajo.",
            "Cómo enviarlos: en el [foro]({forum}), diga en el tema «Lend your voice to FemtoChess» que quiere ayudar y en qué idioma. Recibirá un mensaje privado con la letra de su lista: **respóndalo con sus archivos**. Si contesta SÍ a la última línea de la autorización, también puede publicarlos en el tema. Menores de 18 años: solo por mensaje privado.",
        ],
        "agree": [
            "Su autorización",
            "Copie este texto en su mensaje, con su respuesta en la última línea:",
            "Acepto que mis grabaciones se usen para entrenar y probar el reconocimiento de voz de FemtoChess, un programa de ajedrez libre. El modelo obtenido se distribuye con él; las grabaciones, no.",
            "Puedo cambiar de opinión en cualquier momento: mis grabaciones se borran, y el siguiente modelo se hace sin ellas.",
            "Mis grabaciones también pueden publicarse con una licencia libre (CC BY 4.0), con mi apodo, para otros proyectos: SÍ / NO",
            "Si es menor de 18 años, este mensaje lo escribe y lo envía su padre, su madre o su tutor. ¡Gracias!",
        ],
    },
    "it": {
        "title": "Presti la Sua voce a FemtoChess",
        "intro": "FemtoChess capirà le mosse e i comandi detti ad alta voce. Per imparare, e soprattutto per essere messo alla prova, ha bisogno di voci vere: la Sua, con il Suo accento e il Suo modo di parlare. Bastano una decina di minuti e un telefono. Non serve giocare bene a scacchi.",
        "page": "**Il modo più semplice è la [pagina web]({page})**: mostra ogni riga, la registra e prepara il file da inviare. Questa guida è per chi preferisce il registratore del telefono.",
        "digits": "uno due tre quattro cinque sei sette otto",
        "before": [
            "Prima di cominciare",
            "Scelga una stanza tranquilla, senza musica né televisione.",
            "Usi il registratore del telefono. Se si può scegliere la qualità, prenda la migliore, tranne WAV, i cui file sono troppo grandi per il forum; disattivi la riduzione del rumore.",
            "Appoggi il telefono sul tavolo, a 30-50 cm da Lei, come starebbe un computer per scacchi. Non lo tenga in mano.",
            "Attivi la modalità aereo, perché nessuna chiamata interrompa la registrazione.",
            "Registri qualche parola e la riascolti: deve essere chiara.",
        ],
        "how": [
            "Come leggere",
            "**Una registrazione per ogni parte**: sei in tutto.",
            "Parli come a qualcuno seduto di fronte: né piano né forte.",
            "Lasci circa **due secondi di silenzio** tra una riga e l'altra.",
            "Non legga i numeri delle righe.",
            "Dica le lettere e le cifre normalmente: «f3» è «effe tre».",
            "Un errore? Faccia una pausa, rilegga la riga e continui. Non ricominci da capo.",
        ],
        "parts": [
            ("Parte 1: parole", "Una parola alla volta, con una breve pausa a ogni punto."),
            (
                "Parte 2: mosse speciali e comandi",
                "Una riga alla volta, come a qualcuno seduto di fronte.",
            ),
            (
                "Parte 3: mosse",
                "Legga **una sola lista**: quella che Le è stata data, altrimenti quella che preferisce. «Foxtrot 3» si dice «foxtrot tre».",
            ),
            ("Parte 4: Femto", "«Femto» servirà a svegliare l'apparecchio."),
            (
                "Parte 5: un testo",
                "Lo legga come se lo raccontasse a un amico. Insegna all'apparecchio quando **non** deve rispondere.",
            ),
            ("Parte 6: silenzio", "Registri 20 secondi della stanza, senza parlare né muoversi."),
        ],
        "list": "Lista",
        "pieces": dict(K="re", Q="donna", R="torre", B="alfiere", N="cavallo", P="pedone"),
        "takes": "prende in",
        "check": "scacco",
        "commands": [
            "arrocco corto",
            "arrocco lungo",
            "e8, promozione a donna",
            "cavallo g f3",
            "torre 1 e2, scacco",
            "sì",
            "no",
            "suggerimento",
            "annulla la mossa",
            "muovi ora",
            "ripeti",
            "patta",
            "abbandono",
            "annulla",
            "quanto tempo mi resta?",
            "dov'è la donna?",
            "qual era l'ultima mossa?",
            "nuova partita",
            "dammi un suggerimento",
            "vorrei annullare la mia mossa",
        ],
        "femto": [
            "Femto",
            "Femto",
            "Femto",
            "Ehi Femto",
            "Ehi Femto",
            "Femto, cavallo f3",
            "Femto, suggerimento",
            "Femto, annulla la mossa",
            "Ehi Femto, e4",
            "Ehi Femto, quanto tempo mi resta?",
        ],
        "talk": "Ieri sera ho giocato a scacchi con il mio vicino. Mi ha preso la donna alla decima mossa, e ho pensato che la partita fosse finita. Per un momento volevo arrendermi, poi ho visto che il suo re non poteva più uscire. Mia figlia ha fatto una foto della scacchiera. Sembravamo due fantasmi chini sul tavolo! Mi ha chiesto un suggerimento, ho detto di no, e abbiamo riso. Domani giochiamo di nuovo, alle otto, se arriva in tempo.",
        "send": [
            "Che cosa inviare",
            "Sei file, con la lingua, un soprannome a Sua scelta e la parte nel nome. Per la parte 3, aggiunga la lettera della Sua lista:",
            "`{code}-soprannome-1`, `{code}-soprannome-2`, `{code}-soprannome-3-A`, `{code}-soprannome-4`, `{code}-soprannome-5`, `{code}-soprannome-6`",
            "con qualche informazione: la Sua regione o il Suo accento, se è la Sua lingua madre, la Sua fascia d'età (meno di 13 anni, 13-17, 18-59, 60 e oltre), il modello del telefono; e, solo se lo desidera, se è una donna o un uomo",
            "e il consenso qui sotto.",
            "Come inviarli: sul [forum]({forum}), scriva nella discussione «Lend your voice to FemtoChess» che vuole aiutare e in quale lingua. Riceverà un messaggio privato con la lettera della Sua lista: **risponda a quel messaggio con i Suoi file**. Se risponde SÌ all'ultima riga del consenso, può anche pubblicarli nella discussione. Per chi ha meno di 18 anni: solo con un messaggio privato.",
        ],
        "agree": [
            "Il Suo consenso",
            "Copi questo testo nel Suo messaggio, con la risposta all'ultima riga:",
            "Accetto che le mie registrazioni siano usate per addestrare e provare il riconoscimento vocale di FemtoChess, un programma di scacchi libero. Il modello che ne deriva è distribuito con il programma; le registrazioni no.",
            "Posso cambiare idea in qualsiasi momento: le mie registrazioni vengono allora cancellate, e il modello successivo è fatto senza di esse.",
            "Le mie registrazioni possono anche essere pubblicate con una licenza libera (CC BY 4.0), con il mio soprannome, per altri progetti: SÌ / NO",
            "Per chi ha meno di 18 anni, questo messaggio è scritto e inviato da un genitore o da un tutore. Grazie!",
        ],
    },
}


def main() -> None:
    folder = Path(__file__).parent / "guides"
    folder.mkdir(exist_ok=True)
    stale = []
    files = [(folder / f"{code}.md", guide(code)) for code in LANGS]
    for path, text in [*files, (LINES, page_lines())]:
        if "--check" not in sys.argv:
            path.write_text(text, encoding="utf-8")
        elif not path.exists() or path.read_text(encoding="utf-8") != text:
            stale.append(path.name)
    if stale:
        sys.exit(f"not up to date: {', '.join(stale)} (run guides.py)")


if __name__ == "__main__":
    main()
