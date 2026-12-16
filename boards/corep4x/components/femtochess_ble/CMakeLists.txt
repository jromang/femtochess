# FemtoChess's thin C interface to NimBLE (shim.c), ESP-IDF's Bluetooth LE host (its `bt`
# component, host only: the ESP32-P4 has no radio), over the C6 module's controller through
# ESP-Hosted's HCI transport (espressif/esp_hosted, Apache-2.0, from Espressif's registry:
# Cargo.toml's extra_components): the Pegasus emulation's GATT service and advertising, and the
# Chessnut boards as a central.
#
# `bindgen/esp_bt.h` is only there for esp-idf-sys's bindings (see that file); nothing compiled
# here includes it.
idf_component_register(
    SRCS
        "shim.c"
    INCLUDE_DIRS
        "bindgen"
    PRIV_REQUIRES
        bt
        freertos
        log
        espressif__esp_hosted
)
