# FemtoChess's thin C interface to the CoreP4X's sound (shim.c): the ES8311 codec's DAC over I2S,
# set up as M5Stack's factory firmware does, with Espressif's esp_codec_dev (from Espressif's
# registry, Apache-2.0: idf_component.yml).
idf_component_register(
    SRCS
        "shim.c"
    PRIV_REQUIRES
        esp_driver_i2c
        esp_driver_i2s
        espressif__esp_codec_dev
)
