/*
 * An empty `esp_bt.h`, for esp-idf-sys's bindings only.
 *
 * `esp_bt.h` is the Bluetooth controller's header: ESP-IDF v6.1 has one for each chip with a radio
 * (`components/bt/include/<chip>/include/`), none for the ESP32-P4, which has no radio (its
 * Bluetooth controller is the C6 module's, through ESP-Hosted). esp-idf-sys 0.39's bindings header
 * includes it whenever `CONFIG_BT_ENABLED` is set (`src/include/esp-idf/bindings.h`), so its
 * bindings would not build with NimBLE on: this file stands in for it. It declares nothing: the
 * firmware's Rust calls no controller function, only our shim (`shim.c`), and ESP-IDF's own
 * sources include `esp_bt.h` only with a controller (`CONFIG_BT_CONTROLLER_ENABLED`, off here).
 *
 * This folder is the component's public include folder, so that the bindings' compilation sees it;
 * the components that see it are those that require this one: none but esp-idf-sys's own.
 */
#pragma once
