### FemtoChess's texts in English, the reference: every message is here.
###
### Most ids are the names of their functions in `crates/ui-model/src/text/`, in kebab-case
### (`new-game` is `text::new_game`); the others end with a key (a mode, a part of the device, a
### vintage program's set, a time zone's name). A text about as long as the English one fits
### the screen. The room each message has is in `slots.txt`, which a test measures the six languages
### against.
### Variables: those that hold words or names are texts ($name, $who, $ssid, $move…); counts and
### other numbers arrive written as the language writes them (a count's thousands split by a
### no-break space), and stay numbers for plural forms:
###   { $count -> [one] … *[other] … }
### An exact count chooses a variant too: [0] ….
### Names of programs, engines, openings and players are never translated (they are variables, or
### stay in the code), nor is the chess notation (moves, "O-O", "1-0", "DTZ").

## Startup

boot-tables = Reading endgame tables
boot-engine = Starting the engine
boot-openings = Loading openings
boot-roms = Checking ROMs

## Words used on many screens

you = You
white = White
black = Black
random = Random
start = Start
cancel = Cancel
panel-open = Machine panel
panel-local = Local control
panel-web = Web control
panel-guided = Guided play
panel-confirm = Reset the copy?
panel-more = More keys
panel-yes = Confirm
panel-reset = Reset
panel-starting = Starting…
panel-failed = Panel unavailable
key-info = Info
key-level = Level
key-sound = Sound
key-go = Go
key-back = Back
key-forward = Forward
key-restore = Restore
key-colour = Colour
key-verify = Verify
key-easy = Easy
key-mate = Mate
key-referee = Referee
key-sound-info = Info / Sound
key-display = Display
key-left = −
key-right = +
key-yes = Yes
key-no = No
key-best = Best move
key-priority = Priority
key-duo = Duo
key-book = Book
key-moves = Moves
key-list = List
key-board = Board
pair-tab = Duo
pair-game = Two players
pair-detail = Play both colours on the board.
cast-off = Broadcast
cast-on = Live on
rom-import = ROM import
rom-fetch = Downloading to the SD card
rom-install = Installing programs
rom-cancelled = Import cancelled
rom-invalid = No valid complete set
rom-large = Archive limits exceeded
rom-failed = Download interrupted
rom-finished = Import complete
rom-existing = already present
rom-hide = Hide
close = Close
undo = Undo
set-up = Set up
try-again = Try again
# The buttons that open the New game screen, and the note under the board when a game begins.
new-game = New game
accept = Accept
decline = Decline
forget = Forget
never = Never
# The setting just chosen, as a notice: "Clock: 15+10".
setting-chosen = { $name }: { $value }
# "Level 3": a vintage program's level, Lichess AI's.
level = Level { $level }

## Home

home = Home
# Home's card that opens New game.
play-card = Play
# Under Play: the set-up screen.
or-set-up = or set up the pieces
analyse = Analyse
online = Online
puzzles = Puzzles
openings = Openings
# Under Openings, before one is chosen.
openings-detail = To learn
# Home's tile that opens the settings: shorter than their title if need be.
settings-tile = Settings
# Under Settings.
settings-detail = Wi-Fi, voice…
# Analyse, without Gaia's file (its neural network) on the card: short, for a tile of Home.
no-gaia = Gaia missing

## The recorded games of the card, replayed on the screen and on the board

# The lists' title, and Home's tile.
games-title = Games
# Under Home's tile.
games-detail = To replay
# The two lists: the games the board saved, the PGN files copied to the card.
games-played = Played here
games-files = PGN files
# A file that holds a list of games; one that cannot be read.
several-games = Several games
unreadable-game = Cannot be read
more-games = Show more
no-games-played = No game saved on the card yet.
no-games-files = Copy PGN files into the card's “games” folder to find them here.
# The button that replays the game on the board: short, it shares its bar with "Analyse" and two arrows.
replay = Replay
replay-cut = The rest of the game cannot be read.
replay-set-up = Set up this position
replay-set-up-note = The replay starts once the pieces are in place.
# The title over a move to play on the board, during a replay.
replay-play = Play this move
replay-end = End of the game
# The button that goes on with the game replayed, against the engine.
take-over = Take over from here
# A game's date, its month short: "23 Dec 2026".
game-date = { $day } { $month } { $year }

## The puzzles (Lichess's, from the card)

# Home's tile without the puzzles' file.
puzzles-missing = Not on card
puzzle-theme = Theme
# Every theme.
puzzle-any = A bit of everything
puzzle-any-about = All the themes, as they come
# The headings of the themes.
puzzle-mates = Mates
puzzle-tactics = Tactics
puzzle-stages = Stages of the game
puzzle-level = Level
puzzle-easier = Easier
puzzle-mine = My level
puzzle-harder = Harder
puzzle-pieces = Pieces on the board
puzzle-pieces-any = Any number
# Ten pieces at most: less to set up.
puzzle-pieces-few = 10 at most
puzzle-none = None on the card: change the theme, the level or the pieces.
puzzle-set-up = Set up the puzzle
puzzle-another = Another
# Above the opponent's last move.
puzzle-white-played = White played
puzzle-black-played = Black played
puzzle-find = Find the best move and play it on the board.
# The first hint: its piece is marked on the board.
puzzle-look = Look at this piece.
puzzle-solution = Solution
puzzle-wrong = Not this move
puzzle-wrong-text = Take it back and look again.
# Over the opponent's reply, to play on the board.
puzzle-right = Right! Play the reply
puzzle-solved = Solved
# Finished after a mistake or a hint.
puzzle-over = Finished
# $rating: Lichess's rating of the puzzle.
puzzle-rated = Rated { $rating }
puzzle-streak = { $count } in a row
puzzle-next = Next
# The themes, by Lichess's names for them, and what each is, in a few words.
theme-mate-in-1 = Mate in 1
theme-mate-in-1-about = One move ends it
theme-mate-in-2 = Mate in 2
theme-mate-in-2-about = Two moves, whatever the reply
theme-mate-in-3 = Mate in 3
theme-mate-in-3-about = Three moves, all forced
theme-mate-in-4 = Mate in 4
theme-mate-in-4-about = Four moves deep
theme-mate-in-5 = Mate in 5 or more
theme-mate-in-5-about = A long forced mate
theme-back-rank-mate = Back-rank mate
theme-back-rank-mate-about = The king shut in on its first rank
theme-smothered-mate = Smothered mate
theme-smothered-mate-about = A knight mates a shut-in king
theme-fork = Fork
theme-fork-about = One piece attacks two
theme-pin = Pin
theme-pin-about = A piece that cannot move away
theme-skewer = Skewer
theme-skewer-about = The better piece stands in front
theme-discovered-attack = Discovered attack
theme-discovered-attack-about = A piece steps aside for another
theme-double-check = Double check
theme-double-check-about = Two pieces give check at once
theme-deflection = Deflection
theme-deflection-about = Draw a defender away
theme-attraction = Attraction
theme-attraction-about = Draw a piece to a bad square
theme-sacrifice = Sacrifice
theme-sacrifice-about = Give material to win more
theme-hanging-piece = Hanging piece
theme-hanging-piece-about = A piece left undefended
theme-trapped-piece = Trapped piece
theme-trapped-piece-about = A piece with nowhere to go
theme-capturing-defender = Capture the defender
theme-capturing-defender-about = Remove what guards the target
theme-clearance = Clearance
theme-clearance-about = Free a square or a line
theme-intermezzo = In-between move
theme-intermezzo-about = A stronger move first
theme-x-ray-attack = X-ray attack
theme-x-ray-attack-about = Attack through a piece
theme-advanced-pawn = Advanced pawn
theme-advanced-pawn-about = A pawn close to promoting
theme-promotion = Promotion
theme-promotion-about = A pawn becomes a piece
theme-kingside-attack = Kingside attack
theme-kingside-attack-about = Against the castled king
theme-quiet-move = Quiet move
theme-quiet-move-about = No check or capture, but decisive
theme-defensive-move = Defensive move
theme-defensive-move-about = The move that holds
theme-zugzwang = Zugzwang
theme-zugzwang-about = Any move makes it worse
theme-opening = Opening
theme-opening-about = The first moves
theme-middlegame = Middlegame
theme-middlegame-about = With the queens and pieces on
theme-endgame = Endgame
theme-endgame-about = With few pieces left
theme-pawn-endgame = Pawn endgame
theme-pawn-endgame-about = Kings and pawns only
theme-knight-endgame = Knight endgame
theme-knight-endgame-about = Knights and pawns
theme-bishop-endgame = Bishop endgame
theme-bishop-endgame-about = Bishops and pawns
theme-rook-endgame = Rook endgame
theme-rook-endgame-about = Rooks and pawns
theme-queen-endgame = Queen endgame
theme-queen-endgame-about = Queens and pawns

## The openings: a repertoire trained on the board, line by line

# The list's title, and the label over what is trained.
repertoire = Repertoire
# After "Repertoire · " or "White · ": $known the lines known, $count all of them. A line is a branch of the repertoire.
repertoire-known =
    { $count ->
        [one] { $known } of { $count } line
       *[other] { $known } of { $count } lines
    }
# Under a file never trained.
repertoire-new = New
# The list's second tab, beside "PGN files".
repertoire-books = Opening books
repertoire-no-files = Copy PGN files into the card's “repertoires” folder, or choose an opening book.
# In Start's place: the repertoire has nothing for the side chosen; it cannot be read.
repertoire-no-line = It has no move for this side.
repertoire-unreadable = It cannot be read: choose another one.
# Over the choice White or Black.
opening-side = You play
# Over the choice between the next two.
opening-moves = Your moves
opening-from-memory = From memory
# The moves shown, not asked for; also the button that shows the move to find.
opening-show = Show me
# Titles: the starting position to set up; the next line's position.
opening-set-up = Set up the pieces
opening-next-set-up = Next line: set this up
# Under them: where the line starts.
opening-from-start = The line starts from its first move.
# The opponent has another reply at this move.
opening-back-reply = Back to move { $number }: another reply.
# The player has another move there.
opening-back-move = Back to move { $number }: another move of yours.
opening-your-move = Your move
# Under the repertoire's first move here, when its other one is asked for.
opening-other = Not this one this time: another move.
# Title: a move the repertoire has not.
opening-wrong = Not in the repertoire
# A button: back to what to train.
opening-leave = Leave the line
opening-done = Line finished
# The moves found with help or after a mistake.
opening-missed = { $count } missed
# After the opening's name, when a move was missed.
opening-again = This line will come back.
# The button that goes on with the game against the engine, and the one for the next line.
opening-play-on = Play on
opening-next = Next line

## The set-up screen (no game in progress), and a game a power cut interrupted

set-up-title = Set up the pieces
set-up-hint =
    Start position: you play White.
    Turned round: you play Black.
board-disconnected = Board disconnected
# The set-up screen while the link to the board is lost.
board-lost-set-up =
    Board disconnected.
    Plug it in to play.
interrupted-title = Interrupted game
interrupted-hint = Set up this position to go on, or:
resume = Resume
# $move: the move's number; $side: white or black, the player's side.
interrupted-detail =
    Move { $move } · you play { $side ->
        [white] White
       *[black] Black
    }
# The button that opens the position setup.
set-up-a-position-button = Set up a position

## New game

# The New game screen's title: short, the link to Lichess shares its bar.
new-game-title = New game
human-like = Human-like
strong = Strong
vintage = Vintage
elo = Elo
# Under Maia's Elo: the player's own rating.
you-rated = you { $elo }
gaia-about = Jean-François Romang and David Rabel's engine, at full strength
# A machine whose ROM is not on the card, in place of its description.
rom-missing = Its ROM is not on the card: add yours with the FemtoChess installer
# A vintage program's level: "Level 3 · 20 s a move".
vintage-module = Module · { $name }
vintage-no-module = No module
vintage-level = Level { $level } · { $pace }
# How long a vintage program's level thinks, on the original machine.
vintage-pace-seconds-a-move = { $seconds } s a move
vintage-pace-minutes-a-move = { $minutes } min a move
vintage-pace-minutes-a-game = { $minutes } min a game
vintage-pace-moves-in-hours =
    { $moves ->
        [one] { $moves } move
       *[other] { $moves } moves
    } in { $hours } h
vintage-pace-moves-in-minutes =
    { $moves ->
        [one] { $moves } move
       *[other] { $moves } moves
    } in { $minutes } min

## The clock screen

clock = Clock
per-move = Per move
depth = Depth
nodes = Nodes
# Under a time a move's tile: "10 s", then "a move".
a-move = a move
# Under a depth's and a nodes' tiles.
depth-unit = depth
nodes-unit = nodes
# The modes' tabs, short.
clock-mode-game = Game
clock-mode-tournament = Tourn.
clock-mode-move = Move
clock-mode-depth = Depth
clock-mode-nodes = Nodes
# A clock by depth or nodes, in a line: "Maia 1500 · depth 12".
cadence-depth = depth { $depth }
cadence-nodes = nodes { $nodes }

## The player's own time controls

# On the clock screen, at the title's right.
custom = Custom
custom-clock = Custom clock
# What − and + change: two side by side, or four in a tournament (moves, minutes, then, + seconds).
field-minutes = Minutes
field-increment = Increment
field-moves = Moves
# The minutes after the first moves.
field-then = Then
# After a value: "25 min", "10 s".
unit-minutes = min
unit-seconds = s
# How the opponent keeps to a time a move.
custom-exactly = Exactly
custom-on-average = On average
# What the clock gives, in words.
custom-game = { $minutes } min each, then { $increment } s more a move
custom-sudden = { $minutes } min each for the whole game
custom-tournament = { $moves } moves in { $minutes } min, then { $then } min
custom-tournament-increment = { $moves } moves in { $minutes } min, then { $then } min, and { $increment } s more a move
custom-exact = { $seconds } s for each move, never more
custom-average = About { $seconds } s a move: more when it is hard, less when it is easy
custom-depth = Your opponent looks { $depth } half-moves ahead, without a clock
custom-nodes = Your opponent looks at { $nodes } positions a move, without a clock
# The button: "Use 25+10".
custom-use = Use { $clock }

## The vintage machines' picker

recent = Recent
strength = Strength
maker = Maker
# The Strength tab: "near 1900 Elo".
near = near
by-year = by year
# The Maker tab's group of the makers of a single program, and of the programs without one.
other-makers = Others
# At the end of the Maker tab: the brands name groups of machines, no more.
not-affiliated = Names and brands belong to their owners; FemtoChess is not affiliated with them.
# The Recent tab before any machine was chosen.
no-recent = The machines you choose show here; a star keeps one here.
# A program's version the picker offers first: the strongest, then the newest.
recommended = recommended
# The picker's title line: the programs it offers.
on-card = { $count } on the card
# A maker's line: "41 programs · 22 on the card".
maker-programs =
    { $count ->
        [one] 1 program
       *[other] { $count } programs
    }
maker-programs-on-card =
    { $count ->
        [0] none on the card
       *[other] { $count } on the card
    }
# The heading of a maker's programs without their ROM: "Not on the card · 19".
not-on-card = Not on the card · { $count }

## The set-up screen: the link to the e-board

link-waiting-on-device = Waiting for the board on the USB-A port…
link-waiting-on-device-or-bluetooth = Waiting for the board on the USB-A port or over Bluetooth…
# $port: a serial port of the PC, "/dev/ttyACM0".
link-waiting-on = Waiting for the board on { $port }…
# $name: what the board calls itself.
link-connected = Board: { $name }
# The link failed otherwise: $why, the system's words, in English.
link-lost = Board disconnected: { $why }
# The board was unplugged, or its link closed.
link-unplugged = Board disconnected
# A board is plugged in, but answers as none of the boards FemtoChess knows.
link-unanswered = The board does not answer yet
# A board whose protocol FemtoChess does not speak yet.
link-not-supported = This board is not supported yet

## The game

# Under the player's name, on their turn: "You", then "to move".
to-move = to move
you-play-white = You play White
you-play-black = You play Black
# The last move's caption: "You played · move 12".
you-played = You played · move { $move }
# $who: the opponent's name, "Maia 1500".
played = { $who } played · move { $move }
thinking = { $who } is thinking…
# The computer the opponent runs on does not answer: its clock is stopped, and it is asked again.
# One line, under the opponent's name: about 36 characters with "Maia 1500".
engine-lost = { $who } does not answer…
engine-taking-up = { $who } goes back over the game…
engine-other-game = { $who } cannot go on
note-taken-back =
    { $count ->
        [one] One move taken back
       *[other] { $count } moves taken back
    }
note-other-move-accepted = Your move for the engine was kept
note-board-fixed = Board OK
note-board-back = Board connected
note-game-resumed = Game resumed
# The link to the board is lost: in a local game, the clock waits for it.
board-lost = Board disconnected: the clock waits
# The link to the board is lost in an online game: the server's clock runs.
board-lost-online = Board disconnected: your clock runs
# How a game ended, then its outcome: "Checkmate · you win".
game-end-checkmate = Checkmate
game-end-stalemate = Stalemate
game-end-insufficient-material = Insufficient material
game-end-timeout = Time
game-end-resignation = Resignation
game-end-abandoned = Abandoned
game-end-draw = Draw
game-end-aborted = Game aborted
outcome-draw = draw
outcome-you-win = you win
outcome-you-lose = you lose
# The opponent's move, for the player to make on the board.
plays = { $who } plays
clocks-paused = Clocks paused
undo-my-move = Undo my move
# The board does not show the position: the pieces to put back or take away.
fix-the-board = Fix the board
# A verb, then the piece and its square in their own column: "Put" "♞e4".
put = Put
# A verb, then the square in its own column: "Clear" "e4".
clear = Clear
fix-the-board-hint = Or set up an earlier position of the game to take moves back.

## The engine's move said in words: "Knight f6", "d takes e5", "Castles kingside"

piece-pawn = Pawn
piece-knight = Knight
piece-bishop = Bishop
piece-rook = Rook
piece-queen = Queen
piece-king = King
spoken-castles-kingside = Castles kingside
spoken-castles-queenside = Castles queenside
# $file: the pawn's file, "d"; $square: "e5".
spoken-pawn-takes = { $file } takes { $square }
# $piece: the piece's name, as above.
spoken-piece-takes = { $piece } takes { $square }
spoken-piece-moves = { $piece } { $square }
# After the move: $piece is queen, rook, bishop or knight.
spoken-promotes =
    , promotes to { $piece ->
        [queen] queen
        [rook] rook
        [bishop] bishop
       *[knight] knight
    }
spoken-check = , check
spoken-checkmate = , checkmate

## Position setup

set-up-position = Set up a position
to-move-label = To move
castling = Castling
flip = Flip board
setup-hint = Place the pieces on the board.
position-empty-board = The board is empty
position-missing-king = A king is missing
position-too-many-kings = Too many kings
position-pawns-on-backrank = A pawn is on the first or last rank
position-opposite-check = The side not to move is in check
position-impossible-check = This check cannot happen
position-too-much-material = Too many pieces
position-illegal = This position is not legal

## The game's other actions

# In the game's bar while the opponent thinks: it plays at once.
move-now = Move now
# In the game's menu; under it, who takes what (a long name being cut).
switch-sides = Switch sides
takes-white = { $who } takes White
takes-black = { $who } takes Black
# The button over the opponent's first move after the change.
switch-back = Switch back
# Beside that move.
now-white = You now play White
now-black = You now play Black
# Under "Set up a position" in the game's menu.
set-up-detail = From the pieces on the board
# A comment in the saved game (PGN).
sides-switched-white = The player takes White from here.
sides-switched-black = The player takes Black from here.

## A phone app on the board

phone-app = Phone app
# The app's state, under its title: the app is connected.
phone-app-connected = Connected
app-asks = The app asks
phone-hint = Play on the board: the app follows.
phone-lights = The board's lights, drawn here.

## Gaia watching, and the hint

# The game's button that asks Gaia for a move (a short word: the bar has four buttons).
hint = Hint
# The notice that shows the move asked for, apart from the button: "Hint: ♘f3".
hint-move = Hint: { $move }
analysis = Analysis
# Back to a game against the engine, from a mode where Gaia watches.
play = Play
mode = Mode
best-move = Gaia's best move
white-to-move = White to move
black-to-move = Black to move
# Gaia's search, after its name: "Gaia · depth 22".
depth-value = depth { $depth }
thinking-short = thinking…
lichess-cloud = Lichess cloud
# The opening tree's section: "Players 1400–1599 · 12 345 games".
players = Players
games =
    { $count ->
        [one] { $count } game
       *[other] { $count } games
    }
# A move's share of the games: "38%" (wifi-page-signal writes it alike).
percent = { $percent }%

## Lichess

signed-in = Signed in
signed-in-as = Signed in as { $user }
# Over a QR code: Lichess's sign-in, and the board's own network on the Wi-Fi screen.
scan = Scan with your phone
scan-hint = Then tap Authorize on Lichess. Same Wi-Fi as the board.
checking = Connecting to Lichess…
not-signed-in = Not signed in
sign-in = Sign in
sign-out = Sign out
cannot-sign-in = Could not sign in
ready-online = This board can play on Lichess.
# The board's sign-in page, for a computer. One line with an address as long as
# 192.168.100.200:8645/K7QX2M.
or-open = PC: { $address }
lichess-denied = Access was refused on Lichess.
lichess-no-network = The board is not on a network.
lichess-unreachable = Lichess cannot be reached.
# $minutes: how long Lichess takes no request.
lichess-limited = Too many requests to Lichess. Try again in { $minutes } min.
lichess-unexpected = Lichess gave an unexpected answer.
lichess-expired = The sign-in is no longer valid.
# $detail: the system's words, in English.
lichess-no-page = The sign-in page could not open: { $detail }
lichess-not-kept = The sign-in could not be kept: { $detail }
# $detail: Lichess's own words, in English.
lichess-refused = Lichess: { $detail }
lichess-ai = Lichess AI
lichess-ai-level = Lichess AI level { $level }
# The AI on the game screens, where room is short.
ai-level = AI level { $level }
casual = Casual
rated = Rated
no-engine-help = No engine help while you play online.
looking = Looking for an opponent
starting = Starting the game
anonymous = Anonymous
offer-draw = Offer draw
accept-draw = Accept draw
draw-offered = Your opponent offers a draw
opponent-gone = Your opponent left the game
resign = Resign
confirm-resign = Resign?
confirm-resign-hint = Tap again to resign
abort = Abort
claim-victory = Claim win
claim-hint = Your opponent left: claim the win
reconnecting = Connection lost, reconnecting…
# A screen's title, a noun: a player's challenge to a game, to accept or decline.
challenge = Challenge
random-colours = Random colours
# The player's clock, while they make the opponent's move: "Your clock: 8:05".
your-clock = Your clock: { $clock }
# Lichess's names for a clock's speed.
speed-ultra-bullet = UltraBullet
speed-bullet = Bullet
speed-blitz = Blitz
speed-rapid = Rapid
speed-classical = Classical

## Settings

playing-profiles = Playing profiles
playing-profile = Profile
profile-save = Save as new profile
profile-missing = Unavailable
profile-failed = Could not save to card
profile-edit = Edit settings
profile-rename = Rename
profile-copy = Duplicate
profile-use = Use this profile
profile-keep = Save
profile-engine = Opponent
profile-module = Module
profile-auto = Automatic
profile-colour = Colour
profile-taken = Name already used
profile-space = Space
profile-erase = Erase
profile-letters = ABC
profile-digits = 123
profile-shift = Shift
settings = Settings
maias-time = Maia's thinking time
human-time = As a human would, from the clock
instant = At once
vintage-time = Vintage machines
vintage-live = Always on, thinking on your time
vintage-real = Real time, off on your time
vintage-fast = As fast as possible
your-rating = Your rating
# The player's rating from Lichess, its pool named as speed-* names it: "Lichess Rapid 1720".
rating-lichess =
    Lichess { $pool ->
        [bullet] Bullet
        [blitz] Blitz
        [classical] Classical
       *[rapid] Rapid
    } { $elo }
rating-maia = Maia's level
# Under the player's rating, on its page: where it comes from.
rating-from-lichess =
    Your Lichess { $pool ->
        [bullet] Bullet
        [blitz] Blitz
        [classical] Classical
       *[rapid] Rapid
    } rating
# Doubtful: too few games yet.
rating-settling =
    { $games ->
        [one] 1 game
       *[other] { $games } games
    } · still settling
rating-games = By your games: { $games }
# A rating set by hand: what the games say.
rating-beside = Your games say { $elo }
rating-set = Set by hand
# No rating yet.
rating-none = After a game against Maia
# The button that forgets the estimate, then the same tapped once.
rating-start-over = Start over
rating-sure = Erase it?
rating-from = Where it comes from
rating-automatic = Automatic
rating-by-hand = By hand
# Maia's level: as set on New game, or the player's.
maia-as-set = As I set it
maia-follows = Follows me
your-level = your level
# A game's result for the player, in the list of the last ones.
result-won = won
result-drawn = drawn
result-lost = lost
# At the end of a game: why the player's rating does not move.
not-counted =
    Not counted: { $why ->
        [guest] a guest
        [hint] a hint
        [takeback] a takeback
        [sides] new side
        [now] move now
        [position] set up
       *[short] too short
    }
# Someone else than the player plays; the name in place of "You".
guest = Guest
guest-plays = A guest plays
guest-detail = Your rating stays as it is
who-played = Who played this game?
who-played-detail = A guest's game does not count
who-me = I did
who-guest = A guest
# A choice kept that the device cannot use now: "Study PC · No Wi-Fi on this device".
kept-unused = { $choice } · { $why }

## Settings › Language

# The settings' row, and its page: the languages, each by its own name ("Français").
language = Language
# On the page, under the language in use.
language-in-use = In use
# Under each other language: its name in the language in use.
language-name-en = English
language-name-fr = French
language-name-de = German
language-name-nl = Dutch
language-name-es = Spanish
language-name-it = Italian

## Settings › Mode (PicoChess's modes)

mode-normal = Normal
mode-pgn-replay = PGN replay
mode-analysis = Analysis
mode-kibitz = Kibitz
mode-observe = Observe
mode-ponder = Ponder
mode-training = Training
mode-remote = Remote
mode-brain = Brain
# A mode that does not exist yet.
mode-unavailable = { $mode }: not available yet
# A mode that needs Gaia, without Gaia's file (its neural network) on the card.
mode-needs-gaia = { $mode }: needs Gaia on the card

## Settings › Tutor, the tutor's screen, its news and its comments in the saved game (PicoChess's
## tutor: the player's mistakes caught as they are played, marked ?? ? ?! !! ! !? as chess books do)

# The settings' row, and its page.
tutor = Tutor
# The tutor's levels, on the row and on the page.
tutor-level-off = Off
tutor-level-mistakes = Your mistakes
tutor-level-players = Mistakes and players
# On the page, under each level but the one in use: what it does.
tutor-about-off = Nothing said, nothing written
tutor-about-mistakes = ? and ?? stop the game
tutor-about-players = And what players of your rating play
# On the page, under the level in use.
tutor-in-use = In use
# On the row, after the level, short, when the tutor lacks an engine: "Your mistakes · not
# against Maia" (Gaia, the strong engine that judges the moves, does not fit beside Maia in this
# device's memory); "· needs Gaia" (Gaia is not on the card); "· openings only" (Maia is not there
# to say what players play but in the openings, from the card's opening tree).
tutor-row-no-gaia = needs Gaia
tutor-row-no-room = insufficient memory
tutor-row-tree-only = openings only
# The same, once in a game's news (one line of the game's screen).
tutor-notice-no-gaia = Tutor: no verdict without Gaia
tutor-notice-no-room = Tutor: insufficient memory
tutor-notice-tree-only = Tutor: players only in the openings
# The marks' names: on the tutor's screen after the mark ("?? Blunder"); in the game's news
# ("?! Dubious move").
tutor-blunder = Blunder
tutor-mistake = Mistake
tutor-dubious = Dubious move
# Why the move is bad, under it on the tutor's screen (lower case, after the move "♘xe5").
tutor-allows-mate = allows mate
tutor-misses-mate = misses a mate
tutor-loses-queen = loses the queen
tutor-loses-rook = loses a rook
tutor-loses-exchange = loses the exchange
tutor-loses-piece = loses a piece
tutor-loses-pawn = loses a pawn
tutor-loses-advantage = gives your advantage away
tutor-better-move = a better move was there
# The opponent's answer to fear, or the better move, in figurines: "Threat …♞xe5", "Better ♗b5".
tutor-threat = Threat { $move }
tutor-better = Better { $move }
# What players of the player's rating play: "6% of players at 1500 play it" ($percent as
# `percent` writes it, or "<0.1%"; $rating a rating, or on the tutor's screen and in the saved game
# a band of ratings "1400–1599"). In the game's news after a move, on one line of the screen.
tutor-players-share = { $percent } of players at { $rating } play it
# The tutor's screen's buttons: the move taken back (the game's takeback, the board set back
# after it), or left as it is.
tutor-take-back = Take back
tutor-keep = Keep it
# In the saved game's comments, after the evaluation: "Better: Bb5 (+0.4)" ($move in letters).
tutor-pgn-better = Better: { $move } ({ $eval })

## Settings › Sound and voice

sound-and-voice = Sound and voice
sounds = Sounds
# The sounds' level: none (beside Essential and All).
sounds-off = Off
# The voice: none (the first row of the voice's page).
voice-off = Off
# The settings' row of the voice, and its page: the card's voices of the language, by their
# names ("Christina"), and Off.
voice = Voice
# On the voice's page, under the voice chosen.
voice-in-use = In use
# The voice's row, the card having no voice of the screens' language.
no-voices = None in this language on the card
moves-said = Moves said
# The sounds: none, the essential ones, all.
essential = Essential
all = All
# On the voice's page, under a voice: a man's, a woman's.
man = Man
woman = Woman
# Whose moves the voice says: the opponent's, or both sides'.
opponents = Opponent
both-sides = Both
try-voice = Try
no-voice = no voice

## Settings › Opening book

opening-book = Opening book
no-book = No book
not-for-maia = not used by Maia
no-books-on-card = None on the card

## Settings › Computer engine

computer-engine = Computer engine
board-only = This board only
in-use = In use
in-use-not-found = In use · not found now
paired = Paired
tap-to-pair = Tap to pair
# The computer was paired in a way that is no longer accepted.
tap-to-pair-again = Tap to pair again
pairing = Pairing…
search-again = Search again
no-computer = Start femtochess-bridge on a PC
# The pairing's code, as the computer shows it too: "Code 123 456".
pairing-code = Code { $code }
# Under the pairing's code; then, on a line of its own, tap-to-cancel.
accept-on = Accept it on { $computer }
tap-to-cancel = Tap to cancel
# $why: one of the reasons below.
not-paired = Not paired: { $why }
# Why a pairing failed, after "Not paired:".
pairing-cancelled = cancelled
pairing-not-in-time = not accepted in time
pairing-refused = refused on the computer
pairing-busy = the computer is busy
pairing-not-found = not found on the network
pairing-no-answer = no answer
pairing-not-a-bridge = not a femtochess-bridge
pairing-old-bridge = update femtochess-bridge
pairing-old-board = update FemtoChess
pairing-not-kept = could not be saved

## Settings › Wi-Fi

wifi = Wi-Fi
checking-wifi = Looking for your network…
not-set-up = Not set up
no-network-in-range = No network in range
setting-up = Setting up…
# After the network's name: "Home · connected".
on-it = connected
connecting = Connecting…
offline = Offline
# The board on the network, before its address: "Connected · 192.168.1.20".
wifi-connected = Connected
none-in-range = None of your networks is in range.
wifi-why = Set up Wi-Fi with your phone, to play on Lichess without it.
set-up-a-network = Set up a network
another-network = Another network
scan-wifi-hint = It joins the board's network, then a page opens to choose yours.
on-your-phone = On your phone
choose-on-phone = Choose your network on the page, and type its password.
try-again-on-phone = Try again on your phone.
wrong-password = wrong password
not-in-range = not in range
no-address = no address from the network
# A network that failed: "Home: wrong password".
wifi-failed = { $ssid }: { $why }
connecting-to = Connecting to “{ $ssid }”…
could-not-join = Could not join “{ $ssid }”: { $why }.
# The board's own network, under the QR code.
own-network = { $network } · password { $password }
# For a phone whose page did not open by itself.
page-address = No page? Open { $address }

## Settings › FemtoChess Web

# The button that opens the board to the browsers of the network, and the one that closes it.
web-enable = Enable
web-allow = Allow
web-forget-network = Forget this Wi-Fi network? The Web connection may close.
web-sign-out = Sign out of this Lichess account?
web-forget-engine = Remove this computer’s pairing?
web-switch-engine = Use this engine for the next game?
web-disable = Disable
web-disable-pin = Disable PIN
web-stop = Stop Web
web-pin-required = PIN required
web-require-pin = Require PIN
web-no-pin = PIN off
web-pin-warning = Anyone on this network can control FemtoChess and access your data when Web is on.
web-pin-not-saved = Could not save the PIN setting.
# While it is closed: who can reach it once it is open.
web-trusted = Trusted local network only
# The title once a browser holds the board's code; and when the code is no longer shown: the board
# started again gives another.
web-paired = Paired
web-restart = Restart to pair

## Settings › Date and time, the time zones, the time set by hand, the clock at rest

date-and-time = Date and time
time-zone = Time zone
time = Time
format-label = Format
screen-off = Turn screen off
clock-at-rest = Clock at rest
in-the-top-bar = In the top bar
time-and-date = Time and date
# Neither the time nor the date in the top bar.
bar-off = Off
# Where the time came from, after it: "14:32 · from the network".
from-network = from the network
set-by-hand = set by hand
not-set = not set yet
time-not-set = Time not set yet
sets-itself = It sets itself once Wi-Fi is on
set-it-by-hand = Set it by hand
move-or-touch = Move a piece or touch to start
set-the-time = Set the time
# Keeps the time set by hand.
set = Set
# The time set by hand's fields.
time-field-hour = Hour
time-field-minute = Min
time-field-day = Day
time-field-month = Month
time-field-year = Year
time-format-auto = 24-hour · as the language
time-format-24 = 24-hour
time-format-12 = 12-hour
clock-at-rest-after = After { $minutes } min · not in a game
# The clock at rest's line: "Board ready · Maia 1500 · 15+10".
board-ready = Board ready · { $opponent } · { $cadence }
region-europe = Europe
region-americas = Americas
region-asia = Asia
region-other = Other
# The time on 12 hours: "2:32 PM".
time-am = AM
time-pm = PM
# Dates: "Wed 16 Dec", "Wednesday 16 December", "Wednesday 16 December 2026". $day is a count,
# so that a language can write the first day apart: { $day -> [1] 1er *[other] { $day } }.
date-short = { $weekday } { $day } { $month }
date-long = { $weekday } { $day } { $month }
date-full = { $weekday } { $day } { $month } { $year }
weekday-sunday = Sunday
weekday-monday = Monday
weekday-tuesday = Tuesday
weekday-wednesday = Wednesday
weekday-thursday = Thursday
weekday-friday = Friday
weekday-saturday = Saturday
weekday-short-sunday = Sun
weekday-short-monday = Mon
weekday-short-tuesday = Tue
weekday-short-wednesday = Wed
weekday-short-thursday = Thu
weekday-short-friday = Fri
weekday-short-saturday = Sat
month-january = January
month-february = February
month-march = March
month-april = April
month-may = May
month-june = June
month-july = July
month-august = August
month-september = September
month-october = October
month-november = November
month-december = December
month-short-january = Jan
month-short-february = Feb
month-short-march = Mar
month-short-april = Apr
month-short-may = May
month-short-june = Jun
month-short-july = Jul
month-short-august = Aug
month-short-september = Sep
month-short-october = Oct
month-short-november = Nov
month-short-december = Dec

## The voice commands: what the player says, at a touch of the microphone, and their settings

voice-commands = Voice commands
voice-commands-missing = Files not on the card
touch-to-speak = Touch to speak
touch-to-speak-about = It listens at each touch
after-femto = After "Femto"
always-listening = Always listening
later = Later
voice-commands-off = Off
voice-commands-off-about = The microphone stays off
what-to-say = What you can say
say-a-move = A move
say-letters = The letters, safer
say-a-question = A question
say-an-order = An order
touch-and-speak = Touch and speak
listening = I am listening
# $one, $two, $three (String): things to say, as they are understood: "bishop a4", "hint".
may-say = "{ $one }", "{ $two }", "{ $three }"…
not-understood = I did not understand
# $phrase (String): a move said with a radio word: "bishop Alpha 4".
try-radio = Try "{ $phrase }", with the radio words
# $first, $second (String): what tells the two moves apart: "Bravo", "Delta"; "Bishop", "Rook"; "4", "5".
which-move = { $first } or { $second }?
neither-move = Neither
# $phrase (String): what was understood: "bishop Alpha 4".
said-words = "{ $phrase }"
not-what-i-said = No, not that
resign-sure = Resign the game?
resign-yes = Yes, resign
draw-sure = Call it a draw?
draw-yes = Yes, a draw
# $yes, $no (String): the words that are understood.
yes-or-no = Say "{ $yes }" or "{ $no }"
# $clock (String): "12:47".
time-left = You have { $clock } left
# $yours, $theirs (String): the squares of the queens, or a dash.
queens = Your queen: { $yours } · theirs: { $theirs }

## Settings › Lend your voice, and the voice recorder's screens (the lines read are in
## tools/installer/voice/lines.json)

voice-title = Lend your voice
voice-summary = Help FemtoChess understand speech
voice-intro = FemtoChess is learning to understand spoken moves. Read 89 short lines aloud: it takes about ten minutes.
voice-restarts = The device restarts to record. The files stay on the SD card: you send them yourself.
voice-go-on = Go on
voice-you = You
voice-native = English is your mother tongue
voice-yes = Yes
voice-no = No
voice-age = Your age
# The buttons of the age, four side by side.
voice-age-1 = < 13
voice-age-2 = 13-17
voice-age-3 = 18-59
voice-age-4 = 60+
voice-gender = You are (optional)
voice-woman = A woman
voice-man = A man
voice-skip = Skip
voice-next = Next
voice-agreement = Your agreement
voice-agree = My recordings are used to train and test FemtoChess's speech recognition. I can change my mind: they are then deleted.
# In place of the one above, for a reader under 18.
voice-parent = As the reader's parent, I agree that these recordings are used to train and test FemtoChess's speech recognition. I can change my mind.
voice-publish = They may also be published (CC BY 4.0)
voice-accept = I agree
voice-table = The device on the table
voice-distance = 30 to 50 cm from you. Do not speak: it listens to the room.
voice-quiet = Do not speak or move
# Under each part's name, before it is read.
voice-hint-1 = One word at a time.
voice-hint-2 = Special moves, then commands, as to someone across the board.
voice-hint-3 = Moves. "Foxtrot 3" is said "foxtrot three".
voice-hint-4 = "Femto" will wake the device up.
voice-hint-5 = Read this text as if you were telling it to a friend. Touch the screen to pause.
voice-hint-6 = Twenty seconds of the room, without speaking or moving.
# The buttons at the bottom; "erase-sure" is the same button touched once.
voice-redo = Redo
voice-pause = Pause
voice-paused = Paused
voice-paused-text = You can switch the device off and carry on later, from the settings.
voice-play = Play chess
voice-erase = Erase
voice-erase-sure = Erase?
voice-carry-on = Carry on
voice-listen = Listen
# A part heard again: the title while it plays, then once it did; the buttons; what seems wrong.
voice-reviewing = Touch a bad one
voice-asked = Is it all good?
voice-stop = Stop
voice-again = Again
voice-all-good = All good
voice-redo-red = Redo the red ({ $n })
voice-faint = too faint
voice-too-loud = too loud
voice-short = very short
voice-thanks = Thank you!
voice-on-card = { $size } MB, on the SD card
voice-send = Say hello on the forum. You get a private message: answer it with this file, from a computer.
voice-problem = The SD card could not be written.

## Settings › Updates: the firmware's version, a new release, its download and its install

# The settings' row, and its page's title.
updates = Updates
# The row's value: $version is the firmware's ("0.1.0"), then where its updates stand.
updates-not-checked = { $version } · not checked
updates-checking = { $version } · checking…
updates-up-to-date = { $version } · up to date
# A newer release, $release its version: on the row, and under Home's Settings tile.
updates-available = New: { $release }
# $percent as `percent` writes it: "45%".
updates-downloading = Downloading { $percent }
# Downloaded: the new firmware, to install as the board restarts.
updates-ready = { $release } ready to install
# Downloaded: the card's new files only, used from the next start.
updates-ready-files = New files ready
updates-failed = { $version } · not updated
# Home's news of a release found, and after an update.
updates-notice = FemtoChess { $release } is available: Settings › Updates
updates-updated = Updated to FemtoChess { $version }
# Home, at the start: a file of the player's on the card could not be read whole.
files-damaged = Damaged, a copy is kept: { $files }

# Home's news after a crash, one after the other, on two lines at most. The message is technical, in
# English in every language; it is cut when it is long.
crash-error = The last start crashed: { $message }
crash-frozen = The device had stopped answering: it restarted by itself.
crash-unknown = The last start crashed.
crash-report = The crash is told on the card: { $path }
crash-card-left-out = Started without the card's content. Restart to read it.

# The page's headline: the firmware that runs; a newer release.
updates-firmware = FemtoChess { $version }
updates-release = FemtoChess { $release } is available
updates-text-not-checked = Not checked yet.
updates-text-checking = Looking for a new release…
updates-text-up-to-date = Up to date: release { $release } is the latest.
# Under a release's headline: nothing changes before the restart that follows the download.
updates-text-available = You have { $version }. Nothing changes until you restart.
# A release that changes nothing here, but offers items to add.
updates-text-offered = Up to date. New in release { $release }: tick what to add.
updates-downloading-release = Downloading FemtoChess { $release }
# The sizes as `megabytes` writes them: "3.1 MB of 14.2 MB".
updates-progress = { $done } of { $total }
updates-ready-headline = FemtoChess { $release } is ready
updates-text-ready = It installs as the board restarts, in about a minute: keep the board powered until it is done.
updates-ready-files-headline = The new files are on the card
updates-text-ready-files = They are used once the board restarts.
updates-installing = Installing FemtoChess { $release }
updates-text-installing = The board restarts to install it. Keep it powered until it is done.
# The board's own screen while it writes its new firmware, under "Installing FemtoChess 0.2.0".
updates-text-writing = Do not switch the board off. It restarts by itself in about a minute.
# A release's firmware, on its line.
updates-firmware-row = Firmware { $version }
# An item's files to download, when there are several.
updates-files = { $count } files
# The line of the card's files that a release withdraws.
updates-withdrawn = Withdrawn
updates-removed =
    { $count ->
        [one] One file goes from the card
       *[other] { $count } files go from the card
    }
# The buttons. $size as `megabytes` writes it.
updates-check-now = Check now
updates-download = Download { $size }
updates-restart-to-install = Restart to install
# The card's new files only.
updates-restart-to-use = Restart to use them
# In place of the buttons, during a game.
updates-after-the-game = Updates wait until the game is over.
# A size: $size in megabytes, its decimals as the language writes them ("13.9").
megabytes = { $size } MB
# Why a check or a download failed.
update-failed-offline = Could not reach the updates' server: is the Wi-Fi on the Internet?
# $status: the server's HTTP status, "503".
update-failed-server = The updates' server answered with an error ({ $status }).
update-failed-signature = This release is not signed by FemtoChess: refused.
update-failed-manifest = This release's list of files could not be read.
update-failed-later = This release needs a newer FemtoChess: install it with the web installer.
update-failed-space = Not enough room on the card: { $needed } needed, { $free } free.
# $file: the file's name.
update-failed-file = A file was not the right one ({ $file }): nothing changed.
update-failed-cut = The connection was cut: nothing changed.
update-failed-card = The card could not be written.
update-failed-install = The new firmware could not be installed.

## What the board asks on its squares, as notices

# A book chosen on the board.
book-chosen = Book: { $name }
book-chosen-not-for-maia = Book: { $name } ({ not-for-maia })
# Maia's level chosen on the board.
maia-level-chosen = Maia plays at { $elo } Elo
# A level asked of Gaia on the board.
full-strength = Gaia plays at full strength
engine-chosen = Engine: { $name }
mode-chosen = Mode: { $mode }
switching-off = Switching off
restarting = Restarting

## Why what needs a part of the device is greyed: it has none, or the part did not start

part-absent-eboard = No e-board link on this device
part-absent-card = No SD card
part-absent-ble = No Bluetooth on this device
part-absent-wifi = No Wi-Fi on this device
part-absent-audio-out = No sound on this device
part-absent-microphone = No microphone on this device
part-failed-eboard = The e-board port did not start
part-failed-card = The SD card could not be read
part-failed-ble = Bluetooth did not start
part-failed-wifi = The radio module did not start
part-failed-audio-out = The sound chip did not start
part-failed-microphone = The microphones did not start
# The same, short enough for a tile of Home.
part-absent-short-eboard = No e-board link
part-absent-short-card = No SD card
part-absent-short-ble = No Bluetooth
part-absent-short-wifi = No Wi-Fi
part-absent-short-audio-out = No sound
part-absent-short-microphone = No microphone
part-failed-short-eboard = E-board port failed
part-failed-short-card = Card failed
part-failed-short-ble = Bluetooth failed
part-failed-short-wifi = Wi-Fi failed
part-failed-short-audio-out = Sound failed
part-failed-short-microphone = Microphones failed

## The phone's page on the board's own network, to choose a network (Wi-Fi set-up)

wifi-page-title = FemtoChess Wi-Fi
wifi-page-choose = Choose the network your board should use, then type its password.
wifi-page-choose-one = Choose a network, or type its name.
wifi-page-none-seen = The board sees no network: type its name below.
wifi-page-other = Another network
wifi-page-password = Password
wifi-page-show = Show the password
wifi-page-join = Join
wifi-page-keep-open = Keep this page open.
wifi-page-done = You can close this page: your phone goes back to its own network.
wifi-page-joining = Joining “{ $ssid }”…
wifi-page-joined = Your board is on “{ $ssid }”.
wifi-page-failed = Could not join “{ $ssid }”: { $why }.
wifi-page-wrong-password = wrong password
wifi-page-not-found = the board does not see it
wifi-page-no-address = it gave the board no address
# Read aloud by a phone's screen reader, for a network's bars.
wifi-page-signal = signal { $percent }%

## The phone's page that signs in to Lichess

signin-page-outdated = This sign-in link is out of date
signin-page-cancelled = Sign-in cancelled
signin-page-failed = Sign-in failed
signin-page-scan-again = Scan the code on the board again.
signin-page-done = Your board can play on Lichess now. You can close this page.
signin-page-signed-in-as = Signed in as { $user }
signin-page-not-found = Not found

## The vintage programs: what each is, under its name (never translated), on New game for a program without levels.
## Names of people, makers, machines and places stay as they are.

vintage-about-microchess = Peter Jennings's KIM-1 program, the first sold for a home computer
vintage-about-sargon25 = Dan and Kathe Spracklen's Sargon on AVE's Auto Response Board, from your ROM
vintage-about-gms30 = The Spracklens' Sargon 3.0, AVE's Grand Master Series module for the Auto Response Board, from your ROM
vintage-about-gms40 = The Spracklens' Sargon 4.0, AVE's Grand Master Series module for the Auto Response Board, from your ROM
vintage-about-sargon35 = The Spracklens' Sargon 3.5, a module for the Auto Response Board, from your ROM
vintage-about-arbv2 = The Spracklens' Sargon 4.0 on Steve Braid's ARB V2 (2012), from your ROM
vintage-about-rebel5 = Ed Schröder's program for the Mephisto modular board, from your ROM
vintage-about-mm4 = Ed Schröder's program for the Mephisto modular board, from your ROM
vintage-about-mm5 = Ed Schröder's program for the Mephisto modular board, from your ROM
vintage-about-ssensor4 = David Kittinger's first program for Novag's pressure board, from your ROM
vintage-about-const = David Kittinger's new program for Novag's pressure board, from your ROM
vintage-about-const36 = The Constellation's program improved, on a 3.6 MHz 65C02, from your ROM
vintage-about-constq = The last Constellation, on a 4 MHz 65C02, from your ROM
vintage-about-supercon = David Kittinger's tactical program for Novag's pressure board, from your ROM
vintage-about-fexcel12a = The Excellence's first program, model EP12, from your ROM
vintage-about-fexcel12 = Model EP12's other program, on a 4 MHz 65C02, from your ROM
vintage-about-fexcela = Dan and Kathe Spracklen's program for Fidelity's pressure board, from your ROM
vintage-about-fexcel = The Excellence's later program, the Voice Excellence's too, from your ROM
vintage-about-fexcelp = Dan and Kathe Spracklen's program for Fidelity's pressure board, from your ROM
vintage-about-granits = Peter Reckwitz's Par Excellence on an 8 MHz 65C02, by Remote Control Systems, from your ROM
vintage-about-glasgow = Thomas Nitsche and Elmar Henne's world microcomputer champion of 1984, a 68000 Mephisto, from your ROM
vintage-about-amsterd = Richard Lang's world microcomputer champion of 1985, a 68000 Mephisto, from your ROM
vintage-about-amsterdg = Richard Lang's Amsterdam on the Glasgow's board, from your ROM
vintage-about-dallas16 = Richard Lang's world microcomputer champion of 1986, a 68000 Mephisto, from your ROM
vintage-about-dallas16g = Richard Lang's Dallas on the Glasgow's board, from your ROM
vintage-about-roma16 = Richard Lang's world microcomputer champion of 1987, a 68000 Mephisto, from your ROM
vintage-about-roma16g = Richard Lang's Roma on the Glasgow's board, from your ROM
vintage-about-dallas32 = Richard Lang's Dallas on a 68020 at 14 MHz, a 32-bit Mephisto, from your ROM
vintage-about-dallas32a = Another version of Richard Lang's Dallas 68020, from your ROM
vintage-about-roma32 = Richard Lang's Roma on a 68020 at 14 MHz, a 32-bit Mephisto, from your ROM
vintage-about-const36a = David Kittinger's Quattro program for the Novag Constellation 3.6 MHz, from your ROM
vintage-about-cexpert = David Kittinger's program for the Novag Constellation Expert, from your ROM
vintage-about-cfortea = David Kittinger's program for the Novag Constellation Forte, version A, from your ROM
vintage-about-cfortea1 = David Kittinger's program for the Novag Constellation Forte, version A (second set), from your ROM
vintage-about-cforteb = David Kittinger's program for the Novag Constellation Forte, version B, from your ROM
vintage-about-cforteb1 = David Kittinger's program for the Novag Constellation Forte, version B (second set), from your ROM
vintage-about-sexperta = David Kittinger's program for the Novag Super Expert, version A, from your ROM
vintage-about-sexperta1 = David Kittinger's program for the Novag Super Expert, version A (second set), from your ROM
vintage-about-sexperta2 = David Kittinger's program for the Novag Super Expert, version A (third set), from your ROM
vintage-about-sexpertb = David Kittinger's program for the Novag Super Expert, version B, from your ROM
vintage-about-sexpertc = David Kittinger's program for the Novag Super Expert, version C 3.6, from your ROM
vintage-about-sexpertc1 = David Kittinger's program for the Novag Super Expert, version C 3.0, from your ROM
vintage-about-sexpertc2 = David Kittinger's program for the Novag Super Expert, version C 1.2, from your ROM
vintage-about-sfortea = David Kittinger's program for the Novag Super Forte, version A, from your ROM
vintage-about-sfortea1 = David Kittinger's program for the Novag Super Forte, version A (second set), from your ROM
vintage-about-sfortea2 = David Kittinger's program for the Novag Super Forte, version A (third set), from your ROM
vintage-about-sforteb = David Kittinger's program for the Novag Super Forte, version B, from your ROM
vintage-about-sfortec = David Kittinger's program for the Novag Super Forte, version C 3.6, from your ROM
vintage-about-sfortec1 = David Kittinger's program for the Novag Super Forte, version C 1.2, from your ROM
vintage-about-sgalaxyb = Frans Morsch's program for the CXG Sphinx Galaxy (version 1.03), from your ROM
vintage-about-sgalaxya = Frans Morsch's program for the CXG Sphinx Galaxy (version 2.00), from your ROM
vintage-about-sgalaxy = Frans Morsch's program for the CXG Sphinx Galaxy, from your ROM
vintage-about-sdtora = Frans Morsch's program for the CXG Sphinx Dominator (version 2.04), from your ROM
vintage-about-sdtor = Frans Morsch's program for the CXG Sphinx Dominator, from your ROM
vintage-about-scmder = Frans Morsch's program for the CXG Sphinx Commander, from your ROM
vintage-about-y532xl = Ulf Rathsman's program for the Yeno 532 XL, from your ROM
vintage-about-mondial = Frans Morsch's Nona for the Mephisto Mondial, from your ROM
vintage-about-bup = Ulf Rathsman's blitz and problem module for the Mephisto modular boards, from your ROM
vintage-about-bupa = Ulf Rathsman's blitz and problem module for the Mephisto modular boards, from your ROM
vintage-about-bupb = Ulf Rathsman's blitz and problem module for the Mephisto modular boards, from your ROM
vintage-about-bupp = Ulf Rathsman's B&P prototype at 2 MHz, from your ROM
vintage-about-mm2 = Ulf Rathsman's program for the Mephisto MM II (v4.00), from your ROM
vintage-about-mm2a = Ulf Rathsman's program for the Mephisto MM II (v3.00), from your ROM
vintage-about-mm2b = Ulf Rathsman's program for the Mephisto MM II (v2.00), from your ROM
vintage-about-mm2c = Ulf Rathsman's program for the Mephisto MM II, an earlier set, from your ROM
vintage-about-mm2d = Ulf Rathsman's program for the Mephisto MM II, an earlier set, from your ROM
vintage-about-mm2e = Ulf Rathsman's program for the Mephisto MM II, an earlier set, from your ROM
vintage-about-mm2f = Ulf Rathsman's program for the Mephisto MM II, an earlier set, from your ROM
vintage-about-mm2nona = Frans Morsch's Nona on the Mephisto MM II's board, Dutch champion of 1985, from your ROM
vintage-about-smondial = Frans Morsch's program for the Mephisto Super Mondial, from your ROM
vintage-about-smondialab = Frans Morsch's program for the Mephisto Super Mondial (AB), from your ROM
vintage-about-smondialb = Frans Morsch's program for the Mephisto Super Mondial (B), from your ROM
# "Mephisto Rebell 5,0": the machine, as it was sold and as MAME names it; the program is Rebel 5.0.
vintage-about-rebel5a = Ed Schröder's program for the Mephisto Rebell 5,0, another set, from your ROM
vintage-about-rebel5b = Ed Schröder's program for the Mephisto Rebell 5,0, another set, from your ROM
vintage-about-mm4a = Ed Schröder's program for the Mephisto MM IV (v7.00), from your ROM
vintage-about-mm4b = Ed Schröder's program for the Mephisto MM IV (v6.00), from your ROM
vintage-about-mm4tk = Ed Schröder's MM IV program, hacked for the 18 MHz TurboKit, from your ROM
vintage-about-montec = Frans Morsch's program for the Mephisto Monte Carlo, from your ROM
vintage-about-monteca = Frans Morsch's program for the Mephisto Monte Carlo (MC2), from your ROM
vintage-about-mondial2 = Frans Morsch's program for the Mephisto Mondial II, from your ROM
vintage-about-mega4 = Ed Schröder's program for the Mephisto Mega IV, from your ROM
vintage-about-mega4a = Ed Schröder's program for the Mephisto Mega IV, another set, from your ROM
vintage-about-smondial2 = Ed Schröder's program for the Mephisto Super Mondial II, from your ROM
vintage-about-academy = Ed Schröder's program for the Mephisto Academy, from your ROM
vintage-about-academyg = Ed Schröder's program for the Mephisto Academy, in German, from your ROM
vintage-about-academyga = Ed Schröder's program for the Mephisto Academy, in German, from your ROM
vintage-about-academygb = Ed Schröder's program for the Mephisto Academy, in German, from your ROM
vintage-about-academyd = Ed Schröder's program for the Mephisto Academy, in Dutch, from your ROM
vintage-about-academytt = Ed Schröder's Polgar program on the Mephisto Academy (prototype), from your ROM
vintage-about-mm4rebel = Ed Schröder's Polgar program on a Mephisto MM IV module, world champion of 1989, from your ROM
vintage-about-montec4 = Ed Schröder's program for the Mephisto Monte Carlo IV, from your ROM
vintage-about-polgara = Ed Schröder's program for the Mephisto Polgar (v1.10), from your ROM
vintage-about-polgar = Ed Schröder's program for the Mephisto Polgar, from your ROM
vintage-about-polgar10 = Ed Schröder's program for the Mephisto Polgar 10 MHz, from your ROM
vintage-about-polgar101 = Ed Schröder's program for the Mephisto Polgar 10 MHz (v10.1), from your ROM
vintage-about-montec4le = Ed Schröder's program for the Mephisto Monte Carlo IV Limited Edition, from your ROM
vintage-about-mm5a = Ed Schröder's program for the Mephisto MM V (v5.0), from your ROM
vintage-about-milano = Ed Schröder's program for the Mephisto Milano, from your ROM
vintage-about-milano10 = Ed Schröder's program for the Mephisto Milano (v1.02, 10 MHz), from your ROM
vintage-about-milanoa = Ed Schröder's program for the Mephisto Milano (v1.01), from your ROM
vintage-about-milanoa10 = Ed Schröder's program for the Mephisto Milano (v1.01, 10 MHz), from your ROM
vintage-about-modena = Frans Morsch's program for the Mephisto Modena, from your ROM
vintage-about-modenaa = Frans Morsch's program for the Mephisto Modena, another set, from your ROM
vintage-about-modenab = Frans Morsch's program for the Mephisto Modena, another set, from your ROM
vintage-about-nshort = Ed Schröder's program for the Mephisto Nigel Short (Milano 2.00), from your ROM
vintage-about-nshort20 = Ed Schröder's program for the Mephisto Nigel Short (Milano 2.00, 20 MHz), from your ROM
vintage-about-nshort10 = Ed Schröder's program for the Mephisto Nigel Short (Milano 2.00, 10 MHz), from your ROM
vintage-about-bup25 = Lars Hjorth's 2025 update of Ulf Rathsman's B&P module for the Mephisto modular boards, from your ROM
vintage-about-mondl68k = Richard Lang's Dallas program for the Mephisto Mondial 68000XL, from your ROM
vintage-about-alm16 = Richard Lang's program for the Mephisto Almeria 16 Bit module (v0.13), from your ROM
vintage-about-alm16a = Richard Lang's program for the Mephisto Almeria 16 Bit module (v0.13), from your ROM
vintage-about-alm32 = Richard Lang's program for the Mephisto Almeria 16 Bit module (v0.13), from your ROM
vintage-about-alm32_oc = Richard Lang's program for the Mephisto Almeria 16 Bit module (v0.13), from your ROM
vintage-about-alm32_oc_alt = Richard Lang's program for the Mephisto Almeria 16 Bit module (v0.13), from your ROM
vintage-about-roma2 = Richard Lang's Roma program for the Mephisto Roma II module, from your ROM
vintage-about-port16 = Richard Lang's program for the Mephisto Portorose 16 Bit module, from your ROM
vintage-about-port32 = Richard Lang's program for the Mephisto Portorose 32 Bit module (v1.04), from your ROM
vintage-about-port32_oc = Richard Lang's program for the Mephisto Portorose 32 Bit module (v1.04, 24 MHz), from your ROM
vintage-about-port32a = Richard Lang's program for the Mephisto Portorose 32 Bit module (v1.03), from your ROM
vintage-about-port32a_oc = Richard Lang's program for the Mephisto Portorose 32 Bit module (v1.03, 24 MHz), from your ROM
vintage-about-port32b = Richard Lang's program for the Mephisto Portorose 32 Bit module (v1.01), from your ROM
vintage-about-port32b_oc = Richard Lang's program for the Mephisto Portorose 32 Bit module (v1.01, 24 MHz), from your ROM
vintage-about-port32t = Richard Lang's Portorose program on the Mephisto 68030 tournament machine (home version, 36 MHz), from your ROM
vintage-about-lyon16 = Richard Lang's program for the Mephisto Lyon 16 Bit module (v2.09), from your ROM
vintage-about-lyon16a = Richard Lang's program for the Mephisto Lyon 16 Bit module (v2.07), from your ROM
vintage-about-lyon32 = Richard Lang's program for the Mephisto Lyon 32 Bit module, from your ROM
vintage-about-lyon32_oc = Richard Lang's program for the Mephisto Lyon 32 Bit module (24 MHz), from your ROM
vintage-about-lyon32t = Richard Lang's Lyon program on the Mephisto 68030 tournament machine (home version), from your ROM
vintage-about-lyon32t8 = Richard Lang's Lyon program on the Mephisto tournament machine (50 MHz, 8 MB), from your ROM
vintage-about-van16 = Richard Lang's program for the Mephisto Vancouver 16 Bit module, from your ROM
vintage-about-van32 = Richard Lang's program for the Mephisto Vancouver 32 Bit module, from your ROM
vintage-about-van32_oc = Richard Lang's program for the Mephisto Vancouver 32 Bit module (24 MHz), from your ROM
vintage-about-van32t = Richard Lang's Vancouver program on the Mephisto 68030 tournament machine (home version), from your ROM
vintage-about-van32t8 = Richard Lang's Vancouver program on the Mephisto tournament machine (50 MHz, 8 MB), from your ROM
vintage-about-berl32t8p = Richard Lang's unreleased TM Berlin program for the Mephisto tournament machine, from your ROM
vintage-about-berl16 = Richard Lang's program for the Mephisto Berlin 68000 (v0.03), from your ROM
vintage-about-berl16_oc = Richard Lang's program for the Mephisto Berlin 68000 (v0.03, 24 MHz), from your ROM
vintage-about-berl16a = Richard Lang's program for the Mephisto Berlin 68000 (v0.02), from your ROM
vintage-about-berl16a_oc = Richard Lang's program for the Mephisto Berlin 68000 (v0.02, 24 MHz), from your ROM
vintage-about-gen32 = Richard Lang's program for the Mephisto Genius 68030 module (v4.01), from your ROM
vintage-about-gen32_oc = Richard Lang's program for the Mephisto Genius 68030 module (v4.01, 66 MHz), from your ROM
vintage-about-gen32a = Richard Lang's program for the Mephisto Genius 68030 module (v4.00), from your ROM
vintage-about-gen32a_oc = Richard Lang's program for the Mephisto Genius 68030 module (v4.00, 66 MHz), from your ROM
vintage-about-montreal = Richard Lang's Roma program for the Mephisto Montreal 68000, from your ROM
vintage-about-berlinp = Richard Lang's program, the Genius's, for the Mephisto Berlin Professional 68020, from your ROM
vintage-about-lond16 = Richard Lang's London program, the upgrade for the Mephisto 16 Bit modules, from your ROM
vintage-about-lond32 = Richard Lang's London program, the upgrade for the Mephisto 32 Bit modules, from your ROM
vintage-about-lond32_oc = Richard Lang's London program, the upgrade for the Mephisto 32 Bit modules (24 MHz), from your ROM
vintage-about-lond32t = Richard Lang's London program on the Mephisto 68030 tournament machine (home version), from your ROM
vintage-about-lond32t8 = Richard Lang's London program on the Mephisto tournament machine (50 MHz, 8 MB), from your ROM
vintage-about-gen32l = Richard Lang's London program, the upgrade for the Mephisto Genius 68030 module, from your ROM
vintage-about-gen32l_oc = Richard Lang's London program, the upgrade for the Mephisto Genius 68030 module (66 MHz), from your ROM
vintage-about-berl16l = Richard Lang's London program, the upgrade for the Mephisto Berlin 68000, from your ROM
vintage-about-berl16l_oc = Richard Lang's London program, the upgrade for the Mephisto Berlin 68000 (24 MHz), from your ROM
vintage-about-berlinpl = Richard Lang's London program, the upgrade for the Mephisto Berlin Professional, from your ROM
vintage-about-fex68k = Dan and Kathe Spracklen's program for the Fidelity Excel 68000, from your ROM
vintage-about-fex68ka = Another dump of the Spracklens' program for the Fidelity Excel 68000, from your ROM
vintage-about-fex68kb = A third dump of the Spracklens' program for the Fidelity Excel 68000, from your ROM
vintage-about-fdes2000d = Dan and Kathe Spracklen's program for the Fidelity Designer 2000 Display, from your ROM
vintage-about-fdes2100d = Dan and Kathe Spracklen's program for the Fidelity Designer 2100 Display, with its opening book, from your ROM
vintage-about-fdes2100da = Dan and Kathe Spracklen's program for the Fidelity Designer 2100 Display, with another book ROM, from your ROM
vintage-about-fex68km2 = Dan and Kathe Spracklen's program for the Fidelity Excel 68000 Mach II, from your ROM
vintage-about-fex68km2a = Dan and Kathe Spracklen's program for the Fidelity Excel 68000 Mach II, another dump, from your ROM
vintage-about-fex68km3 = Dan and Kathe Spracklen's program for the Fidelity Excel 68000 Mach III Master 2265, from your ROM
vintage-about-fex68km3a = Dan and Kathe Spracklen's program for the Fidelity Excel 68000 Mach III Master 2265, another dump, from your ROM
vintage-about-fex68km3b = Dan and Kathe Spracklen's program for the Fidelity Excel 68000 Mach III Master 2265, a third dump, from your ROM
vintage-about-feagv2 = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde V2 (128 KiB), from your ROM
vintage-about-feagv6 = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde V6 (20 MHz, 512 KiB), from your ROM
vintage-about-feagv6_oc = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde V6 (25 MHz, 512 KiB), from your ROM
vintage-about-feagv7a_oc = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde V7 (2) (28 MHz, 1024 KiB), from your ROM
vintage-about-feagv7c_oc = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde V7 (4) (28 MHz, 1024 KiB), from your ROM
vintage-about-feagv9 = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde V9 (1) 32 MHz (68030, 1024 KiB), from your ROM
vintage-about-feagv9_oc = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde V9 (1) 40 MHz (68030, 1024 KiB), from your ROM
vintage-about-feagv9a = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde V9 (2) 32 MHz (68030, 1024 KiB), from your ROM
vintage-about-feagv9a_oc = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde V9 (2) 40 MHz (68030, 1024 KiB), from your ROM
vintage-about-feagv9b = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde V9 (3) 32 MHz (68030, 1024 KiB), from your ROM
vintage-about-feagv9b_oc = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde V9 (3) 40 MHz (68030, 1024 KiB), from your ROM
vintage-about-feagv9c = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde V9 (4) 32 MHz (68030, 1024 KiB), from your ROM
vintage-about-feagv9c_oc = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde V9 (4) 40 MHz (68030, 1024 KiB), from your ROM
vintage-about-feagv3 = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde V3 (512 KiB), from your ROM
vintage-about-feagv4 = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde 2265, from your ROM
vintage-about-feagv4a = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde 2265, another dump, from your ROM
vintage-about-feagv4b = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde 2265, a third dump, from your ROM
vintage-about-feagv5 = The Spracklens' program on the Fidelity Elite Avant Garde V5's two 68000s, from your ROM
vintage-about-feagv7 = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde 2325 on a 68020, from your ROM
vintage-about-feagv7a = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde 2325, another dump, from your ROM
vintage-about-feagv7b = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde 2325, a third dump, from your ROM
vintage-about-feagv7c = Dan and Kathe Spracklen's program for the Fidelity Elite Avant Garde 2325, a fourth dump, from your ROM
vintage-about-fdes2265 = Dan and Kathe Spracklen's program for the Fidelity Designer Mach III Master 2265, from your ROM
vintage-about-fdes2265a = Dan and Kathe Spracklen's program for the Fidelity Designer Mach III Master 2265, another dump, from your ROM
vintage-about-fex68km4 = Dan and Kathe Spracklen's program for the Fidelity Excel 68020 Mach IV Master 2325, from your ROM
vintage-about-fex68km4a = Dan and Kathe Spracklen's program for the Fidelity Excel 68020 Mach IV Master 2325, another dump, from your ROM
vintage-about-feagv10 = The Spracklens' program for the Fidelity Elite Avant Garde V10 on a 68040, from your ROM
vintage-about-fdes2325 = Dan and Kathe Spracklen's program for the Fidelity Designer Mach IV 68020 Master 2325, from your ROM
vintage-about-premiere = Richard Lang's Vancouver program for the Fidelity Elite Premiere, from your ROM
vintage-about-feagv11 = Wilfried Bucke's 68060 Fidelity Elite Avant Garde, with the Spracklens' V10 program, from your ROM
vintage-about-diablo68 = David Kittinger's program for the Novag Diablo 68000, from your ROM
vintage-about-diablo68a = David Kittinger's program for the Novag Diablo 68000, another dump, from your ROM
vintage-about-diablo68b = David Kittinger's program for the Novag Diablo 68000, a third dump, from your ROM
vintage-about-diablo68c = David Kittinger's program for the Novag Diablo 68000, a fourth dump, from your ROM
vintage-about-scorpio68 = David Kittinger's program for the Novag Scorpio 68000, from your ROM
vintage-about-sphinx40 = Mark Taylor's Cyrus 68K, with advice from David Levy, for the CXG Sphinx 40, from your ROM
vintage-about-chmate = Peter Jennings's MicroChess, improved, for the Commodore Chessmate, from your ROM
vintage-about-prodigy = Morphy, after Sargon 2.5, for the Applied Concepts Destiny Prodigy, from your ROM
vintage-about-ssystem3 = Mike Johnson's program (Philidor Software) for the SciSys Chess Champion Super System III, from your ROM
vintage-about-ssystem4 = Mike Johnson's program (Philidor Software) for the SciSys Chess Champion Super System IV, from your ROM
vintage-about-intchess = Intelligent Games' program for their Intelligent Chess, made by SciSys, from your ROM
vintage-about-cncchess2 = The program of Conic's Computer Chess (model 7012), from your ROM
vintage-about-cncchess2x = The program of Conic's Computer Chess (model 7012, modified version), from your ROM
vintage-about-cncchess3 = The program of Conic's Computer Chess (model 7013 Korchnoi), from your ROM
vintage-about-schess = Julio Kaplan and Craig Barnes's program for the SciSys Sensor Chess, from your ROM
vintage-about-ccmk5 = David Broughton and Mark Taylor's program (Philidor Software) for the SciSys Chess Champion Mark V, from your ROM
vintage-about-prschess = Julio Kaplan and Craig Barnes's program for the SciSys President Chess, from your ROM
vintage-about-compan = Julio Kaplan and Craig Barnes's program for the SciSys Chess Companion, from your ROM
vintage-about-ccmk6 = David Broughton and Mark Taylor's program (Philidor Software) for the SciSys Chess Champion Mark VI, from your ROM
vintage-about-conc = Ulf Rathsman's program for the Conchess standard module, from your ROM
vintage-about-conca = Ulf Rathsman's program for the Conchess standard module, another dump, from your ROM
vintage-about-sstar28k = Julio Kaplan and Craig Barnes's program for the SciSys Superstar 28K, from your ROM
vintage-about-concgla = Ulf Rathsman's Glasgow for the Conchess Princhess, from your ROM
vintage-about-concglap = Ulf Rathsman's Glasgow Plus for the Conchess Plymate, from your ROM
vintage-about-concglapa = Ulf Rathsman's Glasgow Plus for the Conchess Plymate, another dump, from your ROM
vintage-about-tstar432 = Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Turbostar 432, from your ROM
vintage-about-tstar432a = Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Turbostar 432, dumped from a Superstar 36K, from your ROM
vintage-about-tstar432b = Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Turbostar 432, another dump, from your ROM
vintage-about-concams = Ulf Rathsman's Amsterdam for the Conchess Plymate, from your ROM
vintage-about-concams5 = Ulf Rathsman's Amsterdam for the Conchess Plymate, its 5.5 MHz module, from your ROM
vintage-about-concams8 = Ulf Rathsman's Amsterdam for the Conchess Plymate A2/8, its 8 MHz module, from your ROM
vintage-about-stratos = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Stratos, from your ROM
vintage-about-stratosa = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Stratos, another revision, from your ROM
vintage-about-tkinga = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Turbo King (version B), from your ROM
vintage-about-tkingb = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Turbo King (version B, another revision), from your ROM
vintage-about-cc2150 = Julio Kaplan and Craig Barnes's program for the Chess Champion 2150, made by Saitek, from your ROM
vintage-about-coronaa = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Corona (version C), from your ROM
vintage-about-coronab = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Corona (version C, another revision), from your ROM
vintage-about-simultanoa = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Simultano (version B), from your ROM
vintage-about-simultano = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Simultano (version C), from your ROM
vintage-about-tking = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Turbo King (version D), from your ROM
vintage-about-tkingx = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Turbo King II (modified D++ version), from your ROM
vintage-about-corona = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Corona (version D+), from your ROM
vintage-about-coronax = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Corona II (modified D++ version), from your ROM
vintage-about-concvicp = Ulf Rathsman's Victoria for the Conchess Plymate (prototype), from your ROM
vintage-about-csc = Dan and Kathe Spracklen's program for the Fidelity Champion Sensory Chess Challenger, from your ROM
vintage-about-csce = The Spracklens' program for the Fidelity Elite Champion Challenger, from your ROM
vintage-about-cscet = The Fidelity Elite Champion that won the 1981 world championship in Travemünde, from your ROM
vintage-about-fpres = Dan and Kathe Spracklen's program for the Fidelity Prestige Challenger, from your ROM
vintage-about-fpresa = Another set of the Fidelity Prestige Challenger's original program by Dan and Kathe Spracklen, from your ROM
vintage-about-fpresb = Another set of the Fidelity Prestige Challenger's original program by Dan and Kathe Spracklen, from your ROM
vintage-about-fpresc = Another set of the Fidelity Prestige Challenger's original program by Dan and Kathe Spracklen, from your ROM
vintage-about-fpresd = Another set of the Fidelity Prestige Challenger's original program by Dan and Kathe Spracklen, from your ROM
vintage-about-fprese = Another set of the Fidelity Prestige Challenger's original program by Dan and Kathe Spracklen, from your ROM
vintage-about-fscc9b = Dan and Kathe Spracklen's program for the Fidelity Sensory Chess Challenger “9”, revision B, from your ROM
vintage-about-fscc9c = Dan and Kathe Spracklen's program for the Fidelity Sensory Chess Challenger “9”, revision C, from your ROM
vintage-about-fscc9 = Dan and Kathe Spracklen's program for the Fidelity Sensory Chess Challenger “9” (rev. D), from your ROM
vintage-about-super9cc = The Elite A/S program on the Fidelity Super “9” Sensory Chess Challenger, from your ROM
vintage-about-feas = Dan and Kathe Spracklen's program for the Fidelity Elite A/S Challenger, from your ROM
vintage-about-fpresbu = The Spracklens' Budapest program for the Fidelity Prestige Challenger, from your ROM
vintage-about-feasbu = The Spracklens' Budapest program for the Fidelity Elite A/S Challenger, from your ROM
vintage-about-feasbua = The Budapest program on the Fidelity Elite A/S model EWC (3.58 MHz), from your ROM
vintage-about-fscc9ps = Fidelity Deutschland's Sensory 9 on a board of magnets, from your ROM
vintage-about-fpresgla = The Spracklens' Glasgow program for the Fidelity Prestige Challenger, from your ROM
vintage-about-feasgla = The Spracklens' Glasgow program for the Fidelity Elite A/S Challenger, from your ROM
vintage-about-feasglaa = The Spracklens' Glasgow program for the Fidelity Elite A/S Challenger, another set, from your ROM
vintage-about-feasglab = The Spracklens' Glasgow program for the Fidelity Elite A/S Challenger, a third set, from your ROM
vintage-about-fscc12a = The Spracklens' program for the Fidelity Sensory Chess Challenger “12”, from your ROM
vintage-about-felega = The Spracklens' program for the Fidelity Elegance Chess Challenger (model AS12), from your ROM
vintage-about-felega1 = The Spracklens' program for the Fidelity Elegance Chess Challenger (model AS12), another set, from your ROM
vintage-about-felega2 = The Spracklens' program for the Fidelity Elegance Chess Challenger (model AS12), a third set, from your ROM
vintage-about-felega3 = The Spracklens' program for the Fidelity Elegance Chess Challenger (model AS12), a fourth set, from your ROM
vintage-about-feasx = A 5 MHz prototype of the Fidelity Elite A/S, from your ROM
vintage-about-fexceld = The Spracklens' 1987 Excellence program in the Fidelity Excel Display, from your ROM
vintage-about-fexcelv = The Spracklens' 1987 Excellence program in the Fidelity Voice Excellence, from your ROM
vintage-about-fexcelpa = Another ROM of the Fidelity Par Excellence, from your ROM
vintage-about-feag = The Spracklens' program for the Fidelity Elite Avant Garde (model 6081), from your ROM
vintage-about-feagpriv = Fidelity Deutschland's conversion of the Elite Avant Garde, from your ROM
vintage-about-feag2100 = The Spracklens' program for the Fidelity Elite Avant Garde 2100, from your ROM
vintage-about-feag2100a = The Spracklens' program for the Fidelity Elite Avant Garde 2100, another set, from your ROM
vintage-about-feleg = The Spracklens' program for the Fidelity Elegance Chess Challenger (model 6085), from your ROM
vintage-about-fscc12 = The Spracklens' program for the Fidelity Sensory Chess Challenger “12 B” (model 6086), from your ROM
vintage-about-chesstera = Fidelity's talking Chesster Challenger, from your ROM
vintage-about-chesster = Fidelity's talking Chesster Challenger, version 1.3, from your ROM
vintage-about-grandmas = The Milton Bradley Grand Master moves its pieces with a magnet under the board, from your ROM
vintage-about-fphantom = The Fidelity Phantom moves its pieces with a magnet under the board, from your ROM
vintage-about-cphantom = The Fidelity Chesster Phantom moves its pieces with a magnet under the board, from your ROM
vintage-about-emirage = The Excalibur Mirage moves its pieces with a magnet under the board, from your ROM
vintage-about-kishona = The German Kishon Chesster (Fidelity), version 2.2, from your ROM
vintage-about-kishon = The German Kishon Chesster (Fidelity), version 2.3, from your ROM
vintage-about-compan2 = Kaare Danielsen's LogiChess for the SciSys Chess Companion II, from your ROM
vintage-about-expchess = Kaare Danielsen's LogiChess for the SciSys Explorer Chess, from your ROM
vintage-about-turbo16k = Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Turbo 16K, from your ROM
vintage-about-t1850 = Julio Kaplan and Craig Barnes's 16-level program for Tandy's 1850 Deluxe Table Chess, made by SciSys, from your ROM
vintage-about-leonardob = Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Leonardo (version 1.0), from your ROM
vintage-about-leonardoa = Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Leonardo (version 1.2), from your ROM
vintage-about-leonardo = Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Leonardo, from your ROM
vintage-about-turbos24k = Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Turbo S-24K, from your ROM
vintage-about-galileo = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Galileo, from your ROM
vintage-about-conquist = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Conquistador, from your ROM
vintage-about-renaissa = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Renaissance, from your ROM
vintage-about-renaissaa = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Renaissance, second ROM, from your ROM
vintage-about-renaissab = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Renaissance, third ROM, from your ROM
vintage-about-constjr = David Kittinger's program for the Novag Constellation Junior, from your ROM
vintage-about-nvip = David Kittinger's program for the Novag VIP, a keypad machine, from your ROM
vintage-about-nprimo = David Kittinger's program for the Novag Primo, from your ROM
vintage-about-accord = David Kittinger's program for the Novag Accord, from your ROM
vintage-about-supremo = David Kittinger's program for the Novag Supremo, from your ROM
vintage-about-nsvipc = David Kittinger's program for the Novag Super VIP (version 1.01), from your ROM
vintage-about-nsvipb = David Kittinger's program for the Novag Super VIP (version 1.03), from your ROM
vintage-about-nsvipa = David Kittinger's program for the Novag Super VIP (version 3.6), from your ROM
vintage-about-nsvip = David Kittinger's program for the Novag Super VIP, from your ROM
vintage-about-mentor16 = David Kittinger's program for the Novag Mentor 16, from your ROM
vintage-about-beluga = David Kittinger's program for the Novag Beluga, from your ROM
vintage-about-nsnova = David Kittinger's program for the Novag Super Nova, from your ROM
vintage-about-nsnovaa = David Kittinger's program for the Novag Super Nova, second ROM, from your ROM
vintage-about-enterp = Kaare Danielsen's LogiChess for the CXG Enterprise “S” by Newcrest, from your ROM
vintage-about-senterp = Kaare Danielsen's program for CXG's Super Enterprise (model 210), from your ROM
vintage-about-senterpc = Kaare Danielsen's program for CXG's Super Enterprise (model 210.C), from your ROM
vintage-about-scprof = Frans Morsch's program for CXG's Sphinx Chess Professor, from your ROM
vintage-about-y301xl = Intelligent Chess Software's program for the Yeno 301 XL, from your ROM
vintage-about-y416xl = Frans Morsch's program for the Yeno 416 XL, from your ROM
vintage-about-europa = Frans Morsch's single-chip program for the Mephisto Europa, from your ROM
vintage-about-triomphe = Intelligent Chess Software's program for the Chess King Triomphe, from your ROM
vintage-about-cmpchess = DataCash Systems' program for the CompuChess, played by its keys, from your ROM
vintage-about-ccmk1 = CompuChess's program in Novag's Chess Champion MK I, from your ROM
vintage-about-cmpchess2 = DataCash Systems' program for the CompuChess Second Edition, from your ROM
vintage-about-borisa = Applied Concepts' first program for Boris, played by its keys, from your ROM
vintage-about-boris = Applied Concepts' program for Boris (rev. 01), played by its keys, from your ROM
vintage-about-borisdpl = Applied Concepts' program for the Boris Diplomat, played by its keys, from your ROM
vintage-about-cncchess = Conic's reworked CompuChess Second Edition for its Computer Chess (model 7011), from your ROM
vintage-about-chesstrv = Philidor Software's program for SciSys's Chess Traveler (Novag Pocket Chess), from your ROM
vintage-about-ccdelta1 = SciSys's rework of Boris Master for the Chess Champion Delta-1, from your ROM
vintage-about-cp2000 = Philidor Software's program for SciSys's Chess Partner 2000, from your ROM
vintage-about-mchess = Julio Kaplan's Teletape Productions program for Mattel's Computer Chess, from your ROM
vintage-about-exechess = Philidor Software's program for SciSys's Executive Chess, from your ROM
vintage-about-tchess = Tryom's Electronic Chess program, from your ROM
vintage-about-chesstrvi = Philidor Software's program for SciSys's Chess Intercontinental Traveler, from your ROM
vintage-about-nmicro = Novag's Micro Chess program, from your ROM
vintage-about-nmicro2 = Heuristic Software's program for the Novag Micro II, from your ROM
vintage-about-mephisto = Thomas Nitsche and Elmar Henne's program for the first Mephisto, from your ROM
vintage-about-mephistoa = Thomas Nitsche and Elmar Henne's program for the first Mephisto, second ROM set, from your ROM
vintage-about-mephisto1x = Thomas Nitsche and Elmar Henne's program for the Mephisto 1X, from your ROM
vintage-about-mephisto2 = Thomas Nitsche and Elmar Henne's program for the Mephisto II, from your ROM
vintage-about-mephisto2a = Thomas Nitsche and Elmar Henne's program for the Mephisto II, set 2, from your ROM
vintage-about-mephisto2b = Thomas Nitsche and Elmar Henne's program for the Mephisto II, set 3, from your ROM
vintage-about-mephistoe2o = Thomas Nitsche and Elmar Henne's program for the first Mephisto ESB II, from your ROM
vintage-about-mephistoe2 = Thomas Nitsche and Elmar Henne's program for the Mephisto ESB II (ESB 6000 board), from your ROM
vintage-about-mephistoe2a = Thomas Nitsche and Elmar Henne's program for the Mephisto ESB II, set 2, from your ROM
vintage-about-mephistoj = Thomas Nitsche and Elmar Henne's program for the Mephisto Junior, from your ROM
vintage-about-mephisto3 = Thomas Nitsche and Elmar Henne's program for the Mephisto III, on its ESB 6000 board, from your ROM
vintage-about-mephisto3a = Thomas Nitsche and Elmar Henne's program for the Mephisto III, set 2, from your ROM
vintage-about-mephisto3b = Thomas Nitsche and Elmar Henne's program for the Mephisto III, set 3, from your ROM
vintage-about-mephisto3c = Thomas Nitsche and Elmar Henne's program for the Mephisto III, set 4, from your ROM
vintage-about-mephisto3d = Thomas Nitsche and Elmar Henne's program for the Mephisto III, set 5, from your ROM
vintage-about-mm1 = Thomas Nitsche and Elmar Henne's program for the Mephisto MM I modular, from your ROM
vintage-about-mm1a = Thomas Nitsche and Elmar Henne's program for the Mephisto MM I modular, version A, from your ROM
vintage-about-mmirage = Thomas Nitsche and Elmar Henne's program for the Mephisto Mirage, from your ROM
vintage-about-miniscc = Ron Nelson's program for the Fidelity Mini Sensory Chess Challenger (MCS-48 version), from your ROM
vintage-about-miniscco = Ron Nelson's program for the Fidelity Mini Sensory Chess Challenger (Z8 version), from your ROM
vintage-about-cac_z8 = Ron Nelson's program for the Fidelity Mini Sensory · Challenger Advanced Chess (Z8 version), from your ROM
vintage-about-cbo_z8 = Ron Nelson's program for the Fidelity Mini Sensory · Challenger Book Openings (Z8 version), from your ROM
vintage-about-classica = Ron Nelson's program for the Fidelity Classic (model CC8), from your ROM
vintage-about-classic = Ron Nelson's program for the Fidelity Classic (model 6079), also the Gambit's, from your ROM
vintage-about-gambitv = Ron Nelson's program for the Fidelity Gambit Voice, from your ROM
vintage-about-feldo = Ron Nelson's program for the Fidelity Eldorado Chess Challenger, made by CXG, from your ROM
vintage-about-im01 = The program of Svetlana's Soviet Elektronika IM-01, from your ROM
vintage-about-im01t = The improved program of Svetlana's Elektronika IM-01T, from your ROM
vintage-about-im05 = The program of Svetlana's Elektronika IM-05, from your ROM
vintage-about-debutm = Vladimir Rybinkin's Mirage program for Energopribor's Debut-M, from your ROM
vintage-about-diogenes501 = Jörg Burwitz’s DOS program with its opening book, from your archive
vintage-about-rex230 = The DOS program by Larry Kaufman and Don Dailey, from your archive
vintage-about-zarkov304 = The DOS program by John Stanback, from your archive
vintage-about-psion213 = The DOS program by Richard Lang, from your archive
vintage-about-sargon5 = The DOS program by Dan and Kathe Spracklen, from your archive
vintage-about-battle = The DOS program by Interplay, from your archive
vintage-about-battle4000 = { vintage-about-battle }
vintage-about-kgambit = The DOS program by Heuristic Software, from your archive
vintage-about-cm3000 = { vintage-about-cm2100 }
vintage-about-cm2000 = { vintage-about-cm2100 }
vintage-about-cc2175 = { vintage-about-cstal }
vintage-about-gmchess = { vintage-about-cstal }
vintage-about-cp2150 = { vintage-about-cstal }
vintage-about-ccs = { vintage-about-cstal }
vintage-about-sargon4 = { vintage-about-sargon5 }
vintage-about-sargon3 = { vintage-about-sargon5 }
vintage-about-genius2 = { vintage-about-genius3 }
vintage-about-genius4 = { vintage-about-genius5 }
vintage-about-hiarcs2 = { vintage-about-hiarcs3 }
vintage-about-hiarcs4 = { vintage-about-hiarcs3 }
vintage-about-mcp6 = { vintage-about-mcp5 }
vintage-about-mcp7 = { vintage-about-mcp5 }
vintage-about-decade3 = { vintage-about-rebel12 }
vintage-about-century12 = { vintage-about-rebel12 }
vintage-about-mcp4 = { vintage-about-mcp5 }
vintage-about-mcp8 = { vintage-about-mcp5 }
vintage-about-rebel7 = { vintage-about-rebel12 }
vintage-about-rebel8 = { vintage-about-rebel12 }
vintage-about-rebel9 = { vintage-about-rebel12 }
vintage-about-rebel10 = { vintage-about-rebel12 }
vintage-about-rebel12 = The DOS program by Ed Schröder, from your archive
vintage-about-cstal = The DOS program by Chris Whittington, from your archive
vintage-about-tascbase = The DOS program by Johan de Koning, from your archive
vintage-about-gideon = The DOS program by Ed Schröder, from your archive
vintage-about-mchess171 = The DOS program by Marty Hirsch, from your archive
vintage-about-cm2100 = The DOS program by The Software Toolworks, from your archive
vintage-about-mcp5 = The DOS program by Marty Hirsch, from your archive
vintage-about-tiger10 = The DOS program by Christophe Théron, from your archive
vintage-about-nimzo35 = The DOS program by Chrilly Donninger, from your archive
vintage-about-zeus31 = The DOS program by Gerardo Castaño, from your archive
vintage-about-wchess105 = The DOS program by David Kittinger, from your archive
vintage-about-comet = The DOS program by Ulrich Türke, from your archive
vintage-about-kallisto2 = The DOS program by Bart Weststrate, from your archive
vintage-about-socrates95 = The DOS program by Don Dailey & Larry Kaufman, from your archive
vintage-about-fritz2 = The DOS program by Frans Morsch, from your archive
vintage-about-fritz3 = The DOS program by Frans Morsch, from your archive
vintage-about-kchess12 = Rob McDonell’s K-Chess was distributed as shareware by Ark Angles in Australia. These DOS editions play at one second per move without the optional opening book.
vintage-about-kchess15 = { vintage-about-kchess12 }
vintage-about-kchess20 = { vintage-about-kchess12 }
vintage-about-kchess22 = { vintage-about-kchess12 }
vintage-about-siberian106 = Eugene Nalimov released Siberian Chess as shareware. FemtoChess selects 60 moves in five minutes and disables random play and thinking during your turn.
vintage-about-siberian201 = { vintage-about-siberian106 }
vintage-about-siberian215 = { vintage-about-siberian106 }
vintage-about-wappler = Thomas Mally wrote Wappler for DOS in Austria. FemtoChess uses the German edition and requests a move with Escape after two seconds of emulated time.
vintage-about-chess88 = Don Berg’s Chess88 uses the arrow keys to move a cursor from the king. Delete picks up a piece and Insert places it. FemtoChess sends these keys at level one.
vintage-about-mychess = David Kittinger wrote MyChess. Roy Gillogly created the display for this IBM PC edition. FemtoChess uses the high-resolution version at skill level one.
vintage-about-power53 = PowerChess was distributed as shareware for DOS. Version 5.3 uses function keys to change sides and set the time per move. Version 6.0 puts those controls in the Play menu.
vintage-about-power60 = { vintage-about-power53 }
vintage-about-ychess108 = Roman Antonczyk released YChess for DOS as postcardware in 1995. Players could send him a postcard. The program accepts moves typed as coordinates or selected with the cursor.
vintage-about-ychess109 = { vintage-about-ychess108 }
vintage-about-ychess110 = { vintage-about-ychess108 }
vintage-about-chessfiz14 = Andreas Herrmann wrote ChessFiz in Turbo Pascal. It searches two plies without an opening book.
vintage-about-chessfiz16 = { vintage-about-chessfiz14 }
vintage-about-now100 = Mark Lefler’s DOS shareware program plays at a depth of two plies without an opening book.
vintage-about-nova100 = Thomas Starke’s Nova Chess uses the mouse for moves and menus. FemtoChess selects a search depth of two plies.
vintage-about-nova111 = { vintage-about-nova100 }
vintage-about-nova112 = { vintage-about-nova100 }
vintage-about-edchess202 = EdChess uses its opening book and averages five seconds per move. It does not think on the opponent’s time.
vintage-about-edchess230 = { vintage-about-edchess202 }
vintage-about-edchess3 = { vintage-about-edchess202 }
vintage-about-bluebush = Bluebush plays at the first of eight levels, Novice.
vintage-about-cyrus = Cyrus plays at level one with its opening books.
vintage-about-kstalker = KnightStalker is the American edition of Fritz 1, by Frans Morsch.
vintage-about-mephadv = Mephisto Advantage uses Ed Schröder’s engine and the MEPH opening book.
vintage-about-patzer = Roland Pfister’s Patzer uses its opening book and endgame tables.
vintage-about-spoc = SPOC plays at level one. Its original interface uses the arrow keys to select both squares.
vintage-about-bftc = Play against Richard Lang’s BFTC Trainer, the chess engine included with the lessons.
vintage-about-mirage174 = Mirage 17.40 plays from its own opening book at the three-minute level.
vintage-about-gandalf21 = Steen Suurballe’s Gandalf 2.1 for DOS includes a database of games.
vintage-about-diep140 = Vincent Diepeveen entered this version of Diep in the Dutch Open computer chess championship.
vintage-about-vchess = Virtua Chess by Titus, the 1995 DOS edition. The computer can play either colour.
vintage-about-phil1360 = David Broughton’s Philidor runs in blitz mode at one second per move. Thinking on the opponent’s time is off.
vintage-about-phil1420 = { vintage-about-phil1360 }
vintage-about-phil1502 = { vintage-about-phil1360 }
vintage-about-wcc87 = Softcorp Software’s World Class Chess appeared in 1987. It turns the board so the player always sits at the bottom.
vintage-about-quest31 = { vintage-about-fritz3 }
vintage-about-hiarcs71 = The DOS program by Mark Uniacke, from your archive
vintage-about-hiarcs6 = The DOS program by Mark Uniacke, from your archive
vintage-about-hiarcs3 = The DOS program by Mark Uniacke, from your archive
vintage-about-isichess25 = The DOS program by Gerd Isenberg, from your archive
vintage-about-genius1 = The DOS program by Richard Lang, from your archive
vintage-about-genius5 = The DOS program by Richard Lang, from your archive
vintage-about-genius3 = The DOS program by Richard Lang, from your archive
vintage-about-centaur3 = The DOS program by Viktor Vikhrev, from your archive
vintage-about-colossus = The DOS program by Martin Bryant, from your archive
vintage-about-hiarcs1 = The DOS program by Mark Uniacke, from your archive
vintage-about-nero53 = The DOS program by Jari Huikari, from your archive
vintage-about-chesskng = The chess program of I-Star's Chess King handheld, from your ROM
vintage-about-cc1 = Ron Nelson's program for the Fidelity Chess Challenger, the first chess computer sold, from your ROM
vintage-about-cc1x = Ron Nelson's program for the Fidelity Chess Challenger 1 (modified coordinate display), from your ROM
vintage-about-cc3 = Ron Nelson's program for the Fidelity upgraded Chess Challenger (3 levels), from your ROM
vintage-about-cc10a = Ron Nelson's first program for the Fidelity Chess Challenger “10”, from your ROM
vintage-about-cc10 = Ron Nelson's program for the Fidelity Chess Challenger “10” (model CCX, rev. B), from your ROM
vintage-about-cc10c = Ron Nelson's program for the Fidelity Chess Challenger UCC10 (10 levels), from your ROM
vintage-about-cc7a = Ron Nelson's program for the Fidelity Chess Challenger “7” (revision B), from your ROM
vintage-about-vcca = Ron Nelson's program for the Fidelity Voice Chess Challenger, its first ROM (voice left out), from your ROM
vintage-about-vcc = Ron Nelson's program for the Fidelity Voice Chess Challenger (voice left out), from your ROM
vintage-about-cc7 = Ron Nelson's program for the Fidelity Chess Challenger “7”, from your ROM
vintage-about-avcc = Ron Nelson's program for the Fidelity Advanced Voice Chess Challenger (voice left out), from your ROM
vintage-about-fscc8 = Ron Nelson's program for the Fidelity Sensory Chess Challenger “8”, the first sensory board, from your ROM
vintage-about-vsc = Ron Nelson's program for the Fidelity Voice Sensory Chess Challenger (voice left out), from your ROM
vintage-about-sc2a = Fidelity's Chess Challenger 10 C program as patched for the GDR's Schachcomputer SC 2, its first ROM, from your ROM
vintage-about-sc2 = Fidelity's Chess Challenger 10 C program as patched for the GDR's Schachcomputer SC 2 (rev. E), from your ROM
vintage-about-regence = Richard Lang's Cyrus for France Double R's La Régence, from your ROM
vintage-about-chessmsta = Rüdiger Worbs and Dieter Schultze's program for the GDR's Chess-Master, on its first model (2.46 MHz), from your ROM
vintage-about-chessmst = Rüdiger Worbs and Dieter Schultze's program for the GDR's Chess-Master, from your ROM
vintage-about-chessmstdm = Rüdiger Worbs and Dieter Schultze's program for the GDR's Chess-Master Diamond, from your ROM
vintage-about-lc80e = SC-80 on the export version of the LC 80 training computer
vintage-about-poly880s = SC 1 chess program for the Poly-Computer 880
vintage-about-slc1a = SC 1 v2, the alternative program for the SLC 1 kit
vintage-about-slc1 = Dieter Scheuschner's Schach- und Lerncomputer SLC 1 kit, its program the Sensory Chess Challenger 8's, from your ROM
vintage-about-ch2001 = Richard Lang's Cyrus for the Newcrest (CXG) Chess 2001, from your ROM
vintage-about-savant = David Kittinger's MyChess for the Novag Savant, from your ROM
vintage-about-savant2 = David Kittinger's MyChess for the Novag Savant II, with its bigger opening book, from your ROM
vintage-about-robotadv = David Kittinger's MyChess for the Novag Chess Robot Adversary, its moves made by its robot arm, from your ROM
vintage-about-avrmax = H.G. Muller's micro-Max on Elektor's AVR-Max Chess Computer, from your ROM
vintage-about-avrmaxg = H.G. Muller's micro-Max on Elektor's AVR-Max-Schachzwerg (German), from your ROM
vintage-about-atm18mcc = H.G. Muller's micro-Max on Elektor's ATM18 Mini Chess Computer, from your ROM
vintage-about-cc2schach = H.G. Muller's micro-Max on Elektor's CC2-Schachzwerg (German), from your ROM
vintage-about-smchess = Mark Taylor's program for the SciSys Mini Chess, from your ROM
vintage-about-tschess = Mark Taylor's program for the SciSys Travel Sensor Chess, from your ROM
vintage-about-strong = Julio Kaplan and Craig Barnes's program for the SciSys Sensor Chess (Strong Play), from your ROM
vintage-about-csss = Julio Kaplan and Craig Barnes's program for the SciSys Sensor Chess (Classical Style Super Strong), from your ROM
vintage-about-hmss = Julio Kaplan and Craig Barnes's program for the SciSys Sensor Chess (Hyper Modern Super Strong), from your ROM
vintage-about-fscc6 = Ron Nelson's program for the Fidelity Sensory Chess Challenger 6, from your ROM
vintage-about-cac = Ron Nelson's program for the Fidelity Mini Sensory II (Challenger Advanced Chess), from your ROM
vintage-about-compan3 = Julio Kaplan and Craig Barnes's program for the SciSys Kasparov Companion III, from your ROM
vintage-about-tmate = Julio Kaplan and Craig Barnes's program for the Saitek Kasparov Team-Mate, from your ROM
vintage-about-scpchess = Mark Taylor for the CXG Sensor Computachess, from your ROM
vintage-about-scpchessa = Mark Taylor for the CXG Sensor Computachess, from your ROM
vintage-about-ch3008 = Kaare Danielsen for the CXG Chess 3008, from your ROM
vintage-about-master = Richard Lang for the Chess King Master, from your ROM
vintage-about-excal = Thomas Nitsche and Elmar Henne for the Mephisto Excalibur, from your ROM
vintage-about-excaltm = Thomas Nitsche and Elmar Henne for the Mephisto Excalibur WCCC, from your ROM
vintage-about-boris25 = Applied Concepts GGM Boris 2.5, from your ROM
vintage-about-morphy = Applied Concepts GGM Morphy, from your ROM
vintage-about-sandy = Applied Concepts GGM Sandy, from your ROM
vintage-about-steinitz = Applied Concepts GGM Steinitz, from your ROM
vintage-about-chess = BREA Intellect-02 (3 levels), from your ROM
vintage-about-chess2 = BREA Intellect-02 (4 levels), from your ROM
vintage-about-kblitz = Saitek Kasparov Blitz, from your ROM
vintage-about-kblitza = Saitek Kasparov Blitz (early), from your ROM
vintage-about-kblitzx = Saitek Kasparov Blitz X, from your ROM
vintage-about-kblitzxa = Saitek Kasparov Blitz X (early), from your ROM
vintage-about-prisma = Saitek Kasparov Prisma, from your ROM
vintage-about-gk2000a = Saitek Kasparov GK 2000, from your ROM
vintage-about-gk2100 = Saitek Kasparov GK 2100, from your ROM
vintage-about-gk2000 = Saitek Kasparov GK 2000, from your ROM
vintage-about-centurion = Saitek Kasparov Centurion, from your ROM
vintage-about-cougar = Saitek Kasparov Cougar, from your ROM
vintage-about-tatraina = Saitek Turbo Advanced Trainer, from your ROM
vintage-about-tatrain = Saitek Turbo Advanced Trainer, from your ROM
vintage-about-chessac = Saitek Kasparov Chess Academy, from your ROM
vintage-about-schachak = Mephisto Schachakademie, from your ROM
vintage-about-mm6 = Mephisto MM VI, from your ROM
vintage-about-sapphire = Novag Sapphire, from your ROM
vintage-about-sapphire2 = Novag Sapphire II, from your ROM
vintage-about-diamond = Novag Diamond, from your ROM
vintage-about-diamond2 = Novag Diamond II, from your ROM
vintage-about-zircon2 = Novag Zircon II, from your ROM
vintage-about-emerclp = Novag Emerald Classic Plus, from your ROM
vintage-about-obsidian = Novag Obsidian, from your ROM
vintage-about-ivanto = Excalibur Ivan the Terrible, from your ROM
vintage-about-ivant = Excalibur Ivan the Terrible, from your ROM
vintage-about-igor = Excalibur Igor, from your ROM
vintage-about-egrandmas = Excalibur Grandmaster, from your ROM
vintage-about-slegend = CXG Sphinx Legend, from your ROM
vintage-about-kchala = Krypton Challenge, from your ROM
vintage-about-kchal = Krypton Challenge, from your ROM
vintage-about-regency = Krypton Regency, from your ROM
vintage-about-cpchess2 = CXG Computachess II, from your ROM
vintage-about-pchess = CXG Pocketchess, from your ROM
vintage-about-electrio = SciSys Electronic Trio, from your ROM
vintage-about-mk12 = SciSys Kasparov Mk 12, from your ROM
vintage-about-pmicrodx = Chess King Pocket Micro De-Luxe, from your ROM
vintage-about-sdiamond = Novag Star Diamond, from your ROM
vintage-about-ssapphire = Novag Star Sapphire, from your ROM
vintage-about-fcc20 = Tasc The Final ChessCard 2.0 (G65SC02, 5 MHz), from your ROM
vintage-about-fcc36 = Tasc The Final ChessCard 3.6 (G65SC02, 5 MHz), from your ROM
vintage-about-fcc10 = Tasc The Final ChessCard 1.0 (G65SC02, 5 MHz), from your ROM
vintage-about-fcc15 = Tasc The Final ChessCard 1.5 (G65SC02, 5 MHz), from your ROM
vintage-about-sjunior = CXG Sphinx Junior, from your ROM
vintage-about-sroyal = CXG Sphinx Royal, from your ROM
vintage-about-granada = CXG Sphinx Granada, from your ROM
vintage-about-supra = CXG Sphinx Supra, from your ROM
vintage-about-osa_maestroa = Saitek Maestro A1 (Galileo, OSA), from your ROM
vintage-about-osa_maestro = Saitek Maestro D1 (Galileo, OSA), from your ROM
vintage-about-osa_maestroa2 = Saitek Maestro A2 (Galileo, OSA), from your ROM
vintage-about-osa_maestrob1 = Saitek Maestro B1 (Galileo, OSA), from your ROM
vintage-about-osa_maestrob2 = Saitek Maestro B2 (Galileo, OSA), from your ROM
vintage-about-osa_maestrob3 = Saitek Maestro B3 (Galileo, OSA), from your ROM
vintage-about-osa_maestroc1 = Saitek Maestro C1 (Galileo, OSA), from your ROM
vintage-about-osa_maestroc2 = Saitek Maestro C2 (Galileo, OSA), from your ROM
vintage-about-osa_maestroc3 = Saitek Maestro C3 (Galileo, OSA), from your ROM
vintage-about-osa_maestrod2 = Saitek Maestro D2 (Galileo, OSA), from your ROM
vintage-about-osa_maestrodp = Saitek Maestro D+ (Galileo, OSA), from your ROM
vintage-about-osa_maestrodpp = Saitek Maestro D++ (Galileo, OSA), from your ROM
vintage-about-osa_analystb = Saitek Analyst B (Renaissance, OSA), from your ROM
vintage-about-osa_analystc1 = Saitek Analyst C1 (Galileo, OSA), from your ROM
vintage-about-osa_analystc2 = Saitek Analyst C2 (Galileo, OSA), from your ROM
vintage-about-osa_analystc3 = Saitek Analyst C3 (Galileo, OSA), from your ROM
vintage-about-osa_analystd1 = Saitek Analyst D1 (Galileo, OSA), from your ROM
vintage-about-osa_analyst = Saitek Analyst D2 (Galileo, OSA), from your ROM
vintage-about-osa_analystdp = Saitek Analyst D+ (Galileo, OSA), from your ROM
vintage-about-osa_analystdpp = Saitek Analyst D++ (Galileo, OSA), from your ROM
vintage-about-osa_bforce = Saitek Brute Force (Galileo, OSA), from your ROM
vintage-about-osa_sparc = Saitek Kasparov SPARC 518 (Galileo, OSA), from your ROM
vintage-about-osa_sparc512a = Saitek Kasparov SPARC 512A (Galileo, OSA), from your ROM
vintage-about-risc2500 = Saitek RISC 2500 1.04 (ARM2), from your ROM
vintage-about-risc2500a = Saitek RISC 2500 1.03 (ARM2), from your ROM
vintage-about-montreux = Mephisto Montreux (ARM2), from your ROM
vintage-about-chessm31 = Tasc ChessMachine DR (ARM2), The King 2.2, from your floppy disk
vintage-about-tascr30 = Tasc R30 King 2.50 (ARM60), from your ROM
vintage-about-tascr30a = Tasc R30 King 2.20 (ARM60), from your ROM
vintage-about-tascr30b = Tasc R30 King 2.23 (ARM60), from your ROM
vintage-about-tascr30g = Tasc R30 Gideon (ARM60), from your ROM
vintage-about-tascr40 = Tasc R40 King 2.50 (ARM60, 40 MHz), from your ROM
vintage-about-tascr40a = Tasc R40 King 2.20 (ARM60, 40 MHz), from your ROM
vintage-about-tascr40b = Tasc R40 King 2.23 (ARM60, 40 MHz), from your ROM
vintage-about-tascr40g = Tasc R40 Gideon (ARM60, 40 MHz), from your ROM
vintage-about-mrisc = Mephisto RISC 1.2 (ARM2), from your ROM
vintage-about-mrisca = Mephisto RISC 1.0 (ARM2), from your ROM
vintage-about-mrisc2 = Mephisto RISC II (ARM2), from your ROM
vintage-about-turochamp = Turing and Champernowne's paper machine: for beginners

## The time zones' cities, by their IANA names (Europe/Paris: city-europe-paris).
## A language may use its own names for them: Munich, München; Vienna, Vienne, Wien.

city-europe-amsterdam = Amsterdam
city-europe-andorra = Andorra
city-europe-athens = Athens
city-atlantic-azores = Azores
city-europe-belgrade = Belgrade
city-europe-berlin = Berlin
city-europe-bratislava = Bratislava
city-europe-brussels = Brussels
city-europe-bucharest = Bucharest
city-europe-budapest = Budapest
city-atlantic-canary = Canary Islands
city-europe-chisinau = Chişinău
city-europe-copenhagen = Copenhagen
city-europe-dublin = Dublin
city-europe-gibraltar = Gibraltar
city-europe-helsinki = Helsinki
city-europe-istanbul = Istanbul
city-europe-kaliningrad = Kaliningrad
city-europe-kyiv = Kyiv
city-europe-lisbon = Lisbon
city-europe-ljubljana = Ljubljana
city-europe-london = London
city-europe-luxembourg = Luxembourg
city-europe-madrid = Madrid
city-europe-malta = Malta
city-europe-minsk = Minsk
city-europe-monaco = Monaco
city-europe-moscow = Moscow
city-asia-nicosia = Nicosia
city-europe-oslo = Oslo
city-europe-paris = Paris
city-europe-podgorica = Podgorica
city-europe-prague = Prague
city-atlantic-reykjavik = Reykjavik
city-europe-riga = Riga
city-europe-rome = Rome
city-europe-samara = Samara
city-europe-sarajevo = Sarajevo
city-europe-skopje = Skopje
city-europe-sofia = Sofia
city-europe-stockholm = Stockholm
city-europe-tallinn = Tallinn
city-europe-tirane = Tirana
city-europe-vienna = Vienna
city-europe-vilnius = Vilnius
city-europe-warsaw = Warsaw
city-europe-zagreb = Zagreb
city-europe-zurich = Zurich
city-america-anchorage = Anchorage
city-america-asuncion = Asunción
city-america-bogota = Bogotá
city-america-argentina-buenos-aires = Buenos Aires
city-america-cancun = Cancún
city-america-caracas = Caracas
city-america-chicago = Chicago
city-america-costa-rica = Costa Rica
city-america-denver = Denver
city-america-edmonton = Edmonton
city-america-guatemala = Guatemala
city-america-guayaquil = Guayaquil
city-america-halifax = Halifax
city-america-havana = Havana
city-america-jamaica = Jamaica
city-america-la-paz = La Paz
city-america-lima = Lima
city-america-los-angeles = Los Angeles
city-america-mexico-city = Mexico City
city-america-montevideo = Montevideo
city-america-new-york = New York
city-america-panama = Panama
city-america-phoenix = Phoenix
city-america-puerto-rico = Puerto Rico
city-america-regina = Regina
city-america-santiago = Santiago
city-america-santo-domingo = Santo Domingo
city-america-sao-paulo = São Paulo
city-america-st-johns = St. John's
city-america-tijuana = Tijuana
city-america-toronto = Toronto
city-america-vancouver = Vancouver
city-america-winnipeg = Winnipeg
city-asia-almaty = Almaty
city-asia-amman = Amman
city-asia-baghdad = Baghdad
city-asia-baku = Baku
city-asia-bangkok = Bangkok
city-asia-beirut = Beirut
city-asia-colombo = Colombo
city-asia-dhaka = Dhaka
city-asia-dubai = Dubai
city-asia-ho-chi-minh = Ho Chi Minh City
city-asia-hong-kong = Hong Kong
city-asia-jakarta = Jakarta
city-asia-jerusalem = Jerusalem
city-asia-kabul = Kabul
city-asia-karachi = Karachi
city-asia-kathmandu = Kathmandu
city-asia-kolkata = Kolkata
city-asia-kuala-lumpur = Kuala Lumpur
city-asia-manila = Manila
city-asia-novosibirsk = Novosibirsk
city-asia-qatar = Qatar
city-asia-riyadh = Riyadh
city-asia-seoul = Seoul
city-asia-shanghai = Shanghai
city-asia-singapore = Singapore
city-asia-taipei = Taipei
city-asia-tashkent = Tashkent
city-asia-tbilisi = Tbilisi
city-asia-tehran = Tehran
city-asia-tokyo = Tokyo
city-asia-ulaanbaatar = Ulaanbaatar
city-asia-vladivostok = Vladivostok
city-asia-yangon = Yangon
city-asia-yekaterinburg = Yekaterinburg
city-asia-yerevan = Yerevan
city-africa-abidjan = Abidjan
city-africa-accra = Accra
city-australia-adelaide = Adelaide
city-africa-algiers = Algiers
city-pacific-auckland = Auckland
city-australia-brisbane = Brisbane
city-africa-cairo = Cairo
city-africa-casablanca = Casablanca
city-africa-dakar = Dakar
city-australia-darwin = Darwin
city-pacific-fiji = Fiji
city-australia-hobart = Hobart
city-pacific-honolulu = Honolulu
city-africa-johannesburg = Johannesburg
city-africa-lagos = Lagos
city-indian-mauritius = Mauritius
city-australia-melbourne = Melbourne
city-africa-nairobi = Nairobi
city-pacific-noumea = Nouméa
city-australia-perth = Perth
city-indian-reunion = Réunion
city-australia-sydney = Sydney
city-pacific-tahiti = Tahiti
city-africa-tunis = Tunis
city-etc-utc = UTC

palette-green = Green
palette-slate = Slate
palette-walnut = Walnut

local-player = Local player
player-locked = Finish the activity first
temporary-guest = No games saved
player-active = Active
player-loading = Loading…

share-title = Send to Lichess
share-ask = Ask after the game
share-always = Always
broadcast-sign-in = Allow broadcasting
broadcast-scope = Sign in again and allow editing Lichess studies?
broadcast-live = Lichess broadcast
broadcast-warning = Anyone with the link can see names and moves.
broadcast-start = Go live
broadcast-stop = Stop broadcasting
share-includes = Includes names and tutor notes
share-enable = Send future games automatically?
share-warning = Anyone with the link can read the names and tutor notes.
share-confirm = Send this game?
share-send = Send
share-sending = Sending…
share-sent = Game sent
share-invalid = Choose a finished local game.
share-unavailable = The game could not be read.
share-not-saved = The sharing setting could not be saved.
share-moves = { $n } moves
vintage-about-cmking05o = ChessMachine DR The King 0.5 (June) (ARM), from your ROM
vintage-about-cmking05 = ChessMachine DR The King 0.5 (ARM), from your ROM
vintage-about-cmking10 = ChessMachine DR The King 1.0 (ARM), from your ROM
vintage-about-cmking20 = ChessMachine DR The King 2.0 (ARM), from your ROM
vintage-about-cmking220 = ChessMachine DR The King 2.20 (ARM), from your ROM
vintage-about-cmking254 = ChessMachine DR The King 2.54 (ARM), from your ROM
vintage-about-cmtking220 = ChessMachine DR The King 2.20 Tasc R30 (ARM), from your ROM
vintage-about-cmtking223 = ChessMachine DR The King 2.23 Tasc R30 (ARM), from your ROM
vintage-about-cmtking250 = ChessMachine DR The King 2.50 Tasc R30 (ARM), from your ROM
vintage-about-cmsrisc103 = ChessMachine DR The King 1.99 Saitek RISC 2500 1.03 (ARM), from your ROM
vintage-about-cmsrisc104 = ChessMachine DR The King 1.99 Saitek RISC 2500 1.04 (ARM), from your ROM
vintage-about-cmmontreux = ChessMachine DR The King 2.1 Mephisto Montreux (ARM), from your ROM
vintage-about-cmmrisc0 = ChessMachine DR Rebel 0.20 Mephisto RISC 1.0 (ARM), from your ROM
vintage-about-cmmrisc1 = ChessMachine DR Rebel 0.21 Mephisto RISC 1.2 (ARM), from your ROM
vintage-about-cmmrisc2 = ChessMachine DR Rebel 2.31 Mephisto RISC II (ARM), from your ROM
vintage-about-cmgideon17 = ChessMachine DR Gideon 1.7 (ARM), from your ROM
vintage-about-cmgideon21 = ChessMachine DR Gideon 2.1 (ARM), from your ROM
vintage-about-cmgide21n = ChessMachine DR Gideon 2.1+ (1 MiB) (ARM), from your ROM
vintage-about-cmgideon30 = ChessMachine DR Gideon 3.0 (ARM), from your ROM
vintage-about-cmgideon31 = ChessMachine DR Gideon 3.1 Madrid (ARM), from your ROM
vintage-about-c7010 = Videopac C7010 Chess Module (Z80), from your ROM
vintage-about-vicsarg2 = VIC-20 Sargon II (6502), from your ROM
vintage-about-a8chess = Atari 800 Chess (6502), from your ROM
vintage-about-a8comp = Atari 800 Computer Chess (6502), from your ROM
vintage-about-schach = Channel F Schach (F8), from your ROM
vintage-about-zx1k = ZX81 1K ZX Chess (Z80), from your ROM
vintage-about-zx1ks = ZX81 1K ZX Chess (Sinclair) (Z80), from your ROM
vintage-about-supchesss = ZX81 Super Chess (Softsync) (Z80), from your ROM
vintage-about-supchess = ZX81 Super Chess (Z80), from your ROM
vintage-about-aqchess = Aquarius Chess (Z80), from your ROM
vintage-about-zxchess1 = ZX81 ZX Chess I (Z80), from your ROM
vintage-about-zxchess2i = ZX81 ZX Chess II (I.P.S.) (Z80), from your ROM
vintage-about-zxchess2im = ZX81 ZX Chess II (Improved) (Z80), from your ROM
vintage-about-zxchess2 = ZX81 ZX Chess II (Z80), from your ROM
vintage-about-zxchess = ZX81 Chess (Z80), from your ROM
vintage-about-zxchessmg = ZX81 Chess (Mikro-Gen) (Z80), from your ROM
vintage-about-zxchessmgo = ZX81 Chess (Orange) (Z80), from your ROM
vintage-about-zxchesstx = ZX81 Chess (Timex) (Z80), from your ROM
vintage-about-zxchessty = ZX81 Chess (Typed) (Z80), from your ROM
vintage-about-spechess = ZX Spectrum Chess (Z80), from your ROM
vintage-about-m5chess = Sord M5 Masterchess (Z80), from your ROM
vintage-about-msxchess = MSX Computer Chess (Z80), from your ROM
vintage-about-segachss = Master System Sega Chess (Z80), from your ROM
vintage-about-comchess = Atari 2600 Computer Chess (prototype) (6502), from your ROM
vintage-about-videochs = Atari 2600 Video Chess (6502), from your ROM
vintage-about-videochse = Atari 2600 Video Chess (PAL) (6502), from your ROM
vintage-about-videochse1 = Atari 2600 Video Chess (PAL, set 2) (6502), from your ROM
