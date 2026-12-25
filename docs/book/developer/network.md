# Network and updates

## Bluetooth and Wi-Fi

`--ble` makes the simulator a Pegasus board over Bluetooth LE (Linux, BlueZ): a phone app
(DGT Chess for Lichess, Chess.com on Android, White Pawn…) then plays with the e-board, and the
moves the app shows with the board's lights are drawn on the screen. `--ble-name NAME` changes the
advertised name.

Wi-Fi is set up from a phone, never typed on the screen (Settings › Wi-Fi). The board opens its
own network and shows a QR code that the phone's camera joins; a page then opens on the phone,
lists the networks the board sees and takes the password (`crates/wifi`). A PC opens no network
of its own, so the simulator pretends: its set-up page is at the PC's address on port 8646, for a
phone on the same network, and any password of 8 characters or more joins.

## Updates

When online and out of a game, FemtoChess looks for a new release once a day; Settings › Updates
looks at once, and shows the firmware's version. A release is a signed manifest (`crates/sdpack`),
compared with the card's record (`femtochess/pack.json`, which the web installer writes). Nothing
is downloaded or installed without the player's yes (`crates/update`): the firmware's image goes
to `update/femtochess.bin`; the card's new and changed files take their places once every one of
them is checked; the items new in a release are offered, never imposed; the player's own files
(games, settings, ROMs, endgame tables) are never touched. The card's files are used from the
next start, and the firmware is installed as the board restarts. The simulator pretends the install: it logs it, and its next run has the new version.
`--update-base URL --update-test-key` takes releases from a test server, and `--update-demo DIR`
runs a whole update against a server of its own, on a scratch card.
