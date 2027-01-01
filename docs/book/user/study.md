# Study a position or your own game

<p align="center">
  <img src="../../screenshots/position.png" width="31%" alt="Setting up a Ruy Lopez position with White to move">
  <img src="../../screenshots/blunder.png" width="31%" alt="The tutor flags Bb5 because the a6 pawn can take the bishop">
  <img src="../../screenshots/take-back.png" width="31%" alt="Takeback instructions showing the bishop's return from b5 to a4">
</p>

In this Ruy Lopez position, White has just retreated the bishop to a4. What if you
put it back on b5? The **tutor** pauses the game and shows why that's a blunder.
Black can simply play …axb5. Tap **Take back** and the board guides the bishop home,
or **Keep it** and try to save the game.

Turn on **Settings › Tutor** to see how an evaluation changes and how often players
at your rating choose the same move. The saved PGN includes annotations and better
lines to replay later. In **Observe** mode the tutor can coach both players.

<p align="center">
  <img src="../../screenshots/game.png" width="31%" alt="A saved game stepped through on the screen, with the tutor's comment on 5.Nxe5">
  <img src="../../screenshots/replay.png" width="31%" alt="The same game replayed on the board: the knight on c6 takes on e5">
  <img src="../../screenshots/puzzle.png" width="31%" alt="A puzzle on the board: Black to move, White has just taken on g7 with the queen">
</p>

**Games** opens the games saved on the card, newest first, and any PGN file you copy into its
`games/` folder. Step through a game on the screen with the tutor's comments, or tap
**Replay** and the board guides every move of both sides. Tap **Take over from here** to
play on against your opponent, or **Analyse** to ask Gaia about the position on the screen
without touching the pieces.

- **Analysis, Kibitz and Ponder** follow the position as you move the pieces. Explore
  candidate moves and evaluations locally, or consult Lichess cloud analysis when online.
- **Openings** include 40 PicoChess books and an offline explorer built from 13.5 million
  Lichess games. Compare the engine's choice with what people in your rating range play.
- **Endgames** use optional three-, four- and five-piece Syzygy tables in
  `tablebases/syzygy/` on the card. Gaia can play the exact move in covered positions.
- **Repertoire training** asks you for your own openings on the board, line by line. Copy PGN
  files with variations (an exported Lichess study, for example) into the card's `repertoires/`
  folder, or take one of the opening books. Lines you miss come back first, and the next line
  starts where it leaves the one you just played, so there are few pieces to move.
  With the opening names on the card, the top bar shows the ECO code and the opening family.
  Long names scroll after a short pause. The family appears in your language when available,
  otherwise in English. The variation stays in the language of the card, beside the board
  when there is no hint or comment to show.
- **Puzzles** come from Lichess, 400,000 of them on the card, by theme and level, with a rating
  of your own. Set up the position, find the move and play it on the board. The reply appears
  for you to play. The next puzzle is chosen close to the pieces already standing there, so
  there are around eight to move instead of twenty.
