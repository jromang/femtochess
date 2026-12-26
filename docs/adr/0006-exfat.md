# 6. exFAT stays on

25 December 2026.

**Context.** Cards of 64 GB and more are sold formatted in exFAT. FatFs can read it, but ESP-IDF ships
with it off and asks each project to consider the format's licensing: Microsoft licenses exFAT to
makers of devices, and its 2019 commitment is about Linux. The
[patches' notes](https://github.com/jromang/femtochess/blob/main/boards/corep4x/patches/README.md#exfat)
say what is known.

**Decision.** The firmware reads exFAT. FemtoChess is free software that each player installs on a
board they own; it sells no device.

**Cost.** This is a choice, not a legal opinion. Someone who sells devices with this firmware has the
question to settle for themselves; leaving one patch out removes exFAT.
