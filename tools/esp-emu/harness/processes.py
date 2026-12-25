"""The emulators and their helpers: processes with their logs, the control channel."""

import os
import pathlib
import queue
import signal
import socket
import subprocess
import threading

# The emulator's access point, which Improv makes the firmware join. No 0x0A in the Improv packet.
SSID, PASSWORD = "FemtoEmu", "emulated-chess"


def say(text: str) -> None:
    print(f"[run] {text}", flush=True)


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def improv_join(ssid: str, password: str) -> bytes:
    """Improv Serial's request to join a network, as the installer's page sends it."""
    args = bytes([len(ssid)]) + ssid.encode() + bytes([len(password)]) + password.encode()
    data = bytes([0x01, len(args)]) + args
    body = b"IMPROV" + bytes([1, 0x03, len(data)]) + data
    packet = body + bytes([sum(body) & 0xFF])
    assert b"\n" not in packet, "the emulator's console forwards lines: no newline in the packet"
    return b"\n" + packet + b"\n"


class Process:
    """A process whose output goes to a log, line by line, and to `lines` if given."""

    def __init__(
        self,
        name: str,
        cmd: list[str],
        out: pathlib.Path,
        cwd: pathlib.Path | None = None,
        stdin: bool = False,
        lines: queue.Queue | None = None,
        env: dict[str, str] | None = None,
    ) -> None:
        self.name = name
        self.log = open(out / f"{name}.log", "wb")
        self.proc = subprocess.Popen(
            cmd,
            cwd=cwd,
            env=env,
            stdin=subprocess.PIPE if stdin else subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
        self.lines = lines
        threading.Thread(target=self.pump, daemon=True).start()

    def pump(self) -> None:
        for raw in self.proc.stdout or ():
            self.log.write(raw)
            self.log.flush()
            if self.lines is not None:
                self.lines.put((self.name, raw.decode(errors="replace").rstrip()))
        if self.lines is not None:
            self.lines.put((self.name, None))

    def send(self, data: str | bytes) -> None:
        assert self.proc.stdin is not None, "only a process started with `stdin` is sent anything"
        try:
            self.proc.stdin.write(data if isinstance(data, bytes) else data.encode())
            self.proc.stdin.flush()
        except (BrokenPipeError, OSError):
            pass

    def stop(self, wait: float = 15, interrupt: bool = True) -> None:
        """Interrupts the process (or waits for it to end by itself), killing it after `wait`."""
        if self.proc.poll() is None:
            try:
                if interrupt:
                    os.killpg(self.proc.pid, signal.SIGINT)
                self.proc.wait(wait)
            except (subprocess.TimeoutExpired, ProcessLookupError):
                os.killpg(self.proc.pid, signal.SIGKILL)
                self.proc.wait()


def control(port: int, command: str) -> str:
    """One command on the emulator's control channel, its answer."""
    with socket.create_connection(("127.0.0.1", port), timeout=5) as s:
        s.sendall(command.encode() + b"\n")
        s.shutdown(socket.SHUT_WR)
        return s.makefile().readline().strip()


def emulated_ms(port: int) -> int:
    """The emulated time, from the control channel."""
    answer = control(port, "part clock")
    return int(answer.split()[1]) if answer.startswith("ok ") else 0
