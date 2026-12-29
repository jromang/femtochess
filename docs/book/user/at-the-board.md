# At the board

Set up the starting position with White facing you to play White. Turn the position
around to play Black. To start from a diagram in a book, put the pieces on the board,
select the side to move and set castling rights on the touchscreen.

- **Clocks** cover sudden death, Fischer increment, tournament stages and fixed time
  per move. Set your own of each kind with **Custom**, or have a time per move kept on
  average: more for the hard moves, less for the easy ones. You can also limit an engine by search depth or node count. In Brain mode
  the engine thinks on your time too.
- **Board controls** let you change settings with extra queens, just as in PicoChess.
  For example, add a black queen on a3 through h3 to choose among the first eight books.
  On boards with LEDs, the lights guide replies, hints and corrections.
- **Six languages** are available for both the interface and spoken moves. Choose
  Dutch, English, French, German, Italian or Spanish. PicoChess contributors recorded
  the voices. Listen to both
  sides, just your opponent, or play in silence.
- **Voice commands**, in the six languages, let you play without an electronic board, on an
  ordinary chessboard or blindfold. Touch the screen and say your move: "cavalier f3", or
  "cavalier Foxtrot 3", which is harder to mishear. The move is played at once and repeated;
  **Non, ce n'est pas ça** takes it back. You can also ask for a hint, the time left or where
  the queens are. With an electronic board, the voice takes questions and orders, and the
  pieces make the moves. Nothing you say leaves the device. See Settings › **Voice commands**.
  The [installer](https://jromang.github.io/femtochess/) puts their files on the card. On a card already
  filled, Settings › **Updates** offers them.
- **Move now** hurries an opponent that thinks for too long: it plays the best move it has
  found. **Switch sides**, in the game's **…** menu, gives it your side of the position and
  you the other. The pieces stay where they are and each colour keeps its clock. Vintage
  machines do both with their own keys, when they have them.
- **Interrupted games** can resume after a power cut. A vintage machine first goes back over
  the game, which may take a few minutes; its clock waits. If a board disconnects during
  local play, the clock pauses. The screen shows which pieces need putting back.
  Games are saved as PGN on the microSD card, with opening names and ECO codes.
- **Between games** the display doubles as a clock. Choose the time zone, how soon
  the clock appears and when the backlight turns off.

## Playing on battery

Fit the [Base Dual 16340](https://docs.m5stack.com/en/base/Base_Dual_16340)
before starting the CoreP4X. Follow the polarity markings for the two supplied
cells. Switch the base on and connect USB-C to the CoreP4X to charge.

On Home and the idle clock, look beside Wi-Fi. A lightning bolt means the cells
are taking current. A plug means external power is present. A full green battery
means FemtoChess saw charging finish. If you start with charged cells you may
see a plug instead. A cross means the battery is disconnected, a question mark
means the reading is unavailable. The base can still respond with its switch off.

The green light stays on while the device runs. During charging it goes dark
briefly every five seconds, even when the screen is off. To keep it steady
during a game, open **Settings → Battery**, scroll down and tap **LED during
play**. The charging symbol still works.

On battery the bars give a rough indication under the current load. During play
they appear beside the opponent's clock. After a minute without a move or touch
the screen dims. **Settings → Battery** shows voltage, current and power at the
battery. Negative readings mean energy is going into the cells. FemtoChess Web
shows the readings when you open Settings. The bars depend on how much power
the device is using. They cannot tell you exactly how many minutes remain.

**Auto-off on battery** is set to **Never** by default. Tap the row to select
15, 30 or 60 minutes. The timer only runs when the device can show the idle
clock. Playing a game or connecting external power prevents idle shutdown.
Connect USB-C before downloading or installing a firmware update.

When the battery turns red, connect USB-C. At a sustained critical voltage the
device tries to save the game to the card, pauses local play and starts a
30-second countdown. Connecting power cancels shutdown. **An online clock
continues running.** Shut down before using the slide switch to disconnect the
cells for storage. If you use the USB console on a computer, close the serial
monitor before reconnecting the cable. We observed a restart when the
monitor automatically reopened the port.

## Two people at one board

Select **New game → Duo**. Choose the colour of the player whose profile is active and
the clock, then press **Start**. Both players move the pieces on the same board. The
other player appears as a guest. There is no engine reply, hint, tutor or rating change.
Undo takes back one move. Finish the game before switching off. A Duo game cannot be
resumed after a power cut.

## Broadcast a local game

Sign in to Lichess. In **Settings → Send to Lichess → Allow broadcasting**, review the
extra permission to edit studies. Sign in again to grant it. A normal sign-in alone
does not grant that permission.

On **New game**, choose **Broadcast** before **Start**. Against an engine the player
takes White so the first move can wait for confirmation. Choosing Black or a random
colour against an engine cancels the request. With **Duo**, either colour works.

The device asks again before publishing. **Go live** creates an unlisted broadcast
without a delay. Anyone with its link can read the names and moves. Share the QR code
only with people you trust. Close the code to play. During play, open **… → Lichess
broadcast** to show the code again or stop sending moves. Stopping cannot recall a
score already sent. Use the paired browser before the first move to set a custom title,
round name and delay. Online games are excluded.
