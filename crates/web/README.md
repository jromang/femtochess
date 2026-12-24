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
- **New game** uses the available opponents, side and time controls. Saved profiles stay in this browser. Check the physical board after taking back a move or resuming play.
- **Games** reads files from `games/`. Use **Collection** to switch to `repertoires/` for the same search, replay and export controls. Search player names, results, openings, dates and local tags. Select games for export or download all matching games. **Main line** exports the played moves without comments or variations. Replay follows the main line. Header edits, stars and tags stay in browser storage for this address. Edited headers are used on export. The source PGN stays on the card.
- Paste a PGN or select files. Each file is staged, checked and installed under a new name. The limit is 16 MiB per file and 256 KiB per game. Games must have a legal main line. **Repertoire** writes to `repertoires/`. Reload card content on the device before practising.
- **Analyse** lets you explore locally, edit a diagram or load FEN. **Play from here** and **Gaia** replace the session after confirmation, starting from the displayed position. Taking over from replay preserves the preceding main line (up to 512 plies). A standalone diagram starts a fresh history. **Train** finds positions before tutor comments containing `Better:`.
- **Vintage** lists machines, favourites, levels and links to their histories. To install your own ROMs, finish the active game. Select files, a directory or nested ZIPs. The browser recognises individual chips, offers complete sets and sends their bytes in catalogue order. The server verifies each SHA-256 and writes a stored ZIP under `engines/retro/`. Existing archives are preserved. Compatible cartridges are selectable in the new game dialog. A machine with its own timed levels shows their pace in place of the general time control.
- An optional public HTTPS download must permit browser access (CORS). An IPFS CID or `ipfs://CID/path` uses an HTTPS gateway after confirmation. The gateway learns the requested path and the client's IP address. This route verifies the ROMs against the catalogue. For independent verification of the **CID** or WebTorrent, use the [HTTPS installer](https://jromang.github.io/femtochess/#rom-link) and select the exported ROM ZIP here. No ROM data is distributed with the UI.
- **Settings** changes device preferences and displays board and storage status. The support report contains version, card capacity information, capabilities and engine names. Wi-Fi setup, Lichess sign-in, pairing computers and installing firmware remain on the device.

## Back up a library or move it to another board

1. Open **Games → Backup** or **Settings → Backup** on the paired browser. Choose **Download ZIP**. Keep the ZIP private. It contains original games and repertoires from the card, including names and any comments, plus this browser's saved playing profiles, tags, stars and header edits. It always includes both collections, regardless of search or selection.
2. On the destination, pair a browser and open **Backup**. Select the original ZIP and choose **Preview**. Open **Contents** to see new files (+), identical files (=) and conflicts (×). You can close the dialog here without changing anything.
3. Choose **Restore** to add missing files. Existing PGNs and profiles are preserved. Missing browser annotations are restored only for successfully added or identical PGNs. A conflicting PGN keeps its own annotations. The two collections can contain different files with the same name.
4. Check the restored count and any rejected filenames. A transfer commits one complete PGN at a time. Closing the dialog stops further transfers. Already restored files remain on the card. Preview the same archive again to continue.

The browser checks ZIP integrity and each PGN's SHA-256 before restore. The board independently validates PGN moves and filenames. Use only your own backups. The ZIP is unencrypted and unsigned. The limit is 64 MiB total, 2,048 PGN files, 16 MiB per file and 4 MiB of metadata. Recompressing the ZIP changes its format. The transfer excludes device settings, training progress, ROMs, account credentials and pairing tokens.

## Implementation and tests

The app owns the session and services one bounded request per tick. The HTTP worker uses httparse, Tungstenite and a fixed limit of four live sockets. The socket streams snapshots, including after reconnect. HTTP actions carry the game ID, ply and FEN so a delayed command cannot change another position. File transfers are serial. A large import can delay browser updates. The board and its clock continue on the application thread.

Cargo compresses the static assets at build time with flate2. No JavaScript toolchain or CDN is needed to build or open the local UI. The vendored files include their licences in `assets/`.

| Component | Purpose |
| --- | --- |
| [Simple.css 2.3.8](https://simplecss.org/) | Typography, forms and controls with local layout overrides |
| [chess.js 1.4.0](https://github.com/jhlywa/chess.js) | PGN replay, FEN and legal local moves |
| [@noble/hashes 2.0.1](https://github.com/paulmillr/noble-hashes) | SHA-256 for local HTTP pages where Web Crypto may be unavailable |
| [Noto Sans Symbols 2](https://github.com/notofonts/symbols) | Chess glyphs U+2654 through U+265F |

From the repository root, with Chromium available to Playwright, run

```sh
cargo test -p femtochess-app -p femtochess-web -p femtochess-ui-model
cargo test -p femtochess-retro --lib streamed_set_matches
node --test tools/installer/test.mjs tools/web/test.mjs
uv run --with playwright python tools/web/smoke.py
```

The smoke test starts a loopback-only server with the real app, a simulated board and a temporary card. It checks QR pairing, spectator access, replay, takeover, tutor exercises, manual PIN entry in French, a vintage engine playing the first move and a two-card backup and restore, including cancellation, duplicate detection and a same-name conflict. Set `WEB_SCREENSHOTS` to an existing directory to keep screenshots. Track hardware checks and further work in [#92](https://github.com/jromang/femtochess/issues/92).
