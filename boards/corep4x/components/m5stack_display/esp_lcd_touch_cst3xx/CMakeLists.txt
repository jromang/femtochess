# Changed by FemtoChess: M5Stack's CMakeLists.txt also builds cst3530_update/ (the touch chip's
# firmware images and their updater), which FemtoChess does not take: it never updates the chip's
# firmware, and esp_lcd_touch_cst3xx.c does not use it. As published, but for those two lines:
#   idf_component_register(SRCS "esp_lcd_touch_cst3xx.c"
#                               "cst3530_update/esp_lcd_touch_cst3530_update.c"
#                          INCLUDE_DIRS "include" "cst3530_update/include"
#                          PRIV_INCLUDE_DIRS "cst3530_update"
#                          REQUIRES "esp_lcd" "esp_driver_i2c")
idf_component_register(SRCS "esp_lcd_touch_cst3xx.c"
                       INCLUDE_DIRS "include"
                       REQUIRES "esp_lcd" "esp_driver_i2c")
