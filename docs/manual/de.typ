#import "layout.typ": *
#show: manual.with("de", "Kurzanleitung")

= Das Brett vorbereiten
#lead[Ist FemtoChess installiert und die Karte fertig, beginnen Sie mit Schritt 3. Für eine lokale Partie brauchen Sie kein Internet.]

#step(1, [Zubehör bereitlegen])[
  Sie brauchen einen CoreP4X, ein USB-C-Datenkabel, ein kompatibles elektronisches Schachbrett mit USB-Kabel, eine microSD-Karte mit FAT32 oder exFAT und ein Kartenlesegerät. Brett, Karte und Kabel sind separat erhältlich.

  Das C6-Modul sorgt für WLAN und Bluetooth. Für eine Verbindung per Kabel nutzen Sie den Ethernet-Anschluss.
]
#step(2, [Software installieren und Karte füllen])[
  Öffnen Sie #installer am Computer in Chrome oder Edge. Verbinden Sie den CoreP4X über den *USB-C-Debuganschluss*. Starten Sie die Installation von FemtoChess und wählen Sie den seriellen Port.

  Stecken Sie die Karte in das Lesegerät. Wählen Sie im Installationsprogramm Engines, Eröffnungsbücher und Stimmen aus. Geben Sie das Hauptverzeichnis der Karte als Ziel an. Werfen Sie die Karte erst nach Abschluss des Kopiervorgangs aus.
]
#step(3, [Brett anschließen])[
  Schieben Sie die Karte in den ausgeschalteten CoreP4X. Verbinden Sie das Brett mit dem *USB-A-Hostanschluss*. Schließen Sie die Stromversorgung über USB-C an. Bei einer großen Sammlung kann es etwas dauern, bis der Startbildschirm erscheint.
]
#note[*Schon eingerichtet?* Eine Neuinstallation über USB löscht die Geräteeinstellungen. Nutzen Sie für neue Versionen *Einstellungen → Updates*. Sichern Sie vor einer Neuinstallation Partien und Einstellungen.]

#pagebreak()
= Die erste Partie
#lead[Stellen Sie für Weiß die weißen Steine auf Ihre Seite des Brettes. Drehen Sie für Schwarz die gesamte Grundstellung um.]

#screen("engine-move", "Schwarz zieht den Bauern von e7 nach e6.")[
  == Beide Züge ausführen
  Ziehen Sie auf dem Brett und warten Sie die Antwort ab. Hier folgt auf Ihren Zug *e4* die Antwort *e6* von Turochamp. Ziehen Sie den schwarzen Bauern von e7 nach e6. Der Pfeil zeigt den Zug. Bei Brettern mit LEDs leuchten beide Felder.
]
#screen("fix-the-board", "Den weißen Springer von d5 nach g1 zurückstellen.")[
  == Stellung korrigieren
  Folgen Sie den Angaben neben dem Diagramm. Hier muss der weiße Springer von d5 zurück nach g1. Sobald die Stellung stimmt, geht die Partie weiter. Bei einer lokalen Partie halten die Uhren während der Korrektur an.
]
== Zug zurücknehmen
Solange die Antwort angezeigt wird, wählen Sie *Meinen Zug zurücknehmen*. Sind Sie wieder am Zug, tippen Sie auf *Zug zurück* und folgen Sie den Hinweisen. Sie können auch eine frühere Stellung der Partie auf dem Brett wiederherstellen.

#note[*Die Uhr im Blick behalten.* Lokal können Sie die Antwort in Ruhe ausführen. Online läuft Ihre Zeit möglicherweise schon. Auch bei einer Trennung vom Brett läuft die Onlinepartie weiter.]

#pagebreak()
= Spielart wählen
#screen("new-game", "Neue Partie gegen Turochamp unter Vintage.")[
  == Neue Partie
  Tippen Sie auf *Spielen* oder während einer Partie auf *Neue Partie*. Stellen Sie bei *Maia* die Elo-Zahl mit − und + ein oder wählen Sie *Gaia* für stärkeres Spiel. *Vintage* bietet historische Geräte, *Duo* eine Partie zu zweit. Wählen Sie die Farbe oder den geteilten Kreis für eine Zufallsfarbe und dann *Start*.
]
== Bedenkzeit und Stellung
Tippen Sie bei Maia oder Gaia auf *Bedenkzeit*. Bei 15+10 hat jede Seite 15 Minuten und bekommt pro Zug 10 Sekunden dazu. Mit *Eigene* legen Sie die Zeiten selbst fest. Manche historischen Geräte haben eigene Spielstufen.

Für eine Partie ab einer bestimmten Stellung wählen Sie *Aufbauen*. Stellen Sie die Figuren auf, wählen Sie die Seite am Zug und prüfen Sie am Bildschirm die Rochaderechte.

== Mit einer Handy-App spielen
Öffnen Sie *Handy-App*. Suchen Sie in einer kompatiblen App über Bluetooth LE nach einem DGT Pegasus. Die App steuert die Partie. Ziehen Sie auf dem Brett.

== Auf Lichess spielen
Scannen Sie für WLAN den Code unter *Einstellungen → WLAN*. Verbinden Sie das Handy mit demselben Netz. Öffnen Sie *Online*, scannen Sie den Anmeldecode und erlauben Sie FemtoChess den Zugriff auf Lichess. Suchen Sie eine Partie, nehmen Sie eine Herausforderung an oder spielen Sie gegen den Computer.

#note[Online sind Zugtipps und Trainer deaktiviert. Halten Sie die Verbindung aufrecht und führen Sie die gegnerischen Züge zügig aus.]

#pagebreak()
= Einstellungen und Hilfe
== Befehle auf dem Brett
Stellen Sie in der Grundstellung eine zusätzliche schwarze Dame auf eines der Felder a3 bis h3, um eines der ersten acht Eröffnungsbücher zu wählen. Prüfen Sie den Namen und entfernen Sie die Dame. Das Buch lässt sich auch unter *Einstellungen* wählen.

== Ton und Sprache
Wählen Sie unter *Einstellungen → Töne* die Lautstärke und eine Stimme von der Karte. Lassen Sie beide Seiten oder nur die gegnerischen Züge ansagen oder spielen Sie lautlos. Über *Sprachbefehle* können Sie Fragen stellen. Bei angeschlossenem Brett ziehen Sie mit den Figuren.

== Das Brett wird nicht erkannt
Prüfen Sie die Stromversorgung und das USB-Datenkabel des Bretts. Schließen Sie es erneut an USB-A an. Warten Sie auf die Verbindung und stellen Sie die angezeigten Figuren richtig. Wählen Sie bei einer unterbrochenen lokalen Partie die Fortsetzung und stellen Sie die Stellung wieder her.

== FemtoChess Web öffnet sich nicht
Nutzen Sie für beide Geräte dasselbe vertrauenswürdige private Netz. Aktivieren Sie *Einstellungen → FemtoChess Web*. Scannen Sie den QR-Code oder geben Sie die angezeigte Adresse und die zehnstellige PIN ein. Lassen Sie den Tab offen. Für einen anderen Browser schalten Sie den Dienst aus und wieder ein.

== Partien sichern und Updates laden
Ihre Partien liegen als PGN-Dateien auf der Karte. Kopieren Sie sie vor einem Kartenwechsel. Öffnen Sie mit Stromversorgung und Netzverbindung *Einstellungen → Updates*. Prüfen und bestätigen Sie die gewünschten Updates für Firmware und Kartendateien.

#note[Weitere Hilfe und kompatible Bretter · #link(site + "docs/")[FemtoChess-Dokumentation]]
#licence[Für Engines, Bücher und Stimmen gelten eigene Lizenzen.]
