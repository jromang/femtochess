#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["bumble>=0.0.220,<0.1"]
# ///
"""A phone app on the firmware's Pegasus emulation, under esp-emu: Google Bumble's virtual
Bluetooth LE controller for the emulated C6 module (`esp-emu --chip esp32c6 ... --ble-hci
tcp:127.0.0.1:PORT`), and on the same virtual link a central that does what the phone apps do
first: finds the board advertising as `PCS-REVII-081500`, connects, finds the Nordic UART
service, subscribes to its notifications, writes the developer key, asks for the trademark and a
board dump, and prints them.

  uv run tools/esp-emu/pegasus_central.py PORT [--wait S] [--go]

With `--go`, the phone looks for the board only once a line is read on the standard input (run.py
tells it after Wi-Fi's checks and the game). It asks again for the trademark and the board dump
every 10 s until they come: the application answers once it runs.

Its controller follows Espressif's `tools/bumble_test.py` (esp-emulator, Apache-2.0): the HCI
commands Bumble's controller does not know but NimBLE sends at its start are acknowledged, and its
random address is its public one, by which Bumble's link routes its data. The board's name is in
its scan response, which Bumble's link does not carry: the phone finds it by the service's UUID in
its advertisement. Exit status 0 once the board dump came.
"""

import argparse
import asyncio
import logging
import sys
from types import ModuleType
from typing import Any

NAME = "PCS-REVII-081500"
SERVICE = "6e400001-b5a3-f393-e0a9-e50e24dcca9e"
RX = "6e400002-b5a3-f393-e0a9-e50e24dcca9e"
TX = "6e400003-b5a3-f393-e0a9-e50e24dcca9e"
# The developer key the phone apps send to unlock a Pegasus (crates/eboard-proto, pegasus).
DEVELOPER_KEY = bytes([99, 7, 190, 245, 174, 221, 169, 95, 0])
BOARD_DUMP, TRADEMARK = 134, 146


def say(text: str) -> None:
    print(f"pegasus-central: {text}", flush=True)


def patch_controller(controller_class: type, hci: ModuleType) -> None:
    """Acknowledges the commands NimBLE sends at its start that Bumble's controller lacks, as
    Espressif's bumble_test.py does."""

    def ack_ok(self: Any, command: Any) -> Any:
        params = hci.HCI_GenericReturnParameters(data=bytes([0]))
        if isinstance(command, hci.HCI_SyncCommand):
            return params
        self.send_hci_packet(
            hci.HCI_Command_Complete_Event(
                num_hci_command_packets=1, command_opcode=command.op_code, return_parameters=params
            )
        )
        return None

    for name in (
        "on_hci_le_set_privacy_mode_command",
        "on_hci_le_clear_resolving_list_command",
        "on_hci_le_add_device_to_resolving_list_command",
        "on_hci_le_remove_device_from_resolving_list_command",
    ):
        if not hasattr(controller_class, name):
            setattr(controller_class, name, ack_ok)


def messages(data: bytes | bytearray) -> list[tuple[int, bytes]]:
    """The board's messages in notified bytes: type, then the total length in two 7-bit bytes
    (the USB e-board's framing), then the data."""
    out = []
    while len(data) >= 3:
        kind, length = data[0], (data[1] << 7) | data[2]
        if length < 3 or len(data) < length:
            break
        out.append((kind, bytes(data[3:length])))
        data = data[length:]
    return out


async def run(port: int, wait: float, go: bool) -> int:
    from bumble import hci
    from bumble.controller import Controller
    from bumble.core import UUID
    from bumble.device import Device, Peer
    from bumble.host import Host
    from bumble.link import LocalLink
    from bumble.transport import open_transport

    patch_controller(Controller, hci)
    link = LocalLink()
    transport = await open_transport(f"tcp-server:127.0.0.1:{port}")
    c6 = Controller(
        "c6-controller",
        host_source=transport.source,
        host_sink=transport.sink,
        link=link,
        public_address="00:11:22:33:44:55",
    )
    # Bumble's link routes a controller's ACL data by its random address: the C6's is its public
    # one (NimBLE uses it), so that the phone finds the connection (as bumble_test.py does).
    c6.random_address = hci.Address("00:11:22:33:44:55", hci.Address.PUBLIC_DEVICE_ADDRESS)
    say(f"the C6 module's controller on tcp 127.0.0.1:{port}")
    phone_controller = Controller("phone", link=link, public_address="AA:BB:CC:DD:EE:FF")
    host = Host()
    host.controller = phone_controller
    phone_controller.host = host
    phone = Device(name="phone", host=host)
    await phone.power_on()

    found = asyncio.get_running_loop().create_future()

    seen = set()
    service = UUID(SERVICE)

    def on_advertisement(advertisement: Any) -> None:
        # The name is in the scan response, the service's UUID in the advertisement.
        name = advertisement.data.get(0x09) or advertisement.data.get(0x08) or b""
        if isinstance(name, bytes):
            name = name.decode(errors="replace")
        uuids = advertisement.data.get(0x07) or []
        if advertisement.address not in seen:
            seen.add(advertisement.address)
            say(f"advertising: {advertisement.address} {name!r} {[str(u) for u in uuids]}")
        if (name == NAME or service in uuids) and not found.done():
            found.set_result(advertisement.address)

    phone.on("advertisement", on_advertisement)
    if go:
        # The phone looks for the board only once told (a line on the standard input).
        say("waiting to be told to look for the board")
        await asyncio.get_running_loop().run_in_executor(None, sys.stdin.readline)
    await phone.start_scanning(active=True)
    say(f"scanning for {NAME} (up to {wait} s)")
    try:
        address = await asyncio.wait_for(found, wait)
    except TimeoutError:
        say(f"FAILED: no {NAME} advertising in {wait} s")
        return 1
    await phone.stop_scanning()
    say(f"found {NAME} at {address}; connecting")
    connection = await phone.connect(address, timeout=20)
    say("connected")
    peer = Peer(connection)
    await peer.discover_services()
    service = next((s for s in peer.services if s.uuid == UUID(SERVICE)), None)
    if service is None:
        say(f"FAILED: no Nordic UART service among {[str(s.uuid) for s in peer.services]}")
        return 1
    await service.discover_characteristics()
    chars = {str(c.uuid).lower(): c for c in service.characteristics}
    rx, tx = chars.get(RX), chars.get(TX)
    if rx is None or tx is None:
        say(f"FAILED: its characteristics {list(chars)}")
        return 1
    say("the Nordic UART service, its RX and TX characteristics found")
    received = bytearray()
    got = asyncio.Event()

    def on_notification(value: bytes) -> None:
        received.extend(value)
        got.set()

    await tx.discover_descriptors()
    await tx.subscribe(on_notification)
    say("subscribed to TX's notifications")
    await rx.write_value(DEVELOPER_KEY, with_response=True)
    say("the developer key written")
    # The trademark and a board dump asked for, again every 10 s until they come (the
    # application answers once it runs, which may be after the connection).
    deadline = asyncio.get_running_loop().time() + wait
    dump, trademark, asked = None, None, 0.0
    while dump is None and asyncio.get_running_loop().time() < deadline:
        if asyncio.get_running_loop().time() - asked >= 10:
            asked = asyncio.get_running_loop().time()
            await rx.write_value(b"G", with_response=True)
            await rx.write_value(b"B", with_response=True)
        got.clear()
        try:
            await asyncio.wait_for(got.wait(), 2)
        except TimeoutError:
            pass
        for kind, data in messages(received):
            if kind == TRADEMARK and trademark is None:
                trademark = data.decode(errors="replace")
                say(f"trademark: {trademark!r}")
            if kind == BOARD_DUMP and len(data) == 64:
                dump = data
    if dump is None:
        say(f"FAILED: no board dump; received {bytes(received).hex()}")
        return 1
    say("board dump (occupancy, the eighth rank first):")
    for rank in range(8):
        say("  " + "".join("x" if b else "." for b in dump[rank * 8 : rank * 8 + 8]))
    await connection.disconnect()
    say("disconnected: done")
    return 0


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("port", type=int)
    ap.add_argument("--wait", type=float, default=600, help="seconds to wait for each step")
    ap.add_argument("--go", action="store_true", help="look for the board once a line is read")
    args = ap.parse_args()
    logging.basicConfig(level=logging.WARNING)
    sys.exit(asyncio.run(run(args.port, args.wait, args.go)))


if __name__ == "__main__":
    main()
