# FemtoChess's engine kernels, in assembly: for Maia-3 in int8 (#155), the panel product of
# crates/nn's int8 module on the ESP32-P4's PIE (int8_panel.S), the quantization of a row and the
# dequantization of a panel around it on the FPU (int8_scale.S); for Gaia's network P4-B (#83),
# gaiachess's accumulator rows (gaia_rows.S) and its output, the pairwise product and the head
# (gaia_head.S), on the PIE; and the core's cycle counter for their timing (cycles.c). ESP-IDF
# builds every component for this chip with the PIE and the hardware loops on
# (-march=..._xesploop_xespv, components/soc/project_include.cmake), as ESP-DL's kernels are built,
# and the bit-manipulation extensions (rv32imafcb, from v6.1.1), which gaia_head.S uses: nothing
# to add here. The firmware's Rust reaches them in src/pie.rs.
idf_component_register(
    SRCS
        "int8_panel.S"
        "int8_scale.S"
        "gaia_rows.S"
        "gaia_head.S"
        "cycles.c"
    PRIV_REQUIRES
        esp_hw_support
)
