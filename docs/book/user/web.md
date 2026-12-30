# FemtoChess Web

## Pair a browser

1. Connect the CoreP4X or simulator and the phone to the same **trusted, private network**. Ethernet and Wi-Fi can share a LAN.
2. On the touchscreen, select **Settings → FemtoChess Web → Enable**.
3. Scan the QR code. Alternatively open the displayed HTTP address on port 8647 and type the ten-character PIN. On a network that resolves the device name, try `http://femtochess.local:8647/`. A simulator with no LAN address can use loopback.
4. Keep that tab open. Reloading it keeps the session. To pair another browser, disable the service and enable it again on the touchscreen.

### Open the board from Windows

With Web enabled on the CoreP4X, start the [desktop application](simulator.md)
and choose **Open my FemtoChess**. The app looks for the board on your local
network and opens your default browser. If several boards answer, select the
address on the touchscreen and click **Open my FemtoChess** again. Check the
address against the screen before entering the PIN. The app never asks for it.

This works even if Windows cannot resolve `femtochess.local`. It needs a private
IPv4 network that allows local multicast. If discovery fails, enter the address
on the touchscreen directly in your browser. If your version of the desktop
app lacks the button, the same address works without the app.

### Open FemtoChess Web without typing a PIN

On the CoreP4X or simulator, open **Settings → FemtoChess Web → Disable PIN**
and confirm on the device screen. **Anyone who can reach the Web service can then control
FemtoChess and access personal data.** Only use this option on a trusted private network.

Choose **Enable** and bookmark the address shown on screen, or scan the QR code. Either opens the
game directly. The device keeps the PIN setting locally across restarts and leaves Web off at
startup. Browser backups cannot change this setting.

Choose **Require PIN** to restore pairing. Changing the PIN setting stops Web and disconnects
existing browsers. Choose **Enable** to start a new session.

### Pairing and reconnection

The service starts disabled. A PIN lasts three minutes and allows six attempts. One successful pairing consumes it. **Stop Web** disconnects all browsers and revokes all spectator links. Restarting the device also revokes them. Network address changes on the CoreP4X stop the service.

If **Enable** shows **Offline**, open **Settings → Wi-Fi** and check for a Wi-Fi or
Ethernet address. The temporary Wi-Fi setup network only lets you configure the
connection. After an unsuccessful attempt the board retries remembered networks
after about a minute. Once an address appears, reconnect the phone to your LAN
and select **Enable** again. If you connect or disconnect an Ethernet cable and
the address changes, pair again using the new QR code.

**HTTP traffic is unencrypted.** Other people in a position to observe or modify traffic on the network could see games, PINs and session tokens or control the device. Never forward this port to the Internet. Share a spectator link only with people allowed to watch. Treat both QR and spectator links as private. Pairing data is carried in the URL fragment and removed from the address bar. The paired browser keeps its token in session storage.

Choose **Green**, **Slate** or **Walnut** under **Settings → FemtoChess Web** on the device. Green restores the original colours. You can choose a palette with the service off. Connected players and spectators see changes immediately. The setting survives a restart and also applies to exported board diagrams.

To connect a script or a local overlay, open **Settings → Read-only API keys** in the paired browser. Give each client only the permission it needs. You can revoke a key while the browser stays connected. See the [local API and example client](web-api.md).

In **Settings**, the paired browser shows remembered Wi-Fi names, the signed-in Lichess account and paired UCI computers found on the network. Use **UCI** to search from the device and then refresh the connections. The passwords, tokens and pairing codes stay on the device.

To forget a network, sign out, switch engine or remove a pairing, confirm on the touchscreen within one minute. You can cancel there. Leaving an active Wi-Fi network may end the Web session. A game in progress blocks these changes.

## Play and study

To hear local moves through headphones, open **Settings → On this phone**. Try **Play a sample**, set the volume and enable **Announce moves**. By default, the tab uses an installed voice in the browser’s language. Remote voices are excluded. A new tab, a reload or an online game requires enabling speech again.

To hear the same voice as the device, select a voice on the device and tick **Use the voice from the SD card** on the paired page. Its name appears beside the option. The first sample loads the voice into this tab, so allow a few seconds. Keep the tab visible. If your browser cannot play the recording, clear the option and enable announcements again to use an installed voice.

Choose **Speak moves on this phone only** to avoid hearing the same move twice. The device hands over move announcements after the sample finishes. It keeps its other cues and its saved voice settings. Hiding the tab, changing the voice source, turning speech off or setting phone volume to zero releases the handover. If the connection drops, the device resumes its own move announcements within five seconds. A move during that interval may go unheard. Missed moves are not replayed.

Open **Spectator link** to show a QR code for the current game. Share it only with people you trust on the same local network. Stop FemtoChess Web on the device to revoke the link.

Choose **Club dashboard** there to open a separate read-only window. Paste a spectator link for each additional board, up to eight in total. Use each board’s numeric local address when several have the same network name. A disconnected board retains the last position and stops counting down while it reconnects. **Project / OBS** hides the controls. Press Escape or tap the projection to return. The dashboard forgets the links on reload.

Use **Tab** to reach the board in the analysis editor. The arrow keys follow the orientation on screen. **Home** and **End** jump to the first and last squares. Use **Enter** or **Space** to select a square, then move to the destination and select it. Press **Tab** again to leave the board. The live board is read-only. **Escape** closes a dialogue or the full-screen clock.

- **Play** follows the physical board. The clock display uses the device's remaining time and interpolates between live updates. Tap either clock to leave full-screen mode. **Spectator link** opens a read-only board and clock. During online play, the companion hides the controls, replay and analysis.
- In a local game, choose **Play → Scoresheet** to hide the diagram and see both clocks and the latest move in large type. When the computer replies, copy the move shown onto your board. The numbered list scrolls to the move once the board confirms it. Choose **Chessboard** to switch back. Play continues while you switch, and the browser remembers your choice for this player.
- **New game** prepares your opponent, side, level, clock, tutor, voice and opening book. You can save the combination as a playing profile. Check the physical board after taking back a move or resuming play.
- **Games** reads files from `games/`. Search player names, results, openings, dates and local tags. Use **White** and **Black** to filter by the player on either side or both. **Download** exports the ticked games that match the filters. If none of the matches are ticked, it exports all matches across pages. **Main line** exports the played moves without comments or variations. Replay follows the main line. Header edits, stars and tags stay in browser storage for this address. Edited headers are used for search and export. The source PGN stays on the card. Use **Collection** to browse, replay and export files from `repertoires/`.
- Paste a PGN or select files. Each file is staged, checked and installed under a new name. The limit is 16 MiB per file and 256 KiB per game. Games must have a legal main line. **Repertoire** writes to `repertoires/`. Reload card content on the device before practising.
- **Analyse** lets you explore locally, edit a diagram or load FEN. **Play from here** and **Analyse on device** replace the session after confirmation, starting from the displayed position. Taking over from replay preserves the preceding main line (up to 512 plies). A standalone diagram starts a fresh history. **Train** turns tutor notes and saved turning points into exercises.
- **Vintage** lists machines, favourites, levels and links to their histories. You can search and play as soon as the first machines appear. The list keeps your filters as more entries arrive. **Installed** includes built-in programs and complete ROM sets. An incomplete or damaged archive is listed separately from a missing one. The processor filter and **Random** become available once the full catalogue has loaded. **Random** chooses a playable machine matching the filters.
- To install your own ROMs, finish the active game. Select files, a directory or nested ZIPs. The browser recognises individual chips, offers complete sets and sends their bytes in catalogue order. The server verifies each SHA-256 and writes a stored ZIP under `engines/retro/`. Existing archives are preserved. Compatible cartridges are selectable in the new game dialog. A machine with its own timed levels shows their pace in place of the general time control.
- An optional public HTTPS download must permit browser access (CORS). An IPFS CID or `ipfs://CID/path` uses an HTTPS gateway after confirmation. The gateway learns the requested path and the client's IP address. This route verifies the ROMs against the catalogue. For independent verification of the **CID** or WebTorrent, use the [HTTPS installer](https://jromang.github.io/femtochess/#rom-link) and select the exported ROM ZIP here. No ROM data is distributed with the UI.
- **Settings** changes device preferences and displays board and storage status. The support report contains version, card capacity information, capabilities and engine names. Wi-Fi setup, Lichess sign-in, pairing computers and installing firmware remain on the device.

### Request a Lichess broadcast

Before the first move of a local game, open **Play → Lichess broadcast**. Follow the
[device instructions](at-the-board.md#broadcast-a-local-game) to allow broadcasting
on your Lichess account. Enter an event and round name, each 3 to 80 characters long.
Set the delay in seconds, from 0 to 3,600, and choose **Request broadcast**.

The device asks for confirmation. Choose **Go live** on its screen to start sharing.
Anyone with the unlisted link can see the names and moves. The QR code on the device
opens the broadcast. Keep your browser pairing code private.

Choose **Stop broadcasting** to stop sending moves and continue playing locally.
Moves already sent remain on Lichess.

### Download a ROM archive on the device

For large ZIP files, choose **Vintage → Import**, paste a public HTTPS link and choose the device download. Confirm only if you own the ROMs and want to install **every** complete set. The device contacts the host directly, so the browser's CORS rules do not apply. Use the browser import for an IPFS link or to select individual sets.

Leave space on the SD card for the download (up to 512 MiB), nested archives and installed sets. The device checks the chips against its catalogue and keeps existing sets. Follow progress on either screen. Hiding the device screen or closing the browser leaves the job running. Reopen **Import** to check the results or cancel. Cancellation removes temporary files and keeps sets already installed.

### Run a Vintage tournament

On the development version, open **Vintage → Vintage tournament** in your paired browser.
Finish any game or analysis on the device first. The match uses the built-in MicroChess 1976
(Super Blitz, unthrottled) and Turochamp 1948. You need no ROMs or physical pieces.

1. Keep the starting position or paste a six-field FEN. Enter up to three lines of English
   algebraic moves, without move numbers, such as `e4 e5 Nf3 Nc6 Bc4`. Each line starts from
   the same diagram. Clear the box to play from that diagram without an opening.
2. **Compare moves** asks both programs to play the same side after the first line. It shows
   the two replies and the time each program spent thinking.
3. Pick **1+0**, **3+2** or **5+3** (minutes per side plus seconds per move) and choose **Start**.
   The programs play each line twice, swapping colours. Only search time counts. A program
   that runs out of time loses before the increment is added. Repetition, the fifty-move
   rule and the limit of 256 half-moves can end a game in a draw.
4. Choose **Pause** or leave the page. Return to the same address in the same browser and
   player account, open the tournament and choose **Resume**. The browser saves each completed
   turn. If the connection drops during a search, that turn is calculated again. Guests lose
   the match on leaving. Clearing browser data also removes the match.
5. **PGN** downloads the games with colours, round numbers, time control and results, including
   any unfinished game. Download before choosing **Discard** to start a new tournament.

### Compare engines

Open **Explore variations** and pause the game. The analyst can show several lines for one position. Select the circle beside a line to change the arrow and the evaluation bar. Select the moves themselves to explore that continuation. Scores and the white portion of the bar are always from White's perspective.

To compare independent engines, first find and pair the computers in the device settings. Choose **Compare engines** and tick up to three additional computers. The device sends the starting diagram and the moves in the selected branch to those computers on the local network. The choices last for this exploration. The additional engines search in turn with the same four-second budget. Each result shows its depth and elapsed search time. You can continue with the other results if one computer disconnects.

**Compare moves** shows Maia's predictions and results from human games alongside the analyst. Turning off **Compare engines** stops the extra searches. Returning to the game ends the exploration.

### Play with a keyboard

In a paired browser, open a local game and choose **Play by keyboard**. Confirm to start without an electronic board or take over the current position. Type a move in English algebraic notation (`Nf3`, `O-O`, `e8=Q`) or coordinates (`g1f3`, `e7e8q`) and press Enter. The computer's replies appear automatically. The normal clock runs even while you refresh the page, so pause before taking a break.

While **Keyboard input** is shown, moving the pieces on a connected board has no effect on the game. Set up the position shown on screen, then choose **Return to board** and confirm. If the pieces do not match, correct them and try again. Spectators cannot take control. Keyboard play is unavailable for online games.

### Import a photographed diagram

Choose **Analyse → Import a diagram** and select a JPEG or PNG of a printed chess diagram. Use a straight, well-lit view. If the image has margins, mark the four board corners clockwise from the top left. Choose **Preview**. The browser compares the diagram with the built-in piece shapes. The photo stays on your phone or computer.

Check every square, especially those marked in orange. Different fonts, shadows and grid lines can cause mistakes. If Black is at the bottom, choose **Flip** to change the coordinates. Select a square, pick the right piece or an empty square and confirm. **Open editor** creates an editable position with White to move and no assumed castling or en passant rights. Check these settings before using the position. The import itself does not change the live game.

### Play someone on the local network

Set up the starting position on the electronic board. In a paired browser choose **Invite a player**, then choose the **guest’s colour**. Send the player link privately to the other player on your local network. Anyone who receives this link can play that colour until you end the invitation. A spectator link remains read-only.

The guest types moves using English algebraic notation or coordinates. Follow the display to play each guest move on the electronic board, then reply on the board. The guest can refresh the tab or reopen the link. To stop the match and invalidate the link, choose **End invitation**. Turning off FemtoChess Web also ends the invitation. An invitation cannot be resumed after a restart.

## Check the board and download a report

Open **Settings → Diagnostics** in a paired browser. The connection and sensor readings follow the board while the page is open. If a Certabo is learning its pieces, set up the starting position and place any spare queens on d3 and d6. Wait for the instructions to disappear before starting play.

Choose **Download** to save `diagnostics.json` locally. Review it before sharing it. The report lists the firmware version, hardware capabilities, available engine types, free space and connection status. It also contains recent diagnostic events, identified by subsystem, severity, source line and seconds since startup. On the CoreP4X, memory readings are in bytes. The event history occupies up to 64 KiB in memory. The dropped count includes older entries that have been overwritten.

The device keeps up to 128 warnings and errors in `logs/diagnostics.json` on a writable card. Writes run in the background when idle. A sudden power cut can lose the latest entries. The report omits the console text, network and account names, addresses, players, moves and piece positions.

### Practise with a recorded game

Open a replay and choose **Guess the next move** at any position. The move list, notes and analysis disappear. Enter the move in English algebraic notation or coordinates. A legal alternative lets you try again. **Hand and Brain** names only the piece to move. **Show solution** reveals a single move and continues the exercise. **Back** returns to the replay. The recorded game stays unchanged.

Open **Annotate and share** to mark a square (`f3`) or draw an arrow (`f2f3`). Enter the same coordinates again to remove a mark. Use **PNG** to save a diagram to share with a student. The marks belong to the displayed position and disappear when you advance.

## Update the firmware and SD card

Open **Settings → Updates** in a paired browser. The panel shows the installed version and the result of the last check. Finish the game before checking for updates or starting a download.

1. Select **Check now**. The device checks its configured release source and verifies the signed manifest. Only firmware for this board and newer than the running version is offered.
2. Review the files, removals and optional items. Tick the items you want. The selection is shared with the touchscreen. If it changes elsewhere, review it again before confirming the download.
3. Select **Download** and confirm the size. The device downloads to the SD card. The panel shows the current file, progress and any error. You can cancel during the transfer or retry a failed download once the connection is back. Closing the panel leaves the transfer running.
4. Select **Open on device** to display the update screen. Confirm the restart on the touchscreen to install the firmware or start using the new content. The browser has no install or restart command.

After a check, **Installed** lists the managed items that the signed release recognises on the card. Choose **Verify** beside an item to compare its files with that release. A missing file or a mismatch adds a repair to the proposed update. Check the entire proposal before choosing **Download**. Verification alone does not change the card. If the device cannot read a file, check the card before retrying. Your personal files are outside the inventory.

## Choose who plays

Open **Settings → Local players** in the paired browser to add or rename a player. Choose a name here
or on the device under **Settings → Local player**. Both screens follow the same choice. Finish the
game or exercise first. Close the library on the device and save edits in the browser before switching.

The first player keeps the existing games, rating, repertoire and progress. Up to 16 players can
share a card. Renaming a player keeps their files and the original PGN headers. The device remembers
the last regular player. **Guest** starts a temporary session without saving games or progress. The
game menu can still correct who played an already saved game.

Each library has its own backup. Select the destination player before restoring. Device settings,
engine setups on the card, ROMs and the Lichess account are shared. Browser notes, training scores
and exercises stay in that browser, separated by player. The first player keeps the previous browser
data. Anyone with access to the device or paired browser can switch players.

## Use a playing profile

In **Play → New game**, set up a game or tap a saved name to load it. Check the opponent, colour and clock. **Start** commits the choices. Close the dialog to return to the current game without applying them.

- **Save** keeps a profile in this browser. **Save on device** makes it available on the touchscreen and to any browser paired later. The card holds up to 12 profiles. Use a unique name of up to 24 characters.
- To edit or rename a profile, select it, change the controls, then save to the same place. To keep the original and make another version, use **Duplicate** and enter a different name. **Delete** asks for confirmation.
- On the touchscreen, open **Settings → Playing profiles**. Choose **Save as new profile** and enter a name. Tap an existing profile to edit its settings, rename it or duplicate it. Tap a setting to cycle through the available choices. **Save** keeps your changes on the card in `config/profiles.json`. Back cancels the edit.
- **Use this profile** opens the next game for review. The game in progress stays intact until you choose **Start**. If a voice, book or engine is missing, edit the profile to choose a replacement.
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

The ZIP limit is 64 MiB total, with up to 2,048 PGNs of at most 16 MiB each, 1,024 ROM sets (up to 2 MiB per source ZIP), four device records of at most 64 KiB each and 4 MiB of metadata. Keep the ZIP in its original uncompressed format.
