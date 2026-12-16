# M5Stack's drivers for the CoreP4X's power management chip and I/O expander, as published (MIT,
# see each LICENSE), and FemtoChess's thin C interface to them (shim.cpp):
# - M5PM1/src: github.com/m5stack/M5PM1, commit 315d2899c863ae34b59197392b9f4c59490751ef (1.0.7);
# - M5IOE1/src: github.com/m5stack/M5IOE1, commit 8401119bf171cb8f906fbe22e7490989077bbee8 (1.0.9).
# Their own CMakeLists.txt also require espressif/i2c_bus, for a bus mode the firmware does not use
# (it hands them ESP-IDF's I2C master bus): this component builds their sources without it.
idf_component_register(
    SRCS
        "M5PM1/src/M5PM1.cpp"
        "M5IOE1/src/M5IOE1.cpp"
        "shim.cpp"
    PRIV_INCLUDE_DIRS
        "M5PM1/src"
        "M5IOE1/src"
    PRIV_REQUIRES
        esp_driver_i2c
        esp_driver_gpio
        esp_rom
        esp_timer
)

# Every I2C transaction of theirs with a timeout (i2c_timeouts.h).
target_compile_options(${COMPONENT_LIB} PRIVATE
    "-include" "${CMAKE_CURRENT_LIST_DIR}/i2c_timeouts.h")
