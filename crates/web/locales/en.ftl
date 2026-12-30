### FemtoChess Web's texts in English, the reference, one line each. `node tools/web/locales.mjs` makes the
### page's modules from them, with those it takes from the device's own texts (crates/i18n).

## Words used on many views
previous-move = Previous move
next-move = Next move
toggle-favourite = Toggle favourite
test-voice = Test voice
starting-position = Starting position
chessboard = Chessboard
empty-square = Empty square

back = Back
next = Next
edit = Edit
delete = Delete
save = Save
save-a-copy = Save a copy
search = Search
select = Select
import = Import
download = Download
preview = Preview
unavailable = Unavailable
this-browser = This browser
on-device = On device
changes-saved = Changes saved
try-again = Try again
invalid-request = Invalid file or request
wins-draws-losses = Wins / draws / losses
evaluation-for-white = Evaluation for White
opening = Opening
position = Position
side = Side
player = Player
game-over = Game over
invalid-position = Invalid position
board-busy = Wait until the board is idle
occupancy-only = Occupancy only. Check each piece and colour.
physical-board = Physical board
board-disconnected = Board disconnected
keyboard-use = Play by keyboard
keyboard-confirm = Enter moves here and ignore moves on the physical board?
keyboard-active = Keyboard input
keyboard-notation = Your move · Nf3 or g1f3
keyboard-play = Play move
keyboard-return = Return to board
keyboard-handover = The board must match the game. Return control to the board?
keyboard-mismatch = Match the pieces to the screen and try again.
keyboard-illegal = Illegal move. Use SAN or coordinates.
calibrate-certabo = Certabo is learning the pieces. Set up the starting position. If you have spare queens, place them on d3 and d6.
show-solution = Show solution
no-games = No games
random = Random

## Navigation
confirm-on-device = Confirm on the device
local-engine = Local engine
use-engine = Use
refresh-connections = Refresh connections

games = Games
analyse = Analyse
train = Train
vintage = Vintage
duel = Vintage tournament
duel-guest = Only thinking time counts. Guest progress is lost when you leave.
duel-points = Points
duel-openings = Enter up to three openings, one per line in English algebraic notation. Leave blank to play from the diagram. Each opening is played twice with colours reversed. Compare moves uses the first line.
duel-clock = Only thinking time counts. Leaving pauses the match. Progress stays in this browser for this player.
duel-flag = Time forfeit
duel-resigns = Resignation
duel-limit = Draw at the move limit
vintage-failure = A vintage engine could not calculate a legal reply. No point was awarded.
duel-discard = Discard the tournament and its saved games?
duel-changed = Another tab changed this tournament. Open it again.
results = Results

## Pairing and the connection

connect = Connect
enter-pin = Enter the PIN shown in Settings › FemtoChess Web.
connected = Connected
access-ended = The board no longer knows this browser. Pair it again.
reader-title = Read-only API keys
reader-warning = Use a trusted local network. HTTP is unencrypted. Each key works until you revoke it or turn off FemtoChess Web.
reader-library = Saved games (PGN)
reader-progress = Player progress
reader-catalogue = Vintage catalogue
reader-grant = Create key
reader-revoke = Revoke key
reader-secret = Copy this key into your client. It is shown only once.
wrong-pin = Wrong or expired PIN
board-unreachable = The board does not answer
request-refused = The board cannot do this now
no-answer = The board is busy. Try again.
page-outdated = This page does not match the board. Reload it.
online-game = Not during an online game
phone-in-use = A phone app is using the board
interrupted-game = An interrupted game waits for your answer on the device
game-changed = The game has changed in the meantime. Try again.
game-paused = Resume the game first
game-in-progress = Finish the game first
not-on-this-device = This device cannot do this
choice-gone = This choice is no longer offered. Open this page again.
missing-part = An engine, voice or book is not on the card
transfer-interrupted = The transfer was interrupted
no-card = There is no card in the device
card-failed = The card cannot be read or written

## The live game

live-game = Live game
phase-waiting = Set up the pieces
phase-turn = Your move
phase-thinking = Thinking…
phase-move = Play this move
pause = Pause
resume = Resume
take-back = Take back
move-now = Move now
switch-sides = Switch sides
flip = Flip
clock = Clock
scoresheet = Scoresheet
spectator-link = Spectator link
invite-player = Invite a player
invite-colour = Guest’s colour
invite-scope = Anyone with the link can play this colour on the local network until the invitation ends. Share it privately.
invite-link = Player link
invite-wait = Waiting for the board
invite-stop = End invitation
invite-confirm = End this game and revoke the player link?
invite-ended = This invitation has ended.
broadcast-warning = Anyone with the link can see names and moves. Stopping leaves the published game on Lichess.
broadcast-delay = Delay (seconds)
broadcast-scope = Allow editing studies on Lichess
broadcast-request = Request broadcast
broadcast-starting = Creating broadcast…
broadcast-failed = Broadcast failed. Check the device.
invalid-broadcast = Use 3 to 80 characters per name and a delay of 0 to 3600 seconds.
club = Club dashboard
club-table = Board
club-project = Project / OBS
club-add = Add a link
club-info = Read-only. Add one spectator link per board. Press Esc or tap the projection to return.
club-invalid = Enter a local spectator link.
club-duplicate = This board is already listed.
club-limit = Remove a board before adding another.
replay = Replay
replace-game = Replace the current game?

## A new game

opponent = Opponent
level = Level
module = Module
auto = Auto
time-control = Time control
tutor = Tutor
mistakes = Mistakes
book = Book
book-choice = Book move
book-weighted = Weighted draw
book-highest = Highest weight
book-minimum = Minimum share
book-moves = Last book move (White and Black)
book-unlimited = No limit
book-scope = Maia and vintage machines use their own openings. If no move qualifies, the engine searches.
off = Off
start = Start
duplicate = Duplicate
save-on-device = Save on device
profiles = Profiles
name-already-used = Name already used
invalid-profile-name = Invalid profile name
profiles-changed = The profiles have changed. Open New game again.
too-many-profiles = The device cannot keep any more profiles

## The library of games

collection = Collection
tags = Tags
event = Event
date = Date
place = Site
round = Round
main-line = Main line
files = Files
file-not-found = This file is no longer on the card
file-too-large = This file is empty or too large
file-exists = The card already has a file of this name
invalid-file-name = The card cannot take this file name
invalid-games = A game of this file cannot be read
choose-a-file = Choose a file or paste a game

## Lichess

destination = Destination
lichess-link = Public game, study or chapter link
lichess-link-invalid = Invalid Lichess link
lichess-private = Private or unavailable on Lichess
lichess-too-long = Lichess import limit exceeded
lichess-busy = Lichess is busy. Wait before trying again.
lichess-unreachable = Cannot reach Lichess
no-moves = No moves
games-only = Games only
not-a-repertoire = Cannot use as repertoire. Try Games.
chapter = Chapter

## A replayed game and its analysis

end = End
play-from-here = Play from here
move-time = Move time
guess-move = Guess the next move
guess-notation = Move · Nf3 or g1f3
guess-other = A legal move. The player chose another.
guess-illegal = Illegal move in this position.
guess-piece = Hand and Brain · Name the piece
mark-diagram = Annotate and share
lesson-title = Shared diagram
lesson-share = Share diagram
lesson-stop = Stop sharing
lesson-audience = Everyone with the spectator link can see this position and its marks for two minutes. Share again to update it.
lesson-shared = Diagram shared.
lesson-stopped = Diagram removed.
mark-example = Square or arrow · e4 or e2e4
mark-toggle = Add or remove
analyse-game = Analyse game
cancel-analysis = Cancel analysis
resume-analysis = Resume analysis
analysis-stopped = Analysis stopped
analysis-complete = Analysis complete
analysing = Analysing…
turning-points = Turning points
alternative = Alternative
analysis-too-long = Analysis limited to 512 half-moves
no-analysis-engine = The analysis engine is not on the card
analysis-ended = The board has ended this analysis
invalid-moves = These moves cannot be replayed
add-to-training = Add to training

## The position editor

setup = Setup
live = Live
copy-fen = Copy FEN
fen-copied = FEN copied
copy-fen-by-hand = Copy the selected FEN.
import-fen-first = Import the FEN first.
finish-editing = Select Play to finish editing.
clear-board = Clear board
photo-import = Import a diagram
photo-local = PNG or JPEG up to 12 MiB. The photo stays in this browser.
photo-invalid = Choose a readable PNG or JPEG image.
photo-size = Use an image at least 96 pixels wide and high, up to 24 megapixels.
photo-frame = Use the whole board or mark the four corners clockwise from the top left
photo-corners = Check the corners and their order.
photo-reset = Reset corners
photo-check = Confirm square
photo-review = Check every piece and orientation. Set the side to move and castling rights in the editor.
photo-edit = Open editor
en-passant = En passant
guide-placement = Guide placement
pause-to-set-up = Pause the game to set up the board?
board-matches = Board matches
explore-variations = Explore variations
save-as-puzzle = Save as puzzle
analyse-on-device = Analyse on device

## Variations

pause-to-explore = Pause the game to explore variations?
return-to-game = Return to game
arrows = Arrows
clear-arrows = Clear arrows
no-analysis-available = No analysis available
variation-limit-reached = Variation limit reached
compare-moves = Compare moves
compare-engines = Compare engines
engine-sharing = Pick additional paired computers to receive this position and its moves. They search in turn.
engine-pair = Pair another computer in the device settings to compare engines.
engine-arrow = Show this line on the board
engine-queued = Queued
maia-elo = Maia Elo
played-games = Played games
all-ratings = All ratings
same-elo-band = Same Elo band
move = Move
played = Played
outside-the-selection = Outside the selection

## The player's own openings

my-games = My games
personal-opening-explorer = Personal opening explorer
opening-tree = Opening tree
first-departure = First departure
small-sample = Small sample
top-eight-moves = Top eight moves
index-limit-reached = Index limit reached
skipped = Skipped
leave-exploration = Leave exploration and resume the game?
search-by-player = Search by player

## The repertoire editor

new-repertoire = New repertoire
edit-repertoire = Edit repertoire
add-a-branch = Play a move to add a branch
make-main-line = Make main line
missing-replies = Missing replies
comment = Comment
discard-changes = Discard changes?
update-repertoire = Update this repertoire?
delete-moves = Delete this move and its continuations?
start-on-board = Start training on the board?
follow-the-board = Follow the board display
repertoire-changed = Could not update. Reload or save a copy.
unsupported-start = Unsupported starting position
repertoire-too-long = Repertoire limit exceeded
invalid-comment = Invalid comment
play-a-move-first = Play a move first
duplicate-variation = Duplicate variation

## Training

new-player = New player
to-review = To review
solved = Solved
correct = Correct
repeat-missed = Repeat missed
training-empty = Import a game with tutor notes or add turning points from a replay.
no-exercises = No exercises
exercise-limit-reached = Exercise limit reached
player-limit-reached = Player limit reached
could-not-save-progress = Could not save progress
on-screen = On screen
check-move = Check move
play-then-check = Play your move, then check it.
reply = Reply
restore-board = Restore the board before resuming play.

## Puzzles

puzzles = Puzzles
puzzle-collections = Puzzle collections
my-puzzles = My puzzles
teacher-import = Load Novag Chess Teacher ROM
teacher-not-found = The selected file does not contain the Chess Teacher ROM.
teacher-invalid = Cannot read the Chess Teacher exercises.
new-puzzle = New puzzle
goal = Goal
find-the-move = Find the move
win = Win
defend = Defend
endgames = Endgames
solution = Solution
solution-help = Enter both sides, ending on your move. Up to 21 half-moves.
invalid-solution = Invalid solution
already-in-collection = Already in collection
delete-puzzle = Delete puzzle?
start-session = Start session
resume-session = Resume session
replace-session = Replace the saved session?
discard = Discard
discard-session = Discard session?
session-length = Session length
scheduled-start = Scheduled start
schedule = Schedule
choose-future-time = Choose a future time

## Results

rated-games = Rated games
rating = Rating
provisional = Provisional
failed = Failed
streak = Streak
unknown-date = Unknown date
assistance = Assistance
assisted = Assisted
unassisted = Unassisted
unknown = Unknown
engine = Engine
unfinished = Unfinished
errors-per-game = Marked errors per game
annotated-games = Annotated games

## The vintage collection
loading-programs = Loading chess computers…
processor = Processor
rom-builtin = Built in
rom-complete = Complete ROM set
rom-incomplete = Incomplete or damaged ROM set
rom-missing = Missing ROM set

installed = Installed
verify-item = Verify
item-unchecked = Unchecked
item-verified = Verified
item-repair = Repair included in the proposed update
item-unreadable = Could not read the file
favourites = Favourites
share-cid = Share this CID and path with gateway.pinata.cloud?
rom-link-help = For CID verification or WebTorrent, use the HTTPS installer and import its ROM ZIP here.
rom-link-invalid = Enter an HTTPS link or an IPFS address
rom-direct = Import from link on the device
rom-direct-confirm = Download this HTTPS archive to the SD card and install all complete sets? Existing sets are kept.
download-failed = This file could not be downloaded

## Settings and updates

sound = Sound
speech-phone = On this phone
speech-enable = Announce moves
speech-loading = Loading voice…
speech-card = Use the voice from the SD card
speech-index = The voice index is incomplete or invalid. Check the voice pack on the SD card.
speech-card-failed = This browser could not play the SD voice. Clear the SD option to use a local voice.
speech-volume = Volume
speech-preview = Play a sample
speech-handover = Speak moves on this phone only
speech-local = Speech stays in this tab. After the sample, keep the page visible. Board cues stay on and move speech returns to the board within five seconds of losing the connection.
speech-handover-failed = Could not transfer move speech. The board keeps its voice.
speech-unavailable = No local English voice. Use the board speaker.
speech-failed = Playback failed. Enable announcements again or use the board speaker.
say-short = castles short
say-long = castles long
say-takes = takes
say-mate = checkmate
say-check = check
essential = Essential
diagnostics = Diagnostics
open-on-device = Open on device
confirm-restart = Confirm the restart on the device.
update-refused = Check the current selection and try again.

## Backup

backup = Backup
backup-contents = Games, repertoires, profiles, tags and header edits.
include-in-zip = Include in ZIP
device-settings-and-progress = Device settings and progress
personal-roms = Personal ROMs
optional-files = Select optional files while the board is idle.
zip-is-private = Keep this unencrypted ZIP private. Use a trusted network.
download-zip = Download ZIP
restore = Restore
restored = Restored
not-restored = Not restored
new-files = New files
identical = Identical
conflicts = Conflicts
contents = Contents
restore-keeps = Existing files and browser edits are kept.
invalid-backup = This ZIP is not a FemtoChess backup
invalid-record = These settings or results cannot be read
invalid-rom = These chips are not those of this ROM

player-locked = Finish the activity first
temporary-guest = No games saved
player-active = Active
player-loading = Loading…
local-players = Local players
rename-player = Rename
select-player = Select a player on the device or here.
guest-temporary = Guest games and progress are not saved.
player-changed = The active player has changed. Try again.
invalid-player-name = Choose a different name of up to 32 characters.
visitor-no-library = A temporary guest has no saved library.
player-failed = Could not load or save the player.
