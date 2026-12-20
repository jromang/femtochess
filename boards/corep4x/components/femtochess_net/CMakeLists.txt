# FemtoChess's thin C interface to ESP-Hosted (shim.c), for the C6 module on the CoreP4X's SDIO
# slot 1: its reset as M5Stack's factory firmware does it, the link to it, and the versions of both
# sides. ESP-Hosted itself (espressif/esp_hosted, Apache-2.0) comes from Espressif's registry
# (Cargo.toml's extra_components).
idf_component_register(
    SRCS
        "shim.c"
        "ethernet.c"
    PRIV_REQUIRES
        esp_eth
        esp_event
        esp_netif
        esp_driver_gpio
        freertos
        espressif__esp_hosted
)
