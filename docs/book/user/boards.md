# Electronic chessboards

| Board or interface | Connection | Notes |
| --- | --- | --- |
| DGT e-Board | USB | Native USB and FTDI FT232 (`0403:6001`) boards use 9600 baud. A Bluetooth e-Board also works via its USB cable. Classic Bluetooth is unsupported. |
| Certabo | USB | Set up the starting position for the first calibration. Extra queens go on d3 and d6. |
| Tabutronic Sentio and compatible occupancy boards | USB | FemtoChess infers moves from occupied squares and legal moves. Promotions default to queens. |
| Millennium ChessLink | USB | Connect the ChessLink module by cable. |
| Saitek Renaissance (experimental) | USB via FTDI OSA Link | Tested in emulation with an Analyst D module. Hardware testing is in progress. |
| Chessnut | USB or Bluetooth LE | For wireless play, leave the USB host port free and disconnect the board from its app. |

For the **Saitek Renaissance**, set up the starting position, start a new game on
the Saitek and plug the OSA Link cable into the CoreP4X USB-A port. The standard
firmware checks for a DGT on FT232 adapters, tries ChessLink and Certabo, then
listens for the Saitek greeting at 1200, 9600, 4800 and 2400 baud. Allow about
15 seconds for discovery. Play White for the first test.

On a Renaissance with OSA 1.5, the lights usually alternate between the two
squares of the engine's move for about four seconds, including on captures. Either
square can light first. You can copy the move straight away. If you wait
longer, the board guides you one square at a time. Make the engine's move
on the board before playing your reply.

**When the engine castles**, the king’s starting square and destination
flash in turn. Lift the king first. If you hold it up, only its destination
lights after a short delay. You can place it straight away. The board then
lights the rook. Lift the rook to see where to place it. The screen shows
O-O or O-O-O until you complete the move.

The position comes from the Saitek computer, which cannot identify the
individual pieces on its sensors.
