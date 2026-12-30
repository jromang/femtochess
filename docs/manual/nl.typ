#import "layout.typ": *
#show: manual.with("nl", "Snel aan de slag")

= Het bord aansluiten
#lead[Is FemtoChess al geïnstalleerd en is de kaart klaar? Ga dan meteen naar stap 3. Voor een lokale partij hebt u geen internet nodig.]

#step(1, [Leg alles klaar])[
  U hebt een CoreP4X, een USB-C-datakabel, een geschikt elektronisch schaakbord met USB-kabel, een microSD-kaart met FAT32 of exFAT en een kaartlezer nodig. Het bord, de kaart en de kabels zijn apart verkrijgbaar.

  De C6-module zorgt voor wifi en Bluetooth. Voor een bedrade verbinding sluit u een netwerkkabel aan op de ethernetpoort.
]
#step(2, [Installeer de software en vul de kaart])[
  Open #installer op een computer in Chrome of Edge. Sluit de CoreP4X aan via de *USB-C-debugpoort*. Start de installatie van FemtoChess en kies de seriële poort.

  Steek de kaart in de kaartlezer van de computer. Kies in het installatieprogramma de schaakprogramma’s, openingsboeken en stemmen. Kies de hoofdmap van de kaart en wacht tot het kopiëren klaar is. Werp de kaart uit.
]
#step(3, [Sluit het schaakbord aan])[
  Steek de kaart in de uitgeschakelde CoreP4X. Sluit het schaakbord aan op de *USB-A-hostpoort* en de voeding op USB-C. Wacht op het beginscherm. De eerste keer kan het inlezen van een grote verzameling even duren.
]
#note[*Speelt u al?* Bij een nieuwe installatie via USB worden de instellingen gewist. Gebruik *Instellingen → Updates* voor een nieuwe versie. Maak een kopie van uw partijen en instellingen voordat u opnieuw installeert.]

#pagebreak()
= Uw eerste partij
#lead[Zet de stukken in de beginstelling met wit aan uw kant om met wit te spelen. Draai de hele opstelling om voor zwart.]

#screen("engine-move", "Zwart zet de pion van e7 naar e6.")[
  == Voer beide zetten uit
  Doe uw zet op het bord en wacht op het antwoord. Hier speelde u *e4* en antwoordt Turochamp met *e6*. Zet de zwarte pion van e7 naar e6. De pijl geeft de zet aan. Op een bord met lampjes lichten beide velden op.
]
#screen("fix-the-board", "Zet het witte paard van d5 terug op g1.")[
  == Herstel de stelling
  Volg de aanwijzingen naast het diagram. Hier maakt u d5 vrij en zet u het witte paard terug op g1. De partij gaat verder zodra de stelling klopt. Bij een lokale partij staan de klokken tijdens de correctie stil.
]
== Een zet terugnemen
Kies *Mijn zet terugnemen* zolang het antwoord op het scherm staat. Bent u weer aan zet, kies dan *Zet terug* en volg de aanwijzingen. U kunt ook een eerdere stelling van de partij op het bord terugzetten.

#note[*Let op de klok.* Bij een lokale partij hebt u tijd om het antwoord uit te voeren. Online kan uw klok al lopen. Als de verbinding met het bord wegvalt, gaat een online partij door.]

#pagebreak()
= Kies hoe u wilt spelen
#screen("new-game", "Nieuw spel met Turochamp onder Vintage.")[
  == Nieuwe partij
  Tik op *Spelen* op het beginscherm of op *Nieuwe partij* tijdens het spel. Stel de Elo van *Maia* in met − en +, kies *Gaia* voor sterker spel of kies een *Vintage* computer. Met *Duo* speelt u met twee personen. Kies een kleur of de gedeelde cirkel om te loten en tik op *Start*.
]
== Bedenktijd of stelling instellen
Tik bij Maia of Gaia op *Bedenktijd*. Bij 15+10 begint elke speler met 15 minuten en krijgt er per zet 10 seconden bij. Met *Eigen* kiest u zelf de tijden. Sommige klassieke computers hebben hun eigen niveaus.

Kies *Opzetten* voor een partij vanuit een diagram. Plaats de stukken op het bord, kies wie aan zet is en controleer de rokaderechten op het scherm.

== Spelen met een telefoonapp
Open *Telefoonapp*. Zoek vanuit een geschikte schaakapp via Bluetooth LE naar een DGT Pegasus. De app leidt de partij en u doet de zetten op het bord.

== Spelen op Lichess
Scan voor wifi de code onder *Instellingen → Wi-Fi*. Verbind uw telefoon met hetzelfde netwerk. Kies *Online*, scan de aanmeldcode en geef FemtoChess toegang op Lichess. Zoek een partij, neem een uitdaging aan of speel tegen de computer.

#note[Online zijn de hints van de engine en de trainer uitgeschakeld. Houd verbinding en voer de zetten van uw tegenstander meteen uit.]

#pagebreak()
= Instellingen en hulp
== Opdrachten op het bord
Zet in de beginstelling een extra zwarte dame op een van de velden a3 tot en met h3 om een van de eerste acht openingsboeken te kiezen. Controleer de naam op het scherm en haal de extra dame weg. U kunt het boek ook kiezen via *Instellingen*.

== Geluid en stem
Kies onder *Instellingen → Geluiden* het volume en een stem van de kaart. Luister naar beide spelers, alleen naar de tegenstander of speel in stilte. Met *Spraakopdrachten* kunt u hardop vragen stellen. Als het bord is aangesloten, doet u de zetten met de stukken.

== Het bord wordt niet herkend
Controleer de voeding en de USB-datakabel van het bord. Sluit het opnieuw aan op USB-A. Wacht op verbinding en zet de aangegeven stukken goed. Is een lokale partij onderbroken, kies dan voor hervatten en herstel de stelling.

== De telefoon opent FemtoChess Web niet
Verbind beide apparaten met hetzelfde vertrouwde privénetwerk. Schakel de dienst in onder *Instellingen → FemtoChess Web*. Scan de QR-code of voer het getoonde adres en de pincode van tien tekens in. Laat het tabblad open. Schakel de dienst uit en weer in om een andere browser te koppelen.

== Partijen bewaren en bijwerken
Uw partijen staan als PGN-bestanden op de kaart. Kopieer ze voordat u de kaart vervangt. Sluit de voeding aan, maak verbinding met het netwerk en open *Instellingen → Updates*. Controleer de beschikbare firmware en kaartbestanden en bevestig uw keuze.

#note[Meer hulp en geschikte borden · #link(site + "docs/")[Documentatie van FemtoChess]]
#licence[Engines, boeken en stemmen hebben eigen licenties.]
