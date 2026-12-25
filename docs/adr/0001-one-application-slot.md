# 1. One application slot

18 December 2026, confirmed on 25 December 2026.

**Context.** The firmware takes over 10 MB of a 16 MB flash, so two slots do not fit. ESP-IDF's usual
updates write the second slot while the first runs.

**Decision.** One `factory` slot. An update is downloaded to the SD card and checked, then
`femtochess_flasher` writes it over the running application from internal memory. The previous
firmware is kept on the card, to go back to after repeated crashes.

**Cost.** A power cut during the few seconds of writing leaves a board that only a reflash over USB
repairs. The flasher depends on ESP-IDF's private headers and must be read again at each ESP-IDF
upgrade. A small recovery application in the first slot would remove both, at the price of a new
partition table and a USB reflash of every board; it was considered and set aside.
