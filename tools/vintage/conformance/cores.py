"""The processors record.py knows."""

from hitachi4 import HMCS44, HMCS46, HMCS400
from risc import ARM_CORE, SPARC
from small import AVR, COSMAC, F8, HD6301, MCS48, Z8
from wide import H8_CORE, H8S_CORE, T11_CORE

CORES = {
    core.name: core
    for core in (
        *(HD6301, MCS48, F8, AVR, Z8, COSMAC, HMCS44, HMCS46, HMCS400),
        *(T11_CORE, H8_CORE, H8S_CORE, ARM_CORE, SPARC),
    )
}
