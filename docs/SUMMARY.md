# Summary

[Introduction](README.md)

# User's guide

- [Choose your opponent](book/user/opponents.md)
  - [Vintage opponents](book/user/vintage.md)
- [At the board](book/user/at-the-board.md)
- [Study a position or your own game](book/user/study.md)
- [Connect to Lichess, a phone or a PC](book/user/connect.md)
  - [Using a UCI engine on another computer](book/user/uci-engine.md)
- [FemtoChess Web](book/user/web.md)
  - [Study in the browser](book/user/web-study.md)
  - [Local read-only API](book/user/web-api.md)
- [Electronic chessboards](book/user/boards.md)
- [What to buy](book/user/shopping.md)
- [Try it on a PC](book/user/simulator.md)
- [Install on the CoreP4X](book/user/install.md)
- [Troubleshooting a USB board](book/user/troubleshooting.md)

# Developer's guide

- [The simulator](book/developer/simulator.md)
- [Application and display](book/developer/application.md)
- [Games, clocks and preferences](book/developer/games.md)
- [Engines](book/developer/engines.md)
  - [The tutor](book/developer/tutor.md)
  - [Vintage machines](book/developer/vintage.md)
- [Electronic boards](book/developer/electronic-boards.md)
- [Network and updates](book/developer/network.md)
- [Opening explorer](book/developer/opening-explorer.md)
- [Sounds and voices](book/developer/sounds.md)

# The CoreP4X

- [Architecture of the firmware](book/board/architecture.md)
- [Updates and security](book/board/updates.md)
- [After a crash](book/board/crashes.md)
- [Memory and threads](book/board/memory.md)
- [Kernels for the PIE](book/board/kernels.md)
- [Sizes and measurements](book/board/sizes.md)
  - [Measure a release](book/board/campaign.md)
- [Drivers: sources, bring-up, clock and card](book/board/drivers.md)
- [Drivers: screen, USB host and sound](book/board/drivers-io.md)
- [Drivers: Ethernet, Wi-Fi and Bluetooth](book/board/drivers-network.md)
- [Bring-up checklist](book/board/bring-up.md)
  - [Engine checks on the board](book/board/bring-up-engines.md)
- [In Espressif's emulator](book/board/emulator.md)
- [Credits](book/board/credits.md)

# Decisions

- [Decision records](adr/README.md)
  - [One application slot](adr/0001-one-application-slot.md)
  - [No eFuses](adr/0002-no-efuses.md)
  - [The local network in clear](adr/0003-local-network-in-clear.md)
  - [Local merges, a CI that reports](adr/0004-ci-reports.md)
  - [ROM tests run locally](adr/0005-rom-tests-run-locally.md)
  - [exFAT stays on](adr/0006-exfat.md)

---

[Roadmap](book/roadmap.md)
