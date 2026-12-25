"""Test the P4 interrupt path with simulated register contents on QEMU virt."""

import argparse
import json
import shlex
import subprocess
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "target", type=Path, help="Cargo target directory of a monitored release build"
    )
    args = parser.parse_args()
    # Older builds can share the default target directory. Only the
    # monitored build compiles the replacement interrupt vector table.
    databases = args.target.resolve().glob(
        "riscv32imafc-esp-espidf/release/build/esp-idf-sys/*/out/build/compile_commands.json"
    )
    commands = [
        entry
        for database in databases
        for entry in json.loads(database.read_text())
        if entry["file"].endswith("/femtochess_cache/vectors_clic.S")
    ]
    # Use the same assembly flags, SDK registers and configuration as the firmware.
    if len(commands) != 1:
        parser.error("expected exactly one monitored vector table under the given target")
    entry = commands[0]
    cmd = shlex.split(entry["command"])
    with tempfile.TemporaryDirectory() as temp:
        script = Path(temp) / "virt.ld"
        script.write_text(
            "ENTRY(_start) SECTIONS { . = 0x80000000; "
            ".text : { *(.text) *(.exception_vectors.text) } }\n"
        )
        elf = Path(temp) / "handler.elf"
        subprocess.run(
            cmd[: cmd.index("-o")]
            + [
                "-nostdlib",
                "-nostartfiles",
                "-T",
                script,
                HERE / "handler.S",
                "-o",
                elf,
            ],
            cwd=entry["directory"],
            check=True,
        )
        subprocess.run(
            [
                "qemu-system-riscv32",
                "-M",
                "virt",
                "-bios",
                "none",
                "-nographic",
                "-kernel",
                elf,
            ],
            timeout=5,
            check=True,
        )
    print("Cache stall and stack guard handler passed 256 status pairs")


if __name__ == "__main__":
    main()
