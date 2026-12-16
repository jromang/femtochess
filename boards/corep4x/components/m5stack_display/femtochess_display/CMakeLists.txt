# FemtoChess's thin C interface to the CoreP4X's screen (shim.c): the LCD and the touch panel set
# up as M5Stack's factory firmware does, with M5Stack's drivers esp_lcd_st7102 and
# esp_lcd_touch_cst3xx (beside this component, Apache-2.0) and Espressif's esp_lcd_touch (from
# Espressif's registry, Apache-2.0: idf_component.yml).
idf_component_register(
    SRCS
        "shim.c"
    PRIV_REQUIRES
        esp_lcd
        esp_lcd_st7102
        esp_lcd_touch_cst3xx
        esp_hw_support
        esp_driver_gpio
        esp_driver_i2c
        freertos
)
