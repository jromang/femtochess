#import "layout.typ": *
#show: manual.with("it", "Guida rapida")

= Preparare la scacchiera
#lead[Se FemtoChess è già installato e la scheda è pronta, passa al punto 3. Per giocare in locale non serve Internet.]

#step(1, [Prepara il materiale])[
  Servono un CoreP4X, un cavo dati USB-C, una scacchiera elettronica compatibile con il suo cavo USB, una scheda microSD in formato FAT32 o exFAT e un lettore di schede. La scacchiera, la scheda e i cavi si acquistano separatamente.

  Il modulo C6 offre Wi-Fi e Bluetooth. Per una connessione via cavo, usa la porta Ethernet.
]
#step(2, [Installa il software e prepara la scheda])[
  Sul computer apri #installer in Chrome o Edge. Collega il CoreP4X tramite la porta *USB-C di debug*. Avvia l’installazione di FemtoChess e seleziona la porta seriale.

  Inserisci la scheda nel lettore del computer. Scegli i motori, i libri di aperture e le voci nel programma di installazione. Seleziona la cartella principale della scheda e attendi la fine del trasferimento prima di espellerla.
]
#step(3, [Collega la scacchiera])[
  A CoreP4X spento, inserisci la scheda. Collega la scacchiera alla porta *USB-A host* e alimenta il CoreP4X tramite USB-C. Attendi la schermata iniziale. La prima scansione di una raccolta ampia può richiedere un po’ di tempo.
]
#note[*Hai già iniziato a giocare?* Reinstallare via USB cancella le impostazioni. Per aggiornare usa *Impostazioni → Aggiornamenti*. Prima di reinstallare salva una copia delle partite e delle impostazioni.]

#pagebreak()
= Giocare la prima partita
#lead[Disponi i pezzi nella posizione iniziale con i bianchi davanti a te per giocare con il Bianco. Ruota tutta la posizione per giocare con il Nero.]

#screen("engine-move", "Il Nero spinge il pedone da e7 a e6.")[
  == Eseguire le due mosse
  Muovi sulla scacchiera e attendi la risposta. Qui hai giocato *e4* e Turochamp risponde *e6*. Sposta il pedone nero da e7 a e6. La freccia indica la mossa. Sulle scacchiere con LED si illuminano le due case.
]
#screen("fix-the-board", "Rimetti il cavallo bianco da d5 in g1.")[
  == Correggere la posizione
  Segui le indicazioni accanto al diagramma. Qui occorre liberare d5 e rimettere il cavallo bianco in g1. La partita riprende quando i pezzi sono al loro posto. In locale gli orologi si fermano durante la correzione.
]
== Annullare una mossa
Finché è visibile la risposta, tocca *Annullare la mia mossa*. Quando tocca di nuovo a te, scegli *Annulla* e segui le indicazioni. Puoi anche ricostruire sulla scacchiera una posizione precedente della partita.

#note[*Attenzione al tempo.* In locale puoi eseguire la risposta prima che il tuo orologio riparta. Online il tempo può già scorrere. Scollegare la scacchiera non sospende la partita online.]

#pagebreak()
= Scegliere come giocare
#screen("new-game", "Partita con Turochamp selezionato sotto Vintage.")[
  == Nuova partita
  Tocca *Gioca* nella schermata iniziale o *Nuova partita* durante il gioco. Regola l’Elo di *Maia* con − e +, scegli *Gaia* per un avversario più forte o una macchina *Vintage*. Con *Duo* si gioca in due. Scegli il colore o il cerchio bicolore per il sorteggio e tocca *Inizia*.
]
== Scegliere la cadenza o la posizione
Con Maia o Gaia tocca *Cadenza*. A 15+10 ogni lato ha 15 minuti e guadagna 10 secondi per mossa. Con *Altro* puoi impostare tempi personalizzati. Alcune macchine storiche hanno livelli propri.

Per partire da un diagramma scegli *Disporre*. Metti i pezzi sulla scacchiera, indica a chi tocca muovere e controlla i diritti di arrocco sullo schermo prima di iniziare.

== Giocare con un’app
Apri *App del telefono*. Da un’app compatibile cerca un DGT Pegasus tramite Bluetooth LE. L’app gestisce la partita e tu muovi i pezzi sulla scacchiera.

== Giocare su Lichess
Per il Wi-Fi scansiona il codice in *Impostazioni → Wi-Fi*. Collega il telefono alla stessa rete. Tocca *Online*, scansiona il codice di accesso e autorizza FemtoChess su Lichess. Cerca una partita, accetta una sfida o gioca contro il computer.

#note[Online i suggerimenti del motore e il tutor sono disattivati. Mantieni la connessione ed esegui subito le mosse avversarie.]

#pagebreak()
= Impostazioni e soluzioni
== Comandi sulla scacchiera
Nella posizione iniziale aggiungi una donna nera su una casa da a3 a h3 per scegliere uno dei primi otto libri di aperture. Controlla il nome sullo schermo, poi togli la donna aggiuntiva. Puoi scegliere il libro anche da *Impostazioni*.

== Suoni e voce
In *Impostazioni → Suoni* scegli il volume e una voce della scheda. Ascolta le mosse di entrambi i colori o solo quelle dell’avversario, oppure gioca in silenzio. Con *Comandi vocali* puoi fare domande a voce. Con la scacchiera collegata, muovi i pezzi a mano.

== La scacchiera non viene rilevata
Controlla l’alimentazione e il cavo dati USB della scacchiera. Ricollegala alla porta USB-A. Attendi la connessione e sistema i pezzi indicati sullo schermo. Se una partita locale si è interrotta, scegli di riprenderla e ricostruisci la posizione.

== Il telefono non apre FemtoChess Web
Usa la stessa rete privata fidata su entrambi i dispositivi. Attiva il servizio in *Impostazioni → FemtoChess Web*. Scansiona il codice QR o inserisci l’indirizzo visualizzato e il PIN di dieci caratteri. Tieni aperta la scheda del browser. Per associare un altro browser disattiva e riattiva il servizio.

== Salvare le partite e aggiornare
Le partite sono sulla scheda in formato PGN. Copiale prima di sostituirla. Con alimentazione e rete collegate apri *Impostazioni → Aggiornamenti*. Verifica le versioni disponibili del firmware e dei file della scheda e conferma la scelta.

#note[Aiuto e scacchiere compatibili · #link(site + "docs/")[Documentazione di FemtoChess]]
#licence[Motori, libri e voci hanno licenze proprie.]
