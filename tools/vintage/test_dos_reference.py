"""Reference PC startup without DOS binaries."""

import pytest
from dos_reference import startup


def test_guest_commands_only() -> None:
    config = b"[cpu]\ncycles=auto\n[autoexec]\r\nmount c .\r\nc:\r\npause >nul\r\nset X=1\r\nchess /X\r\n"
    assert startup(config).splitlines()[2:] == [b"set X=1", b"chess /X"]


@pytest.mark.parametrize(
    "config",
    [b"", b"[autoexec]\nmount c /\nc:\nchess", b"[autoexec]\nmount c .\nc:\nchess >save"],
)
def test_rejects_unexpected_startup(config: bytes) -> None:
    with pytest.raises(ValueError):
        startup(config)
