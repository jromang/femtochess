# 3. The local network in clear

24 December 2026.

**Context.** FemtoChess Web, the Wi-Fi set-up page and the UCI bridge listen on the local network. A
device with no public name cannot have a certificate that browsers accept without a warning.

**Decision.** These listeners speak plain HTTP or TCP, on a network the player trusts. Access needs a
code shown on the device's screen. Everything that goes to the Internet uses TLS.

**Cost.** Someone who can watch or alter the local traffic can read a session's token. The manual
says to use a private network and never to forward the port.
