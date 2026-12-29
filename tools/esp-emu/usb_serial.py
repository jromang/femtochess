"""Expose the Rust board through a removable USB CDC-ACM device on esp-emu's co-simulation bus."""

import argparse
import select
import socket
import sys


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tools")
    parser.add_argument("bus", type=int)
    parser.add_argument("serial", type=int)
    parser.add_argument("identity")
    args = parser.parse_args()
    sys.path.insert(0, args.tools)
    from cosim_tcp import Session
    from cosim_tcp.devices.usb_device import CdcAcm, UsbDevice

    options = argparse.ArgumentParser()
    UsbDevice.arguments(options)
    vid, pid = args.identity.split(":")
    device = options.parse_args(["--vid", "0x" + vid, "--pid", "0x" + pid])
    device.kind = "chessboard"

    class Board(CdcAcm):
        kind = device.kind

        def out(self, ep: int, data: bytes) -> None:
            if ep == 2:
                stream.sendall(data)

    class Port(UsbDevice):
        def idle(self) -> None:
            ready = select.select([stream, sys.stdin], [], [], 0)[0]
            if sys.stdin in ready:
                if sys.stdin.readline().strip() != "unplug":
                    sys.exit("expected unplug")
                self.finish()
                return
            if stream in ready:
                data = stream.recv(512)
                if not data:
                    sys.exit("board stopped")
                if len(self.gadget.tx) + len(data) > 4096:
                    sys.exit("USB receive queue full")
                self.gadget.tx.extend(data)
                self.serve()

    with socket.create_server(("127.0.0.1", args.serial)) as server:
        server.settimeout(15)
        stream, _ = server.accept()
    # Keep the pieces and move history across a physical disconnect. Only the
    # co-simulation consumer owns the USB plug, so release its socket on unplug.
    with stream:
        while True:
            port = Port(device)
            bus = Session(args.bus, [port], name="chessboard")
            with bus.sock:
                errors = bus.run()
            if errors:
                sys.exit("; ".join(errors))
            if not port.finished:
                return
            if sys.stdin.readline().strip() != "plug":
                sys.exit("expected plug")


if __name__ == "__main__":
    main()
