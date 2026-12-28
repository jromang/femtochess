# Local read-only API

**Available in development builds with Read-only API keys.** A local program can
follow play beside the paired browser, download saved games, read a player's
progress or browse the vintage catalogue. A key grants one of these permissions.

## Connect a client

1. [Enable FemtoChess Web and pair a browser](web.md) on a trusted private network.
2. In that browser open **Settings → Read-only API keys**. Choose **Create key**
   beside the permission you want. Copy the key directly into the client. Closing
   the panel hides the key. If you lose it, revoke it and create another.
3. Give the client the device's base address, for example
   `http://femtochess.local:8647/`. Leave out the QR link's pairing fragment.
4. To stop sharing, choose **Revoke key**. This also disconnects that key's stream
   and cancels its pending file transfer. Bytes already sent cannot be recalled.
   Disabling the service, a device restart or a change of network address on the
   CoreP4X ends all delegations.

**HTTP and WebSocket traffic is unencrypted.** Anyone who obtains a key can use
it. Keep it out of URLs, logs, screenshots and command histories. Never forward
the port to the Internet. Keep the paired browser's session private. These keys
cannot play moves, operate the device, read credentials or personal backups,
transfer ROMs or install updates.

## Try it with Node.js 22 or later

From the repository root, use the [example client](https://github.com/jromang/femtochess/blob/main/tools/web/reader.mjs)
and its [API module](https://github.com/jromang/femtochess/blob/main/tools/web/reader-api.mjs).
They use Node.js directly. The following Bash function prompts for a key without
echoing it or passing it on the command line.

```bash
read_board() {
    local key
    read -r -s -p 'Read-only key: ' key || return
    printf '\n' >&2
    printf '%s' "$key" | node tools/web/reader.mjs http://femtochess.local:8647/ "$@"
}
```

With a **Live game** key, run `read_board state` for one snapshot or
`read_board follow` to print snapshots once a second until a result or Ctrl+C.
Use a separate **Saved games (PGN)** key for the following commands. Choose a
file from the list and an unused local destination. The example refuses to
overwrite an existing file.

```bash
read_board games
read_board export 'example.pgn' './analysis.pgn'
```

## Version 1

Send `GET` requests under `/api/v1/` with the header
`Authorization: Bearer <key>`. Start with `access`. It returns
`{"version":1,"permission":"library","pageSize":64}` for a library key.
For an unpaged permission `pageSize` is null. A new major version uses a new
path. Ignore additional fields in v1. The
[generated types](https://github.com/jromang/femtochess/blob/main/crates/web/assets/api-types.d.ts)
also describe private browser operations. Only the reads listed here are part
of the client API.

| Permission | Resource | Response |
| --- | --- | --- |
| Any reader | `access` | `Access` for this key |
| `live` | `state` | Spectator subset of `State` |
| `library` | `games?offset=0` | Array of PGN filenames |
| `library` | `file?folder=games&name=example.pgn` | Original PGN bytes, up to 16 MiB |
| `progress` | `progress` | `{"progress": …}` containing `Progress` |
| `catalogue` | `programs?offset=0` | `{"programs": […]}` containing `Program` entries |

There is one active key per permission. Library and progress keys are tied to
the current local player and revision. A change of player invalidates those
reads. Revoke the old key and issue another for the new player. A temporary
guest has no library. During online play live positions, library reads and
progress are unavailable.

For a list, start at zero and advance the offset by the number returned.
Stop on a page shorter than `pageSize`. The library lists 64 files per page
and the catalogue lists 32 programmes. Use programme `id`, not the translated
label or list position, to remember a machine. Restart pagination if the
collection changes. Use a URL-encoded name exactly as listed to fetch a saved
game. A PGN file can contain several games, comments, variations and player
names. The list includes imports. Check the PGN Result tag for a finished
game. Download one file at a time and verify Content-Length before saving.
An interrupted transfer can be restarted from the beginning.

## Follow local play

Each snapshot contains the current FEN, `id` for this game within the session,
`ply`, `last` in SAN or null, `clock` in milliseconds in White/Black order,
`running` (0 for White, 1 for Black, null for neither), `timed`, `paused`,
`phase` and `result` (`*` until decided). A phase is one of `waiting`,
`turn`, `thinking`, `move` and `end`. Replace the entire snapshot on receipt.
A takeback can decrease the ply and two updates can span several moves.

For push updates open `ws://HOST:PORT/api/v1/live` with the live key as the
single WebSocket subprotocol. Set Origin to the exact HTTP origin of the board.
The server sends JSON text snapshots about every 400 ms. Send no data frames.
There are four streams in total, including at most one using the live API key.
A slow connection may be dropped. Mark a stale display as disconnected and stop
extrapolating the clock. During online play the stream sends no positions.
After a disconnect, check `state` and reconnect with the same key and increasing
delays if still authorised. Discard old moves when the session changes.

## Handle failures

An API error carries a JSON `code`. An invalid origin, host or WebSocket
handshake can receive a plain HTTP 403. Do not retry refused credentials.

| HTTP | Typical code | Action |
| --- | --- | --- |
| 400 | `notUnderstood`, `invalidFileName` | Check the query and filename |
| 403 | `accessEnded` | Check the permission or ask for a new key |
| 404 | `fileNotFound` | List the games again |
| 409 | `onlineGame`, `boardBusy` | Wait for local play or the current transfer to finish |
| 409 | `stalePlayer`, `temporaryGuest`, `noCard` | Check the player and card on the device |
| 413 | `fileTooLarge` | Choose a smaller file |
| 500 | `cardFailed` | Check storage on the device |
| 503 | `noAnswer` | Back off before retrying |
