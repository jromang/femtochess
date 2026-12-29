"""Replay a Chessnut Air's captured positions through a minimal USB HID device."""

import argparse
import pathlib
import select
import struct
import sys

# Vendor page, one input report and the output reports for real-time mode, LEDs and battery.
REPORT = bytes.fromhex(
    "06 00 ff 09 01 a1 01 15 00 26 ff 00 75 08 "
    "85 01 95 3e 09 01 81 02 85 21 95 02 09 02 91 02 "
    "85 0a 95 09 09 03 91 02 85 29 95 02 09 04 91 02 c0"
)
CAPTURE = pathlib.Path(__file__).resolve().parents[2] / "crates/eboard-proto/src/air.txt"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tools")
    parser.add_argument("bus", type=int)
    parser.add_argument("identity")
    args = parser.parse_args()
    sys.path.insert(0, args.tools)
    from cosim_tcp import Session
    from cosim_tcp.devices.usb_device import (
        INTERRUPT,
        Gadget,
        UsbDevice,
        configuration,
        endpoint,
        interface,
    )

    start, e4, *_ = CAPTURE.read_text().splitlines()
    positions = {"start": bytes.fromhex(start), "move e2e4": bytes.fromhex(e4)}

    current = positions["start"]

    class Air(Gadget):
        kind = "chessnut"
        vid, pid = (int(value, 16) for value in args.identity.split(":"))
        strings = ("Chessnut", "Air", "000001")
        streaming = False
        pending: bytes | None = None

        def config(self, high_speed: bool) -> bytes:
            hid = struct.pack("<BBHBBBH", 9, 0x21, 0x0111, 0, 1, 0x22, len(REPORT))
            return configuration(
                interface(0, 1, 3), hid, endpoint(0x81, INTERRUPT, 64, 10), interfaces=1
            )

        def descriptor(self, kind: int, index: int, target: int) -> bytes | None:
            if kind == 0x22:
                return REPORT
            if kind == 0x21:
                return self.config(False)[18:27]
            return None

        def control(
            self, request_type: int, request: int, value: int, index: int, data: bytes
        ) -> bytes | None:
            if request_type == 0x21:
                if request == 9:
                    print(f"output {value:04x} {data.hex()}", flush=True)
                    if value == 0x0221 and data == bytes.fromhex("210100"):
                        self.streaming = True
                        self.pending = current
                    return b""
                if request in (10, 11):
                    return b""
            return None

        def poll_in(self, ep: int, length: int) -> bytes | None:
            if ep != 0x81 or not self.streaming or self.pending is None:
                return None
            report = self.pending.ljust(63, b"\0")
            self.pending = None
            print(
                f"position {'start' if report.startswith(positions['start']) else 'e4'}", flush=True
            )
            return report[:length]

    class Port(UsbDevice):
        def idle(self) -> None:
            nonlocal current
            if select.select([sys.stdin], [], [], 0)[0]:
                command = sys.stdin.readline().strip()
                current = positions[command]
                self.gadget.pending = current
                self.serve()

    options = argparse.ArgumentParser()
    UsbDevice.arguments(options)
    port = Port(options.parse_args(["--kind", Air.kind]))
    errors = Session(args.bus, [port], name=Air.kind).run()
    if errors:
        sys.exit("; ".join(errors))


if __name__ == "__main__":
    main()
