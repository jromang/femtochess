# Security

## Report a vulnerability

Open an [issue](https://github.com/jromang/femtochess/issues/new) that asks for a private contact, without
the details. Then say what an attacker needs (the same network, the card, the USB port) and what they
gain. Fixes go into the latest release only.

## Threat model

FemtoChess is a hobbyist device on a home network. It holds little: Wi-Fi passwords, a Lichess token
that can play games, and the player's own games.

| Who | What they must not manage |
|---|---|
| Someone on the Internet | Anything. The device opens no port to it, and checks the certificates of the servers it calls |
| Someone who controls a download server | To install firmware or content: a release's manifest is signed (Ed25519), and every file is checked against it |
| A web page open in the player's browser | To drive the device: the Web server checks the host and the origin, and wants a token |
| Someone on the local network | To control the device without the code shown on its screen |
| A card, a PGN or a ROM from elsewhere | To crash the device or run code: readers check what they read (#272 fuzzes them) |

### Risks accepted

- **A power cut while an update installs** can leave the board needing a reflash over USB: there is
  one application slot, written in place ([ADR 1](docs/adr/0001-one-application-slot.md)).
- **Secrets are not encrypted in flash.** Whoever holds the board can read them over USB. Encryption
  would need eFuses, which this firmware never burns ([ADR 2](docs/adr/0002-no-efuses.md)).
- **The firmware's signature is checked when an update installs, not at each start**, for the same
  reason.
- **Local connections are not encrypted.** Someone who can watch or alter the local network's traffic
  can see a Web session or a remote engine's token ([ADR 3](docs/adr/0003-local-network-in-clear.md)).

### Being hardened

The installer page's libraries (#309), the bridge's pairing (#310), the local Web server's limits
(#311), the release and installation checks (#312).
