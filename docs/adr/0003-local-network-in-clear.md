# 3. The local network in clear

24 December 2026.

**Context.** FemtoChess Web, the Wi-Fi set-up page and the UCI bridge listen on the local network. A
device with no public name cannot have a certificate that browsers accept without a warning.

**Decision.** These listeners speak plain HTTP or TCP, on a network the player trusts. Access needs a
code shown on the device's screen. Everything that goes to the Internet uses TLS.

The UCI bridge does better at no cost to the player, since both ends are ours (#310): the pairing is
an X25519 exchange confirmed by a code on both screens, so the secret never travels, and on each visit
both sides prove that they hold it. What they say next is in clear.

**Cost.** Someone who can watch or alter the local traffic can read a Web session's token, and see or
change the moves that a board and a computer's engine exchange. The manual
says to use a private network and never to forward the port.
