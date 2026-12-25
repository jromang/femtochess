# The tutor

Settings › Tutor (off by default, as PicoChess's tutor) watches the player's moves and judges them
as PicoChess's PicoTutor does: a move far worse than the best is a mistake (`?`, more than 1.5
pawns lost) or a blunder (`??`, more than 2.5), and stops the game on the tutor's screen: the
evaluation before and after, a small board with the threat or the better move, why the move is
bad ("loses a piece", "allows mate"…), how many players of your rating play it, and *Take back*
(the game's takeback, the board then set back) or *Keep it*. The voice says it with PicoChess's
tutor clips. A dubious move (`?!`) is only said and shown in the game's news; the good marks
(`!!`, `!`, `!?`) only go into the saved game. Its second level adds, after each of your moves,
the share of players of your rating who play it, in the game's news. Every saved game gets the
marks as NAGs and short comments (the evaluation, the better move, the players' share) with the
better line as a variation, which Lichess's import reads. Never in an online game, nor while a
phone app uses the board, nor while Gaia shows its own view (the analysis, kibitz and ponder
modes); in Observe it judges both players.

The judge is Gaia (or the computer of the network in its place): it analyses your position while
you think (three lines, to depth 14), never while the opponent searches, and judges a move among
its lines at once; one outside them by the score after it, from the opponent's own search when
Gaia plays, else from a short search of its own once the opponent has answered. The players'
share comes from the card's opening tree (your rating's band) while it knows the position, else
from Maia (its probabilities for your rating against your opponent's). The PC and the CoreP4X
hold Maia and Gaia together (Maia in int8 on the board), so the tutor is whole on both. On a board
where they would not fit, there is no verdict against Maia (but a computer of the network's), and
against the others the share comes from the tree only: Settings › Tutor says what is missing.
`--tutor-demo DIR` plays a game with a blunder taken back and a mistake kept, and writes its PGN.
