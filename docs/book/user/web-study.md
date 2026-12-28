# Study in the browser

## Share a diagram with spectators

1. In **Games → Replay**, choose **Guess the next move** and open the diagram controls. Type a square such as `f3` or an arrow such as `f2f3` and press Enter for each mark.
2. Choose **Share diagram**. Anyone with the spectator link can choose **Shared diagram** to see a snapshot of the position and its marks. The snapshot leaves out comments, the continuation and the answer. You can edit the marks privately and share again to replace the snapshot.
3. Spectators can switch back to the live game at any time. Choose **Stop sharing** in the diagram controls or in live play to end the lesson for everyone.

The snapshot expires after two minutes. A move in the live game, a change of game or player, or switching off Web also ends sharing. Diagrams are unavailable during online play.

## Import a public Lichess link

1. Open **Games → Lichess** and paste the link to a public game, study or individual chapter. Choose **Preview**. The browser requests the [Lichess PGN export](https://lichess.org/api#tag/Studies/operation/studyAllChaptersPgn) over HTTPS, without sending cookies, the pairing token or a private player suffix. The board does not need Internet access for the import.
2. Check the titles and first moves. Choose **Games** for replay or **Repertoire** for opening practice. Chapters without moves and unsupported variants cannot be selected. Positions starting from a custom FEN are available in **Games** only. Use **All** to clear or select eligible entries, then check individual chapters. **Close** cancels a pending preview.
3. Choose **Import** to write the selected chapters in their original order to a new PGN file on the SD card. The original comments, variations, annotations and clock tags are retained. The repertoire editor requires legal lines from the standard starting position. If the editor cannot load the selected tree, choose **Games** to keep the original PGN for replay.

A preview is limited to 2 MiB and 128 entries, with up to 256 KiB per game including separators. If a study is too large, paste the link to a single chapter. For private or unavailable studies, use **Games → Import** with a PGN you have exported yourself. After a rate limit, wait at least one minute before trying again. The browser does not retry automatically.

## Send a finished game to Lichess from the device

Select your local player, sign in to Lichess on the board and open **Settings → Send to Lichess**.
The default is **Never**. **Ask after the game** shows the players, result and account for confirmation.
**Always** requires confirmation once and applies to that local player and account on this device.
Use **Never** to stop automatic uploads. Guests, unfinished games and online games are excluded.

For a single upload, open a completed local game in **Games** on the device and choose **Send**.
Review the account before confirming. The PGN includes names, ratings and tutor annotations.
Anyone with the link can read the game. Use the back arrow to cancel before sending.
After a successful upload, scan the QR code or open the displayed link. If the connection drops,
check your Lichess imports before trying again.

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

If you own a **Novag Chess Teacher**, open **Train → Puzzle collections →
Load Novag Chess Teacher ROM** and select the program image or its ZIP.
The browser checks the file locally. It offers 213 exercises with their
original numbers. Seven diagrams have no move to practise. Choose **Train**
on a diagram or start a session. Each exercise ends at your last decision.
The collection stays in this tab until you reload it. Choose **Save a copy**
to keep an exercise in your own collection.

Open **Train → Puzzle collections**. Try the three **Endgames** examples or choose **New puzzle**. Enter a collection name to create one or reuse an existing name. You can also use **Save as puzzle** on an exercise or in **Analyse** after setting up the position. Edit a puzzle to move it to another collection. Deleting its last puzzle removes the collection.

- Choose **Find the move**, **Win** or **Defend**. Enter the solution in standard English algebraic notation or coordinate notation, including the opponent’s replies. Start and end with the trainee’s move. A line has up to 21 half-moves. For example, try `c8=R Ka6 Ra8#` in the last endgame. The editor checks legality and rejects a draw in a winning line. The objective labels describe your intended exercise. Grading compares the chosen line exactly, so other winning moves can still count as misses.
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
