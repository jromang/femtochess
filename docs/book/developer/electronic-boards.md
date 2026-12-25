# Electronic boards

In the emulated e-board's window, click a piece to lift it and a square to put it down; the
start position starts a new game (turned round: you play Black). Unplug pulls its cable out, as
a board that drops: the game's clock waits until it is plugged back in, and the game goes on from
what the board then shows (a move made meanwhile is played). A real board unplugged is looked
for again every second.

Besides the USB e-board, FemtoChess reads Certabo's boards (and the occupancy-only boards that
speak their protocol, such as Tabutronic's Sentio), Millennium's ChessLink module and Chessnut's
boards. Their protocols are ported from PicoChess (`crates/eboard-proto`: `certabo`, `chesslink`,
`chessnut`), each behind one interface: the application gets the same whole positions from all,
and asks for the same lights. A board is recognised by its USB IDs (`crates/platform/src/usb.rs`);
when they are a USB-serial chip's own (Silicon Labs' CP210x, FTDI's, WCH's CH34x), the reader
checks the board's responses. On an FT232 it first requests a DGT position at 9600 baud.
If no complete position arrives within a second, it switches to 38400 baud to listen for a
Certabo and ask a ChessLink for its version, then tries Saitek OSA.

A Certabo first learns its pieces' RFID chips on the starting position (its lights show where the pieces go; extra queens on d3 and d6 if you have
them), then reports positions once the starting position is seen. A board that senses occupancy
only has its game followed from the occupied squares and the legal moves, as PicoChess does (its
pawns promote to a queen). The boards' lights show the engine's move to play, the squares of a
board shown wrong, the hint, and, with the Pegasus emulation, what the phone app asks to light.

In the simulator, `--port` opens a serial port at the line its USB IDs call for (a port of unknown
IDs is taken for an e-board at 9600 baud), and `--board KIND` names the board instead; `--board`
alone opens the first one plugged in. A Chessnut is a HID device: on Linux its `/dev/hidrawN`,
readable by the user (Chessnut's EasyLinkSDK gives a udev rule in `fix_permissions_linux`).
For a Bauerino, specify the port explicitly. Its USB ID (`303a:1001`) is shared
with other ESP32 devices. FemtoChess listens at 38400 baud with DTR asserted,
then tries 9600 with DTR still asserted if no v1 report arrives.
