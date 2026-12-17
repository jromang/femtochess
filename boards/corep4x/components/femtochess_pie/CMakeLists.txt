# FemtoChess's int8 kernels for Maia-3 in int8 (#155), in assembly: the panel product of crates/nn's
# int8 module on the ESP32-P4's PIE (int8_panel.S), the quantization of a row and the
# dequantization of a panel around it on the FPU (int8_scale.S); and the core's cycle counter for
# their timing (cycles.c). ESP-IDF builds every component for this chip with the PIE and the
# hardware loops on (-march=..._xesploop_xespv, components/soc/project_include.cmake), as ESP-DL's
# kernels are built: nothing to add here. The firmware's Rust reaches them in src/pie.rs.
idf_component_register(
    SRCS
        "int8_panel.S"
        "int8_scale.S"
        "cycles.c"
    PRIV_REQUIRES
        esp_hw_support
)
