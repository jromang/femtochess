# FemtoChess's flasher (#58): the firmware's new image, read into PSRAM and checked by the Rust
# (src/install.rs), written over the application's partition `factory` from internal RAM with
# ESP-IDF's flash driver, the interrupts off and the other core stalled, then the chip restarted
# (flasher.c's header says how and why). prepare.c runs while the system does, flasher.c after:
# linker.lf places flasher.c in IRAM (its code) and DRAM (its data). No jump tables (they would be
# read from the flash) and no loops turned into calls to memcpy or memset (outside IRAM).
idf_component_register(
    SRCS
        "prepare.c"
        "flasher.c"
    PRIV_REQUIRES
        bootloader_support
        esp_app_format
        spi_flash
        esp_partition
        esp_mm
        esp_hw_support
        esp_hal_wdt
        esp_hal_dma
        esp_hal_mspi
        esp_hal_systimer
        esp_hal_usb
        esp_timer
        esp_rom
        hal
        soc
        heap
        freertos
        log
    LDFRAGMENTS
        "linker.lf"
)
target_compile_options(${COMPONENT_LIB} PRIVATE -fno-jump-tables -fno-tree-loop-distribute-patterns)
