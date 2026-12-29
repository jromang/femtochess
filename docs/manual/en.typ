#import "layout.typ": *
#show: manual.with("en", "Quick guide")

= Prepare the board
#lead[If FemtoChess is already installed and the card is ready, go straight to step 3. You can play locally without an Internet connection.]

#step(1, [Gather the parts])[
  You need a CoreP4X, a USB-C data cable, a compatible electronic chessboard with its USB cable, a FAT32 or exFAT microSD card and a card reader. The board, card and cables are separate items.

  The C6 add-on provides Wi-Fi and Bluetooth. For a wired network, plug a cable into the Ethernet socket.
]
#step(2, [Install the software and fill the card])[
  On a computer, open #installer in Chrome or Edge. Connect the CoreP4X through its *USB-C debug* port. Choose *Install FemtoChess* and select its serial port.

  Put the microSD card in the computer's reader. In the installer, select the engines, opening books and voices you want. Choose the root of the card and wait for the transfer to finish. Eject the card.
]
#step(3, [Connect the chessboard])[
  With the CoreP4X off, insert the card. Connect the chessboard to the *USB-A host* port. Supply power through USB-C. Wait for the home screen. A first scan of a large collection can take a while.
]
#note[*Already playing?* A fresh USB installation erases device settings. For a later version, use *Settings → Updates* instead. Keep a copy of your games and settings before reinstalling.]

#pagebreak()
= Play your first game
#lead[Set up the starting position with White nearest you to play White. Turn the whole position around to play Black.]

#screen("engine-move", "Black replies with the pawn from e7 to e6.")[
  == Play both moves
  Move your piece on the board. Wait for the reply. In this example you played *e4* and Turochamp answers *e6*. Move the black pawn from e7 to e6. The arrow shows the move and compatible boards light the two squares.
]
#screen("fix-the-board", "Move the white knight from d5 back to g1.")[
  == Correct a position
  If a piece is misplaced, follow the list beside the diagram. Here, clear d5 and put the white knight back on g1. The game continues when the position matches. In a local game the clocks wait while you correct the board.
]
== Take back a move
While the reply is on the screen, choose *Undo my move* to withdraw your last move. On your turn, choose *Undo* and follow the corrections. You can also restore an earlier position of the game on the board.

#note[*Watch the clock.* In a local game you can place the announced reply before your clock starts again. Online your clock can already be running. A disconnected board does not pause an online game.]

#pagebreak()
= Choose how to play
#screen("new-game", "New game with Turochamp selected in Vintage.")[
  == New game
  Tap *Play* at home or *New game* during play. Choose *Maia* and adjust the Elo with − and +, choose *Gaia* for a stronger opponent, or select a *Vintage* machine. *Duo* is for two people at the same board. Pick a colour or the split circle for a random draw, then *Start*.
]
== Set a clock or a position
For Maia or Gaia, tap *Clock*. With 15+10 each side starts with 15 minutes and gains 10 seconds per move. *Custom* lets you choose your own times. Some vintage machines have their own levels.

To play from a diagram, use *Set up*. Arrange the pieces on the board, choose whose turn it is and check castling rights on the screen before starting.

== Use a phone app
Open *Phone app* and connect from a compatible chess app over Bluetooth LE. Look for a DGT Pegasus. The phone app runs the game and your moves come from the physical board.

== Play on Lichess
For Wi-Fi, scan the code under *Settings → Wi-Fi*. Connect your phone to the same network. Choose *Online*, scan the sign-in code and authorise FemtoChess on Lichess. Seek a game, accept a challenge or choose the computer.

#note[Engine hints and the tutor are disabled in online games. Keep the network connected and play your opponent's moves promptly.]

#pagebreak()
= Settings and quick fixes
== Commands on the board
From the starting position, place an extra black queen on a3 through h3 to choose one of the first eight opening books. Check the name shown, then remove the extra queen. You can also choose the book in *Settings*.

== Sound and voice
In *Settings → Sounds*, choose the volume and a voice from the card. Listen to both sides, only the opponent, or play in silence. *Voice commands* lets you ask questions aloud. With a connected chessboard, make your moves with the pieces.

== The board is missing
Check the chessboard's power and its USB data cable. Reconnect it to USB-A. Wait for the connection and put back the pieces indicated on screen. If a local game was interrupted, choose to resume it and restore the position.

== The phone cannot open FemtoChess Web
Use the same trusted private network on both devices. In *Settings → FemtoChess Web*, enable the service. Scan the QR code or enter the displayed address and ten-character PIN. Keep the tab open. To pair a different browser, switch the service off and on again.

== Save games and install updates
Games are stored as PGN files on the card. Copy them before replacing it. With power and network connected, open *Settings → Updates*. Review the available firmware and card files and confirm the updates you want.

#note[More help and board compatibility · #link(site + "docs/")[FemtoChess documentation]]
#licence[Engines, books and voices have their own licences.]
