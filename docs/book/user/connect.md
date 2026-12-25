# Connect to Lichess, a phone or a PC

**Ethernet and Wi-Fi.** Plug a network cable into the CoreP4X or scan the QR code in
**Settings › Wi-Fi** with your phone to join a wireless network. The board prefers
Ethernet once it has an address and keeps Wi-Fi connected as a backup. You can see
the wired address in **Settings › Wi-Fi**. [Ethernet tests](boards/corep4x/README.md#ethernet-223)
have run in Espressif’s emulator. Physical port checks are tracked in [#223](https://github.com/jromang/femtochess/issues/223).

**Lichess.** Connect your phone to the same local network to authorise FemtoChess
on Lichess. Put the phone away. You can
seek a casual or rated game, accept a challenge or play the Lichess AI. The screen
shows both clocks and your opponent's moves. Engine hints and coaching are disabled
during online games.

**Bluetooth LE for phone apps.** FemtoChess can present your board to a compatible
app as a DGT Pegasus. This lets you use a wired board with apps such as DGT Chess,
White Pawn or Chess.com on Android. The app controls the game in this mode.

**A chess engine on your PC.** You can use Stockfish or another UCI engine in
Gaia's place for the **Strong** opponent, hints and analysis. Run
[FemtoChess Bridge](#using-a-uci-engine-on-another-computer) on a PC on your local
network, select it under **Settings › Computer engine** and compare the pairing codes.
If the PC goes offline, Gaia takes over when installed.
