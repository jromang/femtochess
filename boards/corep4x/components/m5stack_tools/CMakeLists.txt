# Two of the tools of M5Stack's factory firmware for the CoreP4X
# (github.com/m5stack/M5CoreP4X-UserDemo, components/otool_esp_component, MIT, see each LICENSE),
# as published, and FemtoChess's thin C interface to them (shim.cpp):
# - otool_i2c_bus: i2c_bus_tools, the internal I2C bus (espressif/i2c_bus, Apache-2.0, from
#   Espressif's registry, the version the factory firmware locks: idf_component.yml);
# - otool_ic_rx8130: rx8130_tools, the RX8130CE clock.
# Their own CMakeLists.txt are fragments of the factory firmware's otool_esp_component, which
# this component replaces for these two tools only.
idf_component_register(
    SRCS
        "otool_i2c_bus/i2c_bus_tools.cpp"
        "otool_ic_rx8130/rx8130_tools.cpp"
        "shim.cpp"
    PRIV_INCLUDE_DIRS
        "otool_i2c_bus/include"
        "otool_ic_rx8130/include"
    PRIV_REQUIRES
        esp_driver_i2c
        esp_driver_gpio
        espressif__i2c_bus
)
