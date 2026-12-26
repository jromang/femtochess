# Application and display

The application itself is one crate for the boards and the simulator, `crates/app`: the e-board's
events and the screen's touches given to the game's session, the engines and their books, the
endgame tables, the voices and sounds, the preferences, the games saved and the game in progress
kept, Lichess, Ethernet, Wi-Fi and the computers of the network. It knows the hardware only through the
traits of `crates/platform`, and does without what a board declares it lacks (no e-board link:
the board is lost; no network: no Lichess); the screens grey what needs it, saying why, and the
preferences that need it (the computer of the network, the strong opponent it plays) are kept as
they are, for another device or for when it comes back (Wi-Fi up late starts its services). The
simulator is one more board: its own parts are the PC's (folders for the SD card, the NVS and the
secrets, the sound card, BlueZ, serial ports and the emulated e-board, the windows), its command
line and its scripted runs.

`App` wires components together, each with its state and its rules: the engines in memory and which
may be there together (`EngineRoster`), what the game waits for from them (`Answers`), the tutor's
jobs (`tutor::Runner`), a browser's trial (`Explorer`), the e-board's link and its lights
(`BoardIo`), the phone's (`Phone`), the loudspeaker and its voice (`Sound`), the player's files and
the store (`Records`), the two clocks (`Clocks`), the network's services (`Services`), the updates
(`UpdateFlow`), FemtoChess Web (`Companion`). What the device is doing is one value (`Activity`),
which says what may start; `start.rs` builds them all, a stage at a time. A request to an engine
says whose it is (`RequestId`), so that its answer goes to the session, the tutor or the browser's
trial. No tick waits for a big engine to be built: its requests wait for it on its thread. What the
application still waits for is an engine that goes, whose memory the next one needs.

The application's tests (`crates/app/tests/it`) are one more host: a device in memory whose card is
a folder, whose clock the test moves on, and whose Maia, Gaia, radio, releases and Lichess are
stand-ins. They go through the application's public interface alone (the pieces on the e-board, the
touches, the browser's requests; then the view, the lights, the card's files and the store), so that
its inside can change without them. None sleeps, but the one that times a live vintage machine:
`support/cast.rs` waits for what the engines' threads were asked. The same device serves FemtoChess Web to a real browser
(`crates/app/examples/web_fixture.rs`, for `tools/web/smoke.py`).

The device's screen is one crate for the boards and the simulator, `crates/ui`: its Slint UI, the
model's views drawn on it, its touches turned into commands, and the drawing into memory with
Slint's software renderer. Its glyphs are rendered when it is built, from the fonts it bundles
(`crates/ui/ui/fonts/`, made by `uv run tools/fonts/subset.py`): every character of the text
fonts, as signed distance fields, so that nothing is rasterised at run time, on the board or on
the PC. Each screen is a file of `crates/ui/ui/screens/`: the struct it draws, the global that its
touches call, its component. What several screens share is in `components/`, and their look
(colours, sizes of text, spaces, corners, lines, bars) in `theme.slint` alone. A new screen adds
its file there, its name to `ScreenId` (`types.slint`), its data to `device.slint`, its global to
`main.slint`, its conversion to `src/render/`, its touches to `src/touches/`, and a sample. The
tests compare every screen with its picture, what each touch does with a list, and how much a
clock's second draws with a limit. The simulator's scripted runs (`--snapshots`,
`--capabilities-demo`) draw with no window, at 480 × 480 into a
16-bit RGB565 buffer like the board's: their snapshots are the board's pixels. They leave the card
as they found it.
`cargo run --release -p femtochess-ui --example start_screen` draws the board's boot screen and
prints its time and checksum.
