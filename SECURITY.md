# Security

## Report a vulnerability

Use GitHub's [private vulnerability report form](https://github.com/jromang/femtochess/security/advisories/new).
Include the affected version, what access an attacker needs (the same network, the card or the USB
port) and what they could gain. Keep the details out of public issues and the forum.
Fixes go into the latest release only.

## Threat model

FemtoChess is a hobbyist device on a home network. It holds little: Wi-Fi passwords, a Lichess token
that can play games, and the player's own games.

| Who | What they must not manage |
|---|---|
| Someone on the Internet | Anything. The device opens no port to it, and checks the certificates of the servers it calls |
| Someone who controls a download server | To install firmware or content: a release's manifest is signed (Ed25519), and every file is checked against it |
| Someone who writes on the card | To install a firmware: the board's flash keeps which image the player asked for and which one the rescue may put back, and an older release is refused, however well signed |
| A web page open in the player's browser | To drive the device: the Web server checks the host and the origin, and wants a token |
| Someone on the local network | To control the device without the code shown on its screen, except when the simulator owner explicitly disables the PIN |
| A card, a PGN or a ROM from elsewhere | To crash the device or run code: readers check what they read, and are fuzzed every week (`cargo xtask fuzz`) |

### Risks accepted

- **Optional direct access in the desktop simulator.** The PIN is required by default. If the owner
  disables it locally, anyone who can reach the running Web service can obtain a controller session
  and access personal data. Changing the setting stops the service and revokes existing sessions.
  The simulator keeps this choice outside browser backups. The CoreP4X still requires pairing.

- **A power cut while an update installs** can leave the board needing a reflash over USB: there is
  one application slot, written in place ([ADR 1](docs/adr/0001-one-application-slot.md)).
- **Secrets are not encrypted in flash.** Whoever holds the board can read them over USB. Encryption
  would need eFuses, which this firmware never burns ([ADR 2](docs/adr/0002-no-efuses.md)).
- **The firmware's signature is checked when an update installs, not at each start**, for the same
  reason.
- **Local connections are not encrypted.** Someone who can watch or alter the local network's traffic
  can take over a Web session, or a remote engine's conversation once it is open: they then see the
  moves and can change the engine's answers. They do not learn the secret that a board and a computer
  share ([ADR 3](docs/adr/0003-local-network-in-clear.md)).
- **The first rescue after an update from 0.2.9 or older trusts the card**: those versions noted the
  previous firmware there alone. The first start that runs for 30 s notes it in the flash.
- **Only the computer's owner confirms a pairing with a remote engine.** A computer that poses as
  theirs can pair with the board while the real one asks nothing: a board that says "Paired" when
  nobody accepted anything on the computer should forget it. Such a computer gains the moves of the
  games against it, and gives bad ones.

## Releases

The workflow builds the firmware from the release's tag, refuses a build made for tests, signs the
manifest with a key that only its `release` environment holds, and attests each image:
`gh attestation verify FILE --repo jromang/femtochess`. How a key is replaced is in
[Updates and security](docs/book/board/updates.md#releases-how-a-board-finds-them-how-one-is-made-58).
