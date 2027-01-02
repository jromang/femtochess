# Changelog

What changes for the player, release by release. The format is
[Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/). A release's section becomes its notes
on GitHub (`tools/release.sh`), so its links are whole addresses.

## [Unreleased]

## [0.3.7] - 2027-01-02

**Long games use less memory on 22 vintage computers.** In repertoire
training, the opening name appears alongside its ECO code.

### Fixed

- Stopping an emulated computer in the middle of a key press releases
  the key, even when the program stops before the end of the press (#395).

### Changed

- The Mephisto MM II and Mondial families, early Fidelity Excellence
  models and SciSys Sensor Chess use less memory for takebacks. You can
  still go back just as far and try a different move (#394).
- Repertoire training shows the opening family in your interface language.
  The variations and notes on your card stay as you wrote them (#101).
- When the engine castles on a Saitek Renaissance with OSA 1.5, hold
  the king up briefly to see just its destination. You can still move
  it straight away and follow the lights for the rook (#380).

## [0.3.6] - 2027-01-01

**The Saitek Renaissance shows the king’s move before you lift it.**
The DOS collection grows to 97 editions, and slower programs start
faster when you reopen them.

### Fixed

- When the engine castles on a Renaissance with OSA 1.5, the king’s
  starting square and destination flash in turn. Place the king on
  its destination to light the rook. Lift the rook to see where to put it.
  The sensors stay active throughout the move (#380).
- Thanks to Luigi for the game that reproduced the missing lights in
  0.3.5. We replayed it on three emulated Renaissance firmware versions
  with Analyst D. While you hold the king, only its starting square may
  stay lit. A check on a physical Renaissance is still pending.

### Added

- Play seven more DOS editions, including Chess Genius 4, HIARCS 2.1
  and 4.0, MChess Pro 6 and 7, Rebel Decade 3.0 and Rebel Century 1.2.
  See the [DOS guide](https://github.com/jromang/femtochess/blob/v0.3.6/tools/vintage/dos.md)
  for the files you need (#377).

### Changed

- Slower DOS programs save a snapshot on the microSD card the first
  time they start. Reopening them is faster, even after a restart.
  Keep the original ZIP on the card. RexChess also runs faster on
  the CoreP4X (#377).

## [0.3.5] - 2027-01-01

**On the Saitek Renaissance, follow the screen when the engine castles.
Move the king first, then the rook.** The DOS collection now includes 90 editions.

### Fixed

- On a Renaissance with OSA 1.5, the rook could light up while you were
  still moving the king. FemtoChess keeps the sensors active throughout
  castling. The screen shows O-O or O-O-O until you complete the move.
  For castling, the board lights start guiding you when you lift the king.
  Other moves keep their usual LED announcements (#380).
- Thanks to Luigi for the games and logs. We tested both colours and both
  sides of castling at all four speeds on an emulated Renaissance with
  Analyst D. A check on a physical Renaissance is still pending.

### Added

- Play 11 more DOS editions, including Gandalf 2.1, KnightStalker,
  Mephisto Advantage and Virtua Chess 1.04 (#377). See the
  [DOS guide](https://github.com/jromang/femtochess/blob/v0.3.5/tools/vintage/dos.md)
  for the files you need and the import steps for Virtua Chess.

## [0.3.4] - 2027-01-01

**The Saitek Renaissance shows the king’s move before it starts guiding
the rook.** The DOS collection grows from 50 to 79 editions.

### Fixed

- When the engine castles, lifting the king early could make the rook’s
  square flash first. FemtoChess asks the Renaissance to show the king’s
  move before switching the sensors back on. Thanks to Luigi for the
  report and the game that helped us reproduce the flash (#380).
  We tested both sides of castling at all four speeds on an emulated
  Renaissance with Analyst D. A check on the physical board is still pending.

### Added

- Play 29 more DOS editions, including EdChess, K-Chess, Nova Chess,
  Philidor, PowerChess and Quest 3.1 (#377). See the
  [list of programs and settings](https://github.com/jromang/femtochess/blob/v0.3.4/tools/vintage/dos.md)
  for the original ZIP files you need.

## [0.3.3] - 2026-12-31

**The Saitek Renaissance shows the king’s move first when the engine castles.**
Three more opponents bring the DOS collection to 50 programs.

### Fixed

- On the Renaissance, the rook no longer flashes before you move the king.
  For en passant, the LEDs show the moving pawn’s two squares without first
  pointing to the pawn being captured. Thanks to Luigi for reporting the
  rook flash (#380). We tested both kinds of castling, en passant and takebacks
  on an emulated Renaissance. A retest on the physical board is still pending.

### Added

- Play MChess Pro 8 with its opening book or choose a fixed search depth (#378).
- Play Kasparov’s Gambit and Battle Chess 4000 (#377). All three DOS programs
  require your own [original ZIP files](https://github.com/jromang/femtochess/blob/v0.3.3/tools/vintage/dos.md).

## [0.3.2] - 2026-12-31

**Saitek Renaissance players can follow the engine’s move on the LEDs and keep playing
through captures and takebacks.** This release also brings 47 DOS opponents, a live
scoresheet in the browser and battery monitoring on the CoreP4X.

### Fixed

- On the Renaissance, the LEDs show the engine’s departure and arrival squares.
  A position check waits for an incoming move to finish. If the board misses a request,
  FemtoChess retries the read without playing the move twice. Thanks to Luigi for the
  game that reproduced the disconnect at 1,200 baud (#126, #379).
- Recover more reliably when a USB chessboard reconnects, and keep the interface
  responsive while checking the microSD card (#47, #48).
- Recover from captures on Mephisto machines and recognise resignations on the AVCC (#367).
- Read the history and author of each DOS program in all six catalogue languages (#209).

### Added

- Play 47 DOS programs including Battle Chess, Fritz, Chess Genius, HIARCS and Rebel
  with your own archives. See the [programs and settings](https://github.com/jromang/femtochess/blob/v0.3.2/tools/vintage/dos.md)
  for time controls and CoreP4X memory limits (#377).
- Run the standalone FemtoChess Vintage engine in a UCI chess interface (#359).
- Follow the live scoresheet in FemtoChess Web. On a trusted network you can choose
  to allow direct access without a PIN (#374, #376).
- Set different times for the two players and save clock choices in playing profiles
  (#219, #240). Choose how often each opening book plays its alternatives (#220, #342).
- Check the battery level and charging status on the CoreP4X and adjust power settings
  (#227). Illustrated quick guides are available in all six languages (#33).

## [0.3.1] - 2026-12-29

**Play by voice, share one board between several players and use a Novag machine's
own keypad in FemtoChess Web.** On a CoreP4X with an existing card, open **Settings › Updates**
to get the speech recognition files for your language.

### Added

- Touch the microphone and say a move, ask for a hint or the time left, take back a move or
  resign. Speech recognition runs locally in all six languages on the CoreP4X or computer (#104).
- Each local player can keep separate games, ratings, practice progress and opening repertoires.
  Choose a player on the board or in the browser, or play as a guest (#252).
- Play from the keyboard without an electronic board, invite an opponent on the local network
  or put up to eight spectator boards on a club display (#253, #106, #254).
- In a paired browser, hear moves through the phone using a local voice or one from the SD
  card. If the connection drops, the board takes over again (#255).
- Use the display and keypad of a supported Novag machine, including Primo and Diablo.
  Play a vintage tournament or compare two engines on the same position (#216, #256, #352).
- Explore more vintage machines, including the Tasc ChessMachine DR and chess cartridges
  for consoles and home computers. Bring your own game files. For the Tasc, the installer
  accepts the original version 3.1 floppy image (#364, #369).
- Ask the board to download a large HTTPS archive of your own ROMs directly. Follow progress
  on the device and cancel there. The browser still lets you choose individual sets (#70).
- Broadcast a local game, including a game between two people, after confirming on the device.
  You can also send a finished game to your Lichess account (#218, #215).
- Import a photograph of a diagram, hide the continuation to guess the next move and share
  a marked position with spectators without giving away the solution (#257, #258).
- The Windows launcher can find FemtoChess Web on the local network. Local tools can also
  read permitted data with a revocable read-only key (#230, #324).

### Changed

- Personal backups can include up to 1,024 ROM sets within the 64 MiB total limit. Importing
  a large collection uses fewer temporary files and recognises existing sets faster (#70).
- Choose a Web colour theme on the device. Keyboard navigation and accessible names work
  in all six languages, and the game library can filter by White and Black separately
  (#260, #231, #234).
- The CoreP4X stores resources in a more compact form and limits the memory used by
  translations when switching languages during a game (#371, #338).

### Fixed

- The CoreP4X keeps the screen steady while installing updates. You may still see a blue flash
  while installing this version because the previous version performs the installation (#259).
- After a power cut a vintage opponent replays the game with the clock stopped. If it cannot
  reproduce a move, the board explains what happened and lets another opponent finish (#337).
- Reopening a Novag panel shows a key still held after a disconnection. A late release
  leaves a new key press alone (#216).
- If a move arrives as the phone renews its request to announce moves, the browser
  retries once at the next position in the same game (#255).
- Cancelling a ROM installation reports an interrupted transfer instead of a card fault (#70).

## [0.3.0] - 2026-12-27

**FemtoChess Web answers again on the CoreP4X, where 0.2.9 closed every connection. Long sessions
with the tutor, Gaia and the voice no longer run out of memory, and the card is read without errors.**

If you lend the board an engine from a computer, update `femtochess-bridge` too, and pair them once
more.

### Added

- After a crash, the CoreP4X says so on Home and keeps a report on the card, `logs/crash.txt`, to send
  with an issue (#278).

### Changed

- When the CoreP4X crashes twice in a row, it starts without the card's content, so that a damaged
  file no longer keeps it from starting; Restart reads the card again. The previous firmware comes
  back only if that start fails too (#278).
- An update is installed only if it is the one you downloaded: a firmware put on the card by someone
  else, or an older one, is refused, even if FemtoChess signed it (#312).

- A board and the computer that lends it an engine now recognise each other, and their secret no longer
  crosses the network. **Update `femtochess-bridge` with the board, and pair them once more**
  (Settings › Computer engine) (#310).

### Fixed

- On the CoreP4X, a long session with Gaia or the tutor no longer runs out of memory: the voice went
  silent, the opening book and the opening tree were no longer read. Each search kept a little memory
  for good (#304).
- On the CoreP4X, playing much faster than the voice speaks no longer restarts the board: with the tutor
  and Gaia, the sentences still to be said filled the memory (#303).
- On the CoreP4X with the tutor, changing from Maia to another opponent no longer restarts the board
  for want of memory (#285).
- The CoreP4X no longer restarts when Gaia follows a very long line, as it may while you think with
  the tutor on (#304).
- A game no longer freezes when you move before the hint you asked for has come (#284).
- FemtoChess Web opens again on the CoreP4X. In 0.2.9 the board closed every connection (#311).
- The CoreP4X's card is read without errors while the board checks a file's fingerprint: an engine or a
  book could be missing until the next start. A block that is not read at the first try is read again
  (#304, #338).
- A garbled report from a Certabo or Tabutronic board that does not recognise the pieces no longer
  counts as pieces lifted or put down (#308).
- A CoreP4X whose screen no longer answers restarts by itself after 45 seconds (#278).
- **Sphinx Legend, Krypton Challenge and Regency.** These vintage machines ignored a third of their
  levels and stopped answering in most games, which counted as a resignation of theirs. They now play to
  the end, and may promote to another piece than a queen (#269).
- A vintage machine that stops answering, that shows no move in time or that cannot be told a move (many
  know no promotion but a queen's) no longer resigns: the game waits and says that it does not answer,
  and goes on if you take your move back (#280).
- One damaged endgame table no longer hides the others of its folder, and Gaia searches by itself where a
  table cannot be read (#280).
- A pairing with a computer that fails says why in your language, whatever the reason (#280).
- The board starts even when it cannot store what the computers of the network know it by (#280).
- FemtoChess Web says what went wrong, in place of "Invalid file or request", and no longer translates
  the names you gave: a collection called "Games" stays "Games" (#294).
- When the board refuses something, FemtoChess Web says why: a game in progress, a profile whose voice
  is missing, a full list, a file already on the card. It used to say that the board could not do it
  now, or that it did not answer (#293).
- Choosing an opening book in FemtoChess Web no longer opens the book list on the board's screen
  (#293).
- After a takeback, the clock waits while you put the pieces back, as the screen said (#273).
- The clock no longer starts again on a game that ended while the board was unplugged, nor on a mode
  changed during a pause (#273).
- When Lichess asks for fewer requests, the board leaves it alone as long as it asks, and says for how
  long. A move held up by this or by the network is sent again; it used to be lost after a 429 (#295).
- A connection to Lichess that died in silence no longer keeps a thread and its memory (#295).
- `femtochess-bridge` no longer lets strangers on the network open connections, or fill its window with
  requests, without limit (#310).
- A power cut while the board saves leaves the old file or the new one, for the settings, the rating,
  the puzzles, the openings, the profiles and the games. It could leave half of the settings, or none
  of your progress (#281).
- When one of your files is damaged, what can still be read is kept, a copy of the file stays on the card
  (`settings.toml.bad`), and Home says so. Your rating, your puzzles and your openings used to start
  again without a word (#281).
- One damaged Wi-Fi network no longer loses the others (#281).
- Playing profiles whose names hold brackets no longer all disappear at the next start (#281).
- FemtoChess Web gives back a backup of the puzzles made with 0.2.7 (#281).
- A damaged file on the card (the opening tree, the puzzles, Maia's weights, a voice, an archive of
  ROMs) is refused and named in the log. Some could restart the device (#272).
- The name of the network that the board opens to set Wi-Fi up no longer gives part of its password away
  (#283).
- Choosing the time zone in FemtoChess Web no longer opens the settings on the device (#287).
- Maia plays against your rating on Lichess as soon as Lichess gives it (#288).
- Texts that were cut short have room: a new release under Home's Settings, in five languages, and a few
  others in Spanish, French, Italian and Dutch (#291).

## [0.2.9] - 2026-12-25

**More reliable USB play on Saitek Renaissance, Chessnut Air, Bauerino and Sentio,
plus new ways to study openings and practise puzzles in FemtoChess Web.**

### Added

- **FemtoChess Web, opening repertoires.** Edit a repertoire in the browser, with its variations and
  comments, find the replies it lacks, then train it on the board (#247).
- **FemtoChess Web, your own openings.** From any position, see which of your games reached it, how
  they ended and where you first left your repertoire, then train that position (#249).
- **FemtoChess Web, moves compared.** Put the engine's score, Maia's estimate for a rating you choose
  and what players really played side by side (#248).
- **FemtoChess Web, puzzles of your own.** Write puzzles in collections, plan a session and resume it
  after a pause, on screen or on the board (#250).
- **FemtoChess Web, Lichess links.** Paste the link of a public game, study or chapter, look at what it
  holds and import it to the games or the repertoires (#251).

### Changed

- The installer page runs no script from another site (#309).
- FemtoChess Web draws its diagrams with the Cburnett pieces (#232).
- FemtoChess Web shows the live game before it loads the rest, and the browser keeps what it loaded until
  an update changes it (#294).

### Fixed

- **Saitek Renaissance.** Pressing **New Game** could briefly disconnect the board between games.
  FemtoChess waits for the board to finish resetting before sending commands. Wait for the starting
  position to appear before playing. We tested the fix on an emulated Renaissance with the Analyst D
  module at all four baud rates. Thanks to Luigi for the
  [report and log](https://femtochess.discourse.group/t/17/27) (#126).
- On Bauerino and Sentio boards, the lights for a completed move go out before the engine's reply
  lights up.
- FemtoChess recognises moves on Chessnut Air boards that send longer USB position reports.
- A UCI engine on another computer that stops answering no longer loses the game: the clock stops, the
  screen says so and the engine is asked again. When Gaia takes over, the screen names it (#275).
- A quote or a backslash in a book's, a voice's or a computer's name no longer resets every setting at
  the next start (#276).
- Someone else on the network can no longer finish a Lichess sign-in: its address now holds a code that
  only the screen shows (#311).
- A slow or silent browser no longer freezes FemtoChess Web for the others (#311).
- FemtoChess Web accepts file and profile names with brackets, such as `Najdorf [B90].pgn` (#277).
- On the CoreP4X, FemtoChess Web's server runs in the large memory, and a failure to start says why
  instead of blaming a missing network address (#92).

## [0.2.8] - 2026-12-24

**Tabutronic Bauerino USB support on desktop and new analysis and training tools in FemtoChess Web.**

### Added

- **Tabutronic Bauerino.** The desktop simulator recognises the board's USB reports and follows moves
  from the occupied squares. On the Bauerino, select **Settings › Board › Input › v1**, open **eBoard**
  and disconnect any Bluetooth app. In FemtoChess, choose the board's port and leave **Automatic**
  selected. **Certabo** also works with this port. Wait for the starting position before moving. This
  release uses classic v1 lights. eBoard Pro requires v2. Thanks to Eric (Tibono2) for the four USB
  logs. We still need a test on the physical board to confirm the USB connection and lights.
- **FemtoChess Web.** Explore variations while a local game is paused (#243). Review a finished game
  with an evaluation graph (#244), save turning points as exercises and practise missed moves on screen
  or on a physical board (#245). Open **Games › Results** to compare results by player, opponent or
  opening and follow rating and puzzle progress (#246).

## [0.2.7] - 2026-12-24

**Saitek Renaissance first-move fix, FemtoChess Web and a voice recorder for CoreP4X.**

### Added

- **FemtoChess Web.** Open **Settings › FemtoChess Web** on the simulator or CoreP4X, enable it and scan
  the QR code. Follow a game from your phone, share a spectator clock, edit a position, save playing
  profiles and back up your games and repertoires (#92). Use a trusted private network because the
  connection uses unencrypted HTTP.
- **Lend your voice.** The CoreP4X can record spoken samples using its built-in microphones to help
  develop voice commands (#104).

### Fixed

- **Saitek Renaissance.** After taking back the first move of a game as Black, the board could still
  read the sensors from Black's side. Your first move as White would then leave the LEDs flashing.
  FemtoChess checks the position and move list before restoring White on your side. Wait for the starting
  position to appear before playing. Tested on an emulated Renaissance with the Analyst D module at 9600
  baud. Thanks to Luigi for the [reports and logs](https://femtochess.discourse.group/t/17).

## [0.2.6] - 2026-12-24

**Chessnut Air USB fix, custom clocks and a personal rating.**

### Added

- **Custom clocks.** Choose **Custom** on the clock screen when starting a game. FemtoChess remembers
  one setting per type, including tournament controls, seconds per move, search depth and node limits.
  You can also give the engine an average time per move (#219).
- **Your rating.** Games against Maia and rated vintage opponents can update a personal Glicko-2 rating
  stored on your card. Maia can follow your rating. Mark a game as a guest game to leave it out, even
  after the game ends (#137).

### Fixed

- **Chessnut Air.** The repeated “Board disconnected” error reported on Windows 11. FemtoChess reads the
  USB interface's supported commands and skips the Bluetooth model query over USB. On Bluetooth, the
  CoreP4X asks for the model in a single message after three seconds. Tested with simulated Air and Move
  boards. Physical board feedback is welcome in the
  [forum thread](https://femtochess.discourse.group/t/chessnut-air-does-not-connect-via-usb/23).

## [0.2.5] - 2026-12-24

**Learn your openings on the board, hurry the engine, and switch sides.**

### Added

- **Openings.** A new tile on Home asks you for your own repertoire, line by line. Copy a PGN file with
  its variations (an exported Lichess study, for example) into a `repertoires/` folder on the microSD
  card, or train with one of the opening books. The lines you miss come back first, and the next one
  starts where it leaves the line you just played, so there is little to set up. You can also have the
  moves shown to learn them, and play on against the engine from a line's end (#101).
- **Move now, and switch sides.** While your opponent thinks, **Move now** makes it play the best move it
  has found. In the game's new **…** menu, **Switch sides** gives it your side and you the other. Both
  work with Gaia, with Maia and with most vintage programs: of the 492 played on their ROMs, 380 switch
  sides and 294 move at once. The others do not show the buttons (#214).

### Changed

- **Set up a position** is in the game's **…** menu.
- **CoreP4X.** The first screen comes in about 7.5 seconds, instead of 22.

### Fixed

- **Saitek OSA Link** (still experimental). Captures and castling no longer wait several seconds on the
  Renaissance, and a draw it declares ends the game (#126).

## [0.2.5-osa.2] - 2026-12-23

A preview for macOS, for a Saitek Renaissance with an Analyst D module.

### Fixed

- The five to six second delay reported when playing Black: FemtoChess uses the moves reported by the
  board directly, including captures and castling, ignores repeated moves and checks the full position
  when a move is uncertain (#126).

## [0.2.4] - 2026-12-23

**Solve puzzles on your board, and replay your games.**

### Added

- **Puzzles.** 399,729 Lichess puzzles, offline, by theme and level, with a rating of your own. Set up the
  position, find the move and play it on the board, then play the reply FemtoChess shows. The next puzzle
  is chosen close to the pieces already standing there, so there is less to set up. On the CoreP4X the
  puzzles are a new 17 MB file for the microSD card: tick **Puzzles** in **Settings › Updates**, or add it
  with the web installer. The desktop simulator includes them (#100).
- **Games.** The new tile on Home lists the games saved on the card and the PGN files you copy into its
  `games/` folder. Step through a game with the tutor's comments, replay it on the board move by move,
  take over from any position, or ask Gaia about it without touching the pieces (#91).
- A DGT board that shows up as a plain FTDI adapter is detected automatically.
- **Saitek OSA Link:** choose the speed set on the board (1200, 2400, 4800 or 9600 baud), and play Black on
  the Renaissance. Still experimental (#126).
- The startup screen shows the firmware's version.

### Changed

- **CoreP4X.** The microSD card is read at 40 MHz when the card allows it, for faster loading, and at 20 MHz
  if a check at startup finds any error (#48).

## [0.2.4-osa.1] - 2026-12-23

A preview for macOS, for a Saitek Renaissance with an Analyst D module and an OSA Link.

### Added

- The Saitek's speed can be chosen: 1200, 2400, 4800 or 9600 baud (#126).
- Black can be played from the starting position: FemtoChess turns the Saitek's sensors for this opening.

### Fixed

- Ordinary moves to empty squares no longer wait for a full board diagram.
- **Automatic** tries once more at the same speed when the board rejects the first probe.

## [0.2.3] - 2026-12-23

**The desktop simulator can record a USB connection attempt.**

### Added

- **A connection log.** If your chessboard does not connect, check **Log USB traffic**, click **Connect USB
  board** and wait at least 20 seconds. Quit and reopen FemtoChess, then click **Open logs folder**. Review
  the newest file before sharing it: USB traces can include moves and device identifiers. They are off by
  default, and nothing is uploaded automatically (#126).
- The [vintage catalogue](https://jromang.github.io/femtochess/vintage/) includes machine histories in six
  languages.

### Changed

- The Fidelity V11 and the Tasc R40 run faster on the CoreP4X (#229).

## [0.2.2] - 2026-12-22

**Try FemtoChess on your computer without a CoreP4X or an electronic chessboard.**

### Added

- **Desktop simulator** for Windows and macOS. Open it and choose **Play on the virtual board**: click a
  piece and its destination, then move the computer's piece when it replies. You can also select a
  compatible USB chessboard. It includes Maia-3 5M INT8, GaiaNet P4-B, Turochamp, MicroChess, opening names,
  the Varied book and ten English, French and German voices. All work offline.
- **Vintage machines**, including the Novag Star Sapphire and Tasc Final ChessCard, and a choice of optional
  cartridges (#209).
- Automatic detection of a Saitek OSA Link (#126).

### Fixed

- The CoreP4X's touchscreen keeps its state across transient bus errors (#228).

## [0.2.1] - 2026-12-21

The first release on GitHub. Earlier development builds need a one-time USB installation.

### Added

- Installation on the CoreP4X from a web page, which also prepares a FAT32 or exFAT microSD card.
- Signed updates from GitHub, over Ethernet or Wi-Fi.
- The Ethernet port, with Wi-Fi as a fallback, and WPA-Personal networks (#223).
- 425 vintage opponents, including ARM machines, with faster Fidelity emulation.

[Unreleased]: https://github.com/jromang/femtochess/compare/v0.3.7...main
[0.3.7]: https://github.com/jromang/femtochess/compare/v0.3.6...v0.3.7
[0.3.6]: https://github.com/jromang/femtochess/compare/v0.3.5...v0.3.6
[0.3.5]: https://github.com/jromang/femtochess/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/jromang/femtochess/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/jromang/femtochess/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/jromang/femtochess/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/jromang/femtochess/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/jromang/femtochess/compare/v0.2.9...v0.3.0
[0.2.9]: https://github.com/jromang/femtochess/compare/v0.2.8...v0.2.9
[0.2.8]: https://github.com/jromang/femtochess/compare/v0.2.7...v0.2.8
[0.2.7]: https://github.com/jromang/femtochess/compare/v0.2.6...v0.2.7
[0.2.6]: https://github.com/jromang/femtochess/compare/v0.2.5...v0.2.6
[0.2.5]: https://github.com/jromang/femtochess/compare/v0.2.4...v0.2.5
[0.2.5-osa.2]: https://github.com/jromang/femtochess/releases/tag/v0.2.5-osa.2
[0.2.4]: https://github.com/jromang/femtochess/compare/v0.2.3...v0.2.4
[0.2.4-osa.1]: https://github.com/jromang/femtochess/releases/tag/v0.2.4-osa.1
[0.2.3]: https://github.com/jromang/femtochess/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/jromang/femtochess/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/jromang/femtochess/releases/tag/v0.2.1
