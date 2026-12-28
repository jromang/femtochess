# FemtoChess Web

The HTTP and WebSocket service, and the pages it serves. The user's guide is in the book:
[FemtoChess Web](../../docs/book/user/web.md) and
[Study in the browser](../../docs/book/user/web-study.md).

## Implementation and tests

The app owns the session and services one bounded request per tick. The HTTP worker reads a request's head with `crates/http-server`, as the sign-in and Wi-Fi pages do, and uses Tungstenite and a fixed limit of four live sockets. The socket streams snapshots, including after reconnect. A command carries the game's ID, ply and FEN, so that a delayed one cannot change another position. File transfers are serial. A large import can delay browser updates. The board and its clock continue on the application thread.

The page's scripts are ES modules, served as they are written. `app.js` starts them: `router.js` opens a view of `views/`, `connection.js` follows the live game, `api.js` is the only one that asks the board for anything, `store.js` keeps what the views share, `dom.js` and `board.js` draw. The other modules hold rules and formats, and touch neither the page nor the board. `index.html` preloads the modules of the live game, so that a slow connection does not discover them one after the other; those of the other views follow once the game is drawn.

`src/api` describes what the two sides say to each other, once, in Rust types: the questions, which need no game and change nothing; the commands, each for the game that the player sees; their answers; and `WebError`, the reasons for a refusal, each with its own message (`assets/errors.js`). `src/routes.rs` is the table of the addresses. A test writes the page's types, `assets/api-types.d.ts`, from both, and fails when they are stale; after a change:

```sh
WRITE_API_TYPES=1 cargo test -p femtochess-web the_page_s_types
```

A spectator's link gives a key that opens the live socket alone, `/api/v1/live`, with the key as the WebSocket protocol. Each message is a `State`, without the fields that only the paired browser reads. Other programs may follow a game this way: a field that a spectator reads keeps its name and meaning.

`build.rs` compresses the files with flate2 and lists them for the server, which sends each version of a file once (`ETag`). No JavaScript toolchain or CDN is needed to build or open the local UI. The texts are in Fluent files, one per language: `locales/` holds the page's own, and it borrows a few from the device's (`crates/i18n`). `node tools/web/locales.mjs` makes `assets/locale/` from them; the browser loads its language alone. A script names a text by its id, `t("new-game")`, and shows what the player or the board wrote as it is.

The vendored files include their licences in `assets/`; `node tools/web/vendor.mjs` makes them from the packages that `tools/web/package-lock.json` pins.

The scripts are checked and never compiled: TypeScript reads their JSDoc types, with those of the board's API in `assets/api-types.d.ts`, and Biome their style (`biome.jsonc`). `tools/web/page.test.mjs` opens the page without a browser, on happy-dom, over a simulated board. In `tools/web`, after `npm ci --ignore-scripts`:

```sh
npm run lint        # npm run fix applies what it can
npm run types
npm run generated   # the texts and the third-party files are what their sources give
```

| Component | Purpose |
| --- | --- |
| [Simple.css 2.3.8](https://simplecss.org/) | Typography, forms and controls with local layout overrides |
| [chess.js 1.4.0](https://github.com/jhlywa/chess.js) | PGN replay, FEN and legal local moves. The local bundle also exports the package's parser, as `parsePgn`, for move marks and clocks. |
| [@noble/hashes 2.5.1](https://github.com/paulmillr/noble-hashes) | SHA-256 for local HTTP pages where Web Crypto may be unavailable |
| [Cburnett](https://github.com/jromang/rookstudio/tree/1523887bad7063195d2aa85d8bd71b29eb0b100c/gui/assets/pieces/cburnett) | Black and white SVG pieces by Colin M.L. Burnett (BSD 3-Clause). The board, editor and PNG exports share one sheet with six columns (KQRBNP) and two rows (White, Black). |

From the repository root, with Chromium available to Playwright, run

```sh
cargo test -p femtochess-app -p femtochess-core -p femtochess-web -p femtochess-ui-model -p femtochess-update
cargo test -p femtochess-romset streamed_set_matches
node --test tools/installer/test.mjs tools/web/test.mjs tools/web/*.test.mjs
cargo xtask web   # the smoke test, tools/web/smoke.py
```

The smoke test also requests `/chess.js` without pairing and checks the full compressed
response against the source. It is larger than the CoreP4X send window. When testing
firmware, use a cold browser cache and keep a lower-priority driver active during the
download. At 100 Hz, ESP-IDF waits of less than 10 ms spin on the Web worker's core.
An idle reader must still get CPU time while the send window is full.

The mobile speech check counts announcements from a simulated local voice and plays a synthetic
mono Ogg Opus pack through Web Audio while the game advances. Only a paired owner may request
the selected pack through `GET /api/v1/voice?pack=…&part=index` or `part=sound`. The server
checks each request against the current selection and streams at most 32 KiB of JSON or 2 MiB
of audio in 8 KiB blocks. The tab decodes once at 16 kHz and schedules the indexed clips.

On a physical phone, try both sources with headphones. Enable announcements on the paired page,
play a move, wait for the reply, then place it on the board. Listen for a single announcement
of the reply. Check the clock during the first download and confirm the board speaker resumes
after an interruption or a lost connection.

Install Playwright's Chromium once.

```sh
uv sync --locked --script tools/web/smoke.py
"$(uv python find --script tools/web/smoke.py)" -m playwright install --with-deps --only-shell chromium
```

To measure a comparison on Linux, set an absolute path to a card containing Gaia’s gaianet-p4b-n3200 and Maia-3 5M int8 weights. Run only this test so unrelated tests do not inflate the peak.

```sh
cargo xtask data
cargo test -p femtochess-app --test it web_comparison_memory -- --ignored --nocapture
```

With the starting position at Elo 1600, a debug run measured 8,460 KiB resident before app creation and a peak of 47,916 KiB with both engines. This covers the Linux test process without a GUI. Measure free heap separately on the CoreP4X.

The smoke test starts a loopback-only server with the real app, a simulated board and a temporary card (`crates/app/examples/web_fixture.rs`, which can also be run by hand: it prints the address that pairs a browser). It checks QR pairing, spectator access, repertoire editing and training, move comparison and rating changes, personal opening searches and training from a repertoire departure, player results, rating and puzzle history, timed replay, takeover, tutor exercises, scheduled puzzles, resumed underpromotion practice on a simulated board, manual PIN entry in French, a vintage engine playing the first move and a two-card backup and restore, including cancellation, duplicate detection and a same-name conflict. The position checks cover editing, FEN import and copying, a flipped board, occupancy-only guidance and cancelling a replacement. It also checks reconnecting to the update panel, selecting content, downloading a signed test release and handing off to the touchscreen. Set `WEB_SCREENSHOTS` to an existing directory to keep screenshots. Track hardware checks and further work in [#92](https://github.com/jromang/femtochess/issues/92).
