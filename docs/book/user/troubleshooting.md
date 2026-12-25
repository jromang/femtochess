# Troubleshooting a USB board

The simulator keeps a local connection log for each interactive session, including
the simulator version, USB vendor and product IDs, serial settings, baud changes
and connection errors. To diagnose a failed handshake, check **Log USB traffic**
before clicking **Connect USB board**. Wait at least 20 seconds, quit, reopen
FemtoChess and click **Open logs folder**. Opening the picker alone creates no log.
Review the newest `FemtoChess-*.log` before sharing it. USB tracing includes all
bytes sent to and received from the selected device, which can include identifiers
and moves. It is off by default. Nothing is uploaded automatically.

The last five logs are kept, up to 2 MiB each. Filenames use UTC. Each line starts
with elapsed milliseconds. In a trace, `TX` goes to the board and `RX` comes from
it. Non-printable bytes are escaped (for example `\r` and `\x17`).

- Windows uses `%LOCALAPPDATA%\femtochess\logs`.
- macOS uses `~/Library/Application Support/femtochess/logs`.
- Linux uses `$XDG_DATA_HOME/femtochess/logs` or `~/.local/share/femtochess/logs`.

From the command line, use `--chooser` to open the picker or add `--trace-board`
to a real board command such as `femtochess-sim --port /dev/ttyUSB0 --board osa --trace-board`.
