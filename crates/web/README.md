# FemtoChess Web

## Pair a browser

1. Connect the CoreP4X or simulator and the phone to the same **trusted, private network**. Ethernet and Wi-Fi can share a LAN.
2. On the touchscreen, select **Settings → FemtoChess Web → Enable**.
3. Scan the QR code. Alternatively open the displayed HTTP address on port 8647 and type the ten-character PIN. On a network that resolves the device name, try `http://femtochess.local:8647/`. A simulator with no LAN address can use loopback.
4. Keep that tab open. Reloading it keeps the session. To pair another browser, disable the service and enable it again on the touchscreen.

The service starts disabled. A PIN lasts three minutes and allows six attempts. One successful pairing consumes it. **Disable** revokes the paired browser and all spectator links. Restarting the device also revokes them. Network address changes on the CoreP4X stop the service.

**HTTP traffic is unencrypted.** Other people in a position to observe or modify traffic on the network could see games, PINs and session tokens or control the device. Never forward this port to the Internet. Share a spectator link only with people allowed to watch. Treat both QR and spectator links as private. Pairing data is carried in the URL fragment and removed from the address bar. The paired browser keeps its token in session storage.

## Play and study

- **Play** follows the physical board. The clock display uses the device's remaining time and interpolates between live updates. Tap either clock to leave full-screen mode. **Spectator link** opens a read-only board and clock. During online play, the companion hides the controls, replay and analysis.
- **New game** prepares your opponent, side, level, clock, tutor, voice and opening book. You can save the combination as a playing profile. Check the physical board after taking back a move or resuming play.
- **Games** reads files from `games/`. Use **Collection** to switch to `repertoires/` for the same search, replay and export controls. Search player names, results, openings, dates and local tags. Select games for export or download all matching games. **Main line** exports the played moves without comments or variations. Replay follows the main line. Header edits, stars and tags stay in browser storage for this address. Edited headers are used on export. The source PGN stays on the card.
- Paste a PGN or select files. Each file is staged, checked and installed under a new name. The limit is 16 MiB per file and 256 KiB per game. Games must have a legal main line. **Repertoire** writes to `repertoires/`. Reload card content on the device before practising.
- **Analyse** lets you explore locally, edit a diagram or load FEN. **Play from here** and **Analyse on device** replace the session after confirmation, starting from the displayed position. Taking over from replay preserves the preceding main line (up to 512 plies). A standalone diagram starts a fresh history. **Train** turns tutor notes and saved turning points into exercises.
- **Vintage** lists machines, favourites, levels and links to their histories. To install your own ROMs, finish the active game. Select files, a directory or nested ZIPs. The browser recognises individual chips, offers complete sets and sends their bytes in catalogue order. The server verifies each SHA-256 and writes a stored ZIP under `engines/retro/`. Existing archives are preserved. Compatible cartridges are selectable in the new game dialog. A machine with its own timed levels shows their pace in place of the general time control.
- An optional public HTTPS download must permit browser access (CORS). An IPFS CID or `ipfs://CID/path` uses an HTTPS gateway after confirmation. The gateway learns the requested path and the client's IP address. This route verifies the ROMs against the catalogue. For independent verification of the **CID** or WebTorrent, use the [HTTPS installer](https://jromang.github.io/femtochess/#rom-link) and select the exported ROM ZIP here. No ROM data is distributed with the UI.
- **Settings** changes device preferences and displays board and storage status. The support report contains version, card capacity information, capabilities and engine names. Wi-Fi setup, Lichess sign-in, pairing computers and installing firmware remain on the device.

## Import a public Lichess link

1. Open **Games → Lichess** and paste the link to a public game, study or individual chapter. Choose **Preview**. The browser requests the [Lichess PGN export](https://lichess.org/api#tag/Studies/operation/studyAllChaptersPgn) over HTTPS, without sending cookies, the pairing token or a private player suffix. The board does not need Internet access for the import.
2. Check the titles and first moves. Choose **Games** for replay or **Repertoire** for opening practice. Chapters without moves and unsupported variants cannot be selected. Positions starting from a custom FEN are available in **Games** only. Use **All** to clear or select eligible entries, then check individual chapters. **Close** cancels a pending preview.
3. Choose **Import** to write the selected chapters in their original order to a new PGN file on the SD card. The original comments, variations, annotations and clock tags are retained. The repertoire editor requires legal lines from the standard starting position. If the editor cannot load the selected tree, choose **Games** to keep the original PGN for replay.

A preview is limited to 2 MiB and 128 entries, with up to 256 KiB per game including separators. If a study is too large, paste the link to a single chapter. For private or unavailable studies, use **Games → Import** with a PGN you have exported yourself. After a rate limit, wait at least one minute before trying again. The browser does not retry automatically.

## Edit an opening repertoire

1. Open **Games** and change **Collection** to **Repertoire**. Choose **New repertoire** and enter a title, or **Import** a PGN file, including an exported Lichess study. Use **Edit repertoire** on a chapter to open the whole file.
2. Select **White** or **Black** as the training side. **Flip** changes only the view. Tap a piece and its destination to add a move. Select an earlier move and play another continuation to create a branch. Tap a continuation to follow it. **Make main line** moves the selected variation to the front. **Delete** removes the move and everything below it after confirmation.
3. Edit the comment on the selected move. **Missing replies** cycles through positions where your side has no continuation. A reply supplied in another chapter or by transposition counts. Checkmates and stalemates need no reply.
4. Use **PGN** to download the whole study, including alternative lines. **Save** updates an existing file after confirmation when the board is idle. Close any active training session first. If another tab changed the original, save a copy or reopen it. The device tracks learning by filename and move sequence, so unchanged lines keep their scores under the same name. A copy starts separately.
5. Choose **Physical board** after saving. Confirm and follow the prompts on the device. It runs the same exercise as **Openings** on the touchscreen, with all chapters of the file available. Use the device to see the reply, ask for a hint or start the next line.

The editor supports standard chess from the initial position. A repertoire must be under 2 MiB, with up to 256 KiB per chapter, 20,000 moves, 63 nested variations and 240 characters per comment. Shorten long comments before saving. Split larger studies first. Consolidate duplicate continuations under the same move. The original remains available through the collection even if the editor cannot load it.

## Find openings in your games

Open **Games → Personal opening explorer** to start from the initial position. For a different position, choose **Explore variations → My games** from live play or a diagram. Confirm the pause if a game is running. Tap a move in the results table or on the board to narrow the search. **Back** returns to the previous position.

- **Position** shows how many indexed games reached this position. A game counts once, at its first visit, even after a repetition. Move order and clocks can differ. The pieces, side to move, castling rights and legal en passant captures must match. A game ending here appears in the list without contributing a reply.
- **My games** and **Opening tree** show wins, draws and losses for the side to move. A question mark counts unknown results separately. Fewer than five matching games trigger a small sample warning. The tree column covers up to eight popular moves, using the optional Elo band in **Compare moves**. A dash means no displayed entry for that move.
- Search for either player. Select a repertoire and side to restrict the player search to that colour. **First departure** marks the first move in each matching game where the chosen side played outside the available replies. All chapters and alternative lines count, including transpositions. The explorer skips positions without a repertoire reply.
- **Replay** opens the game at the matched position. Tap the departure move to replay from just before it. If the game was running before exploration, confirm resuming it before replay. To practise instead, choose a suggested reply and tap **Add to training**. Find the exercise under **Train** in this browser.

The browser reads one card file at a time and discards the index when you close **My games**. A scan covers up to 2,048 files, 2,048 games, 100,000 half-moves or 8 MiB of indexed PGN, whichever comes first. The panel flags a partial index and reports skipped entries, including unreadable games, games over 64 KiB and files over 16 MiB. The original PGNs stay unchanged.

## Follow your progress

Open **Games → Results**. The browser reads the selected collection and applies the current search and header edits. Choose a player, including **Guest**, to see wins, draws, losses and unfinished games (`*`). Expand **Opponent** to compare engines, **Opening** to compare lines, or **Players** for the full standings. The assistance filter applies to these results.

- New local games identify the program side with `WhiteType` or `BlackType`. The `FemtoAids` tag records a hint, takeback, side switch, forced move or explicit `none`. Older records without this information appear under **Unknown**. A missing date still counts towards results. The Elo chart uses up to 64 dated ratings from PGN headers in chronological order.
- **Marked errors per game** counts main-line moves marked `?`, `??`, `?!`, their numeric equivalents or tutor corrections. Each move counts once. Games without move assessments show a dash and stay outside the average. Select an entry under **Replay** to jump to the player's first marked error or first timed move. Replay shows elapsed time (`[%emt]`) and remaining time (`[%clk]`) when present.
- **On device** shows the board owner's estimate over the last ten counted games. If the puzzle pack is available, it also shows solved and failed attempts, the current streak and up to 32 recent puzzle ratings. These figures are independent of the search and selected player. New puzzle history starts with the next attempt on older profiles. Progress is unavailable to spectators and during online play.

## Train from mistakes

In **Train**, choose a player or use **New player** to keep separate scores on a shared browser. Search by the name of the player who made the mistake in the original game. **Start** puts missed positions first, followed by new and solved ones. **Repeat missed** runs just the positions that still need work.

- Import a PGN with tutor suggestions in any of the six supported languages. The browser reads the suggested move in the position **before** the mistake. It skips illegal suggestions and moves identical to the one played.
- In **Games → Replay**, run **Analyse game**, then **Add to training** to save turning points with a legal alternative. The browser merges duplicates using piece placement, turn, castling rights and legal en passant captures. Up to 256 recent review positions and 512 distinct exercises are available.
- Try a move on screen. A wrong legal move or **Show solution** counts as one miss and puts the exercise at the end of the series. Finding the move on a fresh attempt clears the miss. Scores show first-try successes out of attempts.
- To use an idle e-board, choose **Physical board** and confirm setup. Match the diagram using the highlighted corrections. Play the move, then choose **Check move**. On a board with occupancy sensors, check piece identities yourself. If multiple moves match the sensors, choose the move on screen. Restore the original position before choosing **Play → Resume**. The device stays paused until you resume it.

The exercise collection is shared in this browser. Player names (up to 16 including Player and Guest), the last 512 results by position per player and saved review exercises use local storage for this address. They are separate from device profiles and the SD card backup. Clearing site data removes them. Training leaves the PGN unchanged.

## Puzzle collections and sessions

Open **Train → Puzzle collections**. Try the three **Endgames** examples or choose **New puzzle**. Enter a collection name to create one or reuse an existing name. You can also use **Save as puzzle** on an exercise or in **Analyse** after setting up the position. Edit a puzzle to move it to another collection. Deleting its last puzzle removes the collection.

- Choose **Find the move**, **Win** or **Defend**. Enter the solution in standard English algebraic notation or coordinate notation, including the opponent’s replies. Start and end with the trainee’s move. A line has up to 15 half-moves. For example, try `c8=R Ka6 Ra8#` in the last endgame. The editor checks legality and rejects a draw in a winning line. The objective labels describe your intended exercise. Grading compares the chosen line exactly, so other winning moves can still count as misses.
- Pick a goal and a session length of 1, 3, 5, 10 or 20 puzzles. **Start session** puts missed exercises first. **Repeat missed** uses just those exercises. To plan a session for later, choose a local date and time and select **Schedule**. The saved session appears in **Train** and starts when you select it. No notification or automatic start is needed.
- The browser plays the opponent’s replies. On a physical board, match the new diagram after each reply before playing again. Choose the promotion piece explicitly if the sensors report only occupancy. Use **On screen** to switch back to entering moves in the browser.
- **Resume session** recovers the next decision after a pause or reload, including any previous mistake on that attempt. Reconnect the physical board explicitly. A missed puzzle returns at the end of the session. Revealing the answer counts once. Each player can have one planned or interrupted session. The browser stores a copy of the puzzles in that session, so editing the collection leaves it intact.

The browser stores up to 128 custom puzzles across collections. Players share the collections, with separate progress for each player and solution line. Clearing site data removes these puzzles and sessions. The card backup does not include them.

## Analyse a finished game

Choose **Games → Replay → Analyse game** or **Replay** on the live screen after a game ends. This option appears for games with a result or a terminal position, up to 512 half-moves. A paired browser requests one main-line position at a time, starting before the first move. The board uses local Syzygy tables when possible, otherwise it requests one engine line with a 700 ms search budget. Without an evaluation, replay remains available.

- The graph shows the evaluation from White’s perspective. Higher favours White. The blue cursor follows the selected position. Tap the graph, use the arrow keys or press Home or End to jump through the game.
- Orange markers highlight up to five moves where the mover’s evaluation dropped by at least 12 percentage points on FemtoChess’s evaluation scale. Tap a turning point to compare the scores before and after the move. An alternative appears when the engine preferred another move.
- **Cancel analysis** keeps the points already calculated. **Resume analysis** continues while the replay is open. Starting live play on the board interrupts analysis without pausing the game. Leaving replay discards the graph. The original comments, variations and annotations remain in the PGN.

## Explore variations

Choose **Explore variations** in **Play** or from a diagram in **Analyse**. Confirm the pause to stop the clocks. This is available to the paired player in local games only. Trial moves stay in this browser and never enter the game PGN.

- Tap two squares to try a move. Select an earlier move or **Back** and try another reply. The **↳** buttons revisit saved branches. The browser keeps up to 128 positions including the starting position.
- Tap an engine line to try its first move. The blue arrow shows the first suggestion. Scores are from White’s perspective. The device checks installed Syzygy tables first, then uses its configured analyst (Gaia or paired UCI, with Gaia fallback when available). Each search requests up to three lines for four seconds. Positions can still be explored without an engine.
- With an opening tree on the SD card, select any of the eight most played replies. The counts give wins, draws and losses for the side to move. The rating is the mean for that move.
- **Compare moves** puts each candidate on one row. The analyst gives a score for White. **Maia Elo** estimates how often a player at that rating would choose the move against an equally rated opponent, using the displayed position alone. Changing it leaves your opponent and game settings intact.
- **Played** gives the frequency and number of games in the installed opening tree. Choose **Same Elo band** to restrict games by the rating of the player to move. The displayed limits come from that tree. Filtering happens before ranking. Frequencies use all games recorded for this position and filter, including moves below the top eight.
- Tap a move in the table to explore it. A dash means the source has no entry among its displayed candidates (up to three analyst lines, eight Maia predictions and eight played moves). Missing models or a missing tree leave the other sources usable. Devices with room for one engine keep the current opponent.
- Turn on **Arrows** and tap the start and end squares to add an orange arrow. Repeat to remove one, or use **Clear arrows**. Each position keeps up to eight annotations. **PNG** includes the visible arrows and board orientation.
- **Return to game** or another tab discards the branches. A game paused before exploration stays paused. If the physical board changed, restore it before pressing **Resume**. If the connection drops, the device releases the analysis after 15 seconds without a poll and leaves the clocks paused.

## Set up a position

Open **Analyse** in a paired browser. The diagram starts at the current position. **Flip** turns only the diagram. The square names and FEN stay the same.

- Paste a standard six-field FEN and choose **Import**. The device checks the position before it replaces the diagram. **Copy FEN** copies the field or selects it for manual copying when clipboard access is unavailable on the local network.
- Open **Setup**, choose a piece, then tap squares to place it. Tap **×** to erase pieces or **Clear board** to start from scratch. **Take back** reverses up to 64 diagram edits. Set the side to move, castling rights and any en passant target. Choose **Play** inside Setup to check the diagram and try moves locally.
- **Physical board** reads the pieces on a recognition board, keeping the side selected in the editor. Set castling and en passant separately. The sensors cannot determine the previous moves.
- **Guide placement** asks to pause the game. The marked squares update as pieces move. A letter names the piece to place (uppercase for White) and **×** means to clear that square. With a Sentio, keep White on the board's first rank. Only occupied squares can be compared. Check each piece and colour yourself.
- **Resume** continues the original game. If you leave the editor during placement, the game stays paused until you resume it or confirm a replacement. **Play from here** and **Analyse on device** each ask for confirmation before replacing the game. On a Sentio the confirmed diagram supplies the piece identities, and move tracking starts once the occupied squares match.

## Update the firmware and SD card

Open **Settings → Updates** in a paired browser. The panel shows the installed version and the result of the last check. Finish the game before checking for updates or starting a download.

1. Select **Check now**. The device checks its configured release source and verifies the signed manifest. Only firmware for this board and newer than the running version is offered.
2. Review the files, removals and optional items. Tick the items you want. The selection is shared with the touchscreen. If it changes elsewhere, review it again before confirming the download.
3. Select **Download** and confirm the size. The device downloads to the SD card. The panel shows the current file, progress and any error. You can cancel during the transfer or retry a failed download once the connection is back. Closing the panel leaves the transfer running.
4. Select **Open on device** to display the update screen. Confirm the restart on the touchscreen to install the firmware or start using the new content. The browser has no install or restart command.

## Use a playing profile

In **Play → New game**, set up a game or tap a saved name to load it. Check the opponent, colour and clock. **Start** commits the choices. Close the dialog to return to the current game without applying them.

- **Save** keeps a profile in this browser. **Save on device** makes it available on the touchscreen and to any browser paired later. The card holds up to 12 profiles. Use a unique name of up to 24 characters.
- To edit or rename a profile, select it, change the controls, then save to the same place. To keep the original and make another version, use **Duplicate** and enter a different name. **Delete** asks for confirmation.
- On the touchscreen, open **Settings → Playing profiles**. Tap a profile to review the next game, or **Save as new profile** to keep the current setup under a numbered name. You can rename it in the browser. The card stores profiles in `config/profiles.json`.
- A missing engine, ROM, module, book or voice is marked **Unavailable**. Restore the asset or choose a replacement in the browser. A vintage machine with timed levels uses its own clock.
- To move a profile between the device and the browser, select it and save to the other location. The library ZIP includes the browser copies. To carry a device profile in that ZIP, save a browser copy before exporting.

## Back up a library or move it to another board

1. Pair your own browser and open **Games → Backup** or **Settings → Backup**. The ZIP always contains both PGN collections, including original names, comments and variations, plus this browser's profiles, tags, stars and header edits. Search filters and selections have no effect.
2. Open **Include in ZIP** for the optional groups below. Leave both unchecked for a library-only ZIP compatible with the original backup format. Choose **Download ZIP**.
3. On the destination, pair a browser and open **Backup**. Select the original ZIP and choose **Preview**. Expand **Contents** to see new files (+), identical files (=) and conflicts (×). You can close the dialog here without changing anything.
4. Select any optional groups you want to add. Choose **Restore**. The board keeps existing files and the browser keeps existing profiles and edits. The browser attaches missing annotations only to successfully added or identical PGNs. A conflicting PGN keeps its own annotations.
5. Check the restored count and any rejected filenames. Closing the dialog stops further transfers. Files already committed remain on the card. Preview the same archive again to continue.

**Device settings and progress** transfers saved preferences, game rating history, puzzle progress and opening practice records. Each record is a separate file. A board with its own settings keeps them, even if it can accept missing progress files. Install the corresponding puzzle, voice and book packs separately. The transfer excludes account credentials, network credentials, remote computer pairing data and browser tokens.

**Personal ROMs** transfers only complete sets you own from the card's `engines/retro/` directory. The board checks each chip against the built-in catalogue and sends only the verified chip bytes. During restore the browser checks them again and the board rebuilds each set as a ZIP. Extra files from the original ROM archives are excluded. If export fails on a damaged set, check the indicated file or uncheck this option to export the rest of the library.

For optional transfers, finish any game or training and leave the device idle. A paired controller can access personal data, including ROMs. Use a trusted network, disable the service when done and keep the unencrypted, unsigned ZIP private. Restore only your own backups. The browser verifies the archive and each file's SHA-256. The board independently validates PGN moves, preferences and progress.

The ZIP limit is 64 MiB total, with up to 2,048 PGNs of at most 16 MiB each, 512 ROM sets (up to 2 MiB per source ZIP), four device records of at most 64 KiB each and 4 MiB of metadata. Keep the ZIP in its original uncompressed format.

## Implementation and tests

The app owns the session and services one bounded request per tick. The HTTP worker uses httparse, Tungstenite and a fixed limit of four live sockets. The socket streams snapshots, including after reconnect. HTTP actions carry the game ID, ply and FEN so a delayed command cannot change another position. File transfers are serial. A large import can delay browser updates. The board and its clock continue on the application thread.

Cargo compresses the static assets at build time with flate2. No JavaScript toolchain or CDN is needed to build or open the local UI. The vendored files include their licences in `assets/`.

| Component | Purpose |
| --- | --- |
| [Simple.css 2.3.8](https://simplecss.org/) | Typography, forms and controls with local layout overrides |
| [chess.js 1.4.0](https://github.com/jhlywa/chess.js) | PGN replay, FEN and legal local moves. The local bundle also exports its parser (`os` as `parsePgn`) for move marks and clocks. Preserve that export when updating. |
| [@noble/hashes 2.0.1](https://github.com/paulmillr/noble-hashes) | SHA-256 for local HTTP pages where Web Crypto may be unavailable |
| [Cburnett](https://github.com/jromang/rookstudio/tree/1523887bad7063195d2aa85d8bd71b29eb0b100c/gui/assets/pieces/cburnett) | Black and white SVG pieces by Colin M.L. Burnett (BSD 3-Clause). The board, editor and PNG exports share one sheet with six columns (KQRBNP) and two rows (White, Black). |

From the repository root, with Chromium available to Playwright, run

```sh
cargo test -p femtochess-app -p femtochess-core -p femtochess-web -p femtochess-ui-model -p femtochess-update
cargo test -p femtochess-retro --lib streamed_set_matches
node --test tools/installer/test.mjs tools/web/test.mjs
uv run --with playwright python tools/web/smoke.py
```

To measure a comparison on Linux, set an absolute path to a card containing Gaia’s gaianet-p4b-n3200 and Maia-3 5M int8 weights. Run only this test so unrelated tests do not inflate the peak.

```sh
FEMTO_WEB_MODELS=/path/to/card cargo test -p femtochess-app --lib web_comparison_memory -- --ignored --nocapture
```

With the starting position at Elo 1600, a debug run measured 8,460 KiB resident before app creation and a peak of 47,916 KiB with both engines. This covers the Linux test process without a GUI. Measure free heap separately on the CoreP4X.

The smoke test starts a loopback-only server with the real app, a simulated board and a temporary card. It checks QR pairing, spectator access, repertoire editing and training, move comparison and rating changes, personal opening searches and training from a repertoire departure, player results, rating and puzzle history, timed replay, takeover, tutor exercises, scheduled puzzles, resumed underpromotion practice on a simulated board, manual PIN entry in French, a vintage engine playing the first move and a two-card backup and restore, including cancellation, duplicate detection and a same-name conflict. The position checks cover editing, FEN import and copying, a flipped board, occupancy-only guidance and cancelling a replacement. It also checks reconnecting to the update panel, selecting content, downloading a signed test release and handing off to the touchscreen. Set `WEB_SCREENSHOTS` to an existing directory to keep screenshots. Track hardware checks and further work in [#92](https://github.com/jromang/femtochess/issues/92).
