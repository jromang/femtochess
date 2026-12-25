"""Exercise CoreP4X startup over USB Serial/JTAG using the IDF Python environment."""

import argparse
import re
import time
from pathlib import Path

import serial
from esp_pylib.serial_reset import hard_reset

READY = b"L1 data cache: boot mode 0, mode 2 with both stall monitors enabled"
FAILURE = re.compile(
    rb"Guru Meditation|panic'ed|abort\\(\\)|[Ww]atchdog timeout|assert failed|Brownout"
)


def capture(port: serial.Serial, last: bool) -> bytes:
    """Stop after the arbiter handover, before NVS/SD access. Let the last boot finish."""
    port.reset_input_buffer()
    hard_reset(port)
    data = bytearray()
    deadline = time.monotonic() + (110 if last else 10)
    while time.monotonic() < deadline:
        try:
            data.extend(port.read(1024))
        except serial.SerialException:
            port.close()
            time.sleep(0.3)
            port.open()
            continue
        if FAILURE.search(data) or data.count(b"rst:0x") > 1:
            break
        if READY in data and (not last or b"this start confirmed" in data):
            break
    return bytes(data)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--port", required=True, help="USB Serial/JTAG port of the board under test"
    )
    parser.add_argument(
        "--out", type=Path, required=True, help="new directory for private serial logs"
    )
    parser.add_argument("--count", type=int, default=100)
    args = parser.parse_args()
    if args.count < 1:
        parser.error("--count must be positive")
    args.out.mkdir(mode=0o700)
    port = serial.Serial(baudrate=115200, timeout=0.04, exclusive=True)
    port.port = args.port
    port.dtr = port.rts = False
    port.open()
    with port:
        for i in range(1, args.count + 1):
            last = i == args.count
            data = capture(port, last)
            (args.out / f"{i:03}.log").write_bytes(data)
            if (
                data.count(b"rst:0x") != 1
                or b"CHIP_USB_UART_RESET" not in data
                or FAILURE.search(data)
                or READY not in data
                or (last and b"this start confirmed" not in data)
            ):
                raise SystemExit(
                    f"Stopped at boot {i}. Inspect the log for a fault or incomplete capture."
                )
            print(f"{i}/{args.count} OK", flush=True)


if __name__ == "__main__":
    main()
