/*
 * FemtoChess's thin C interface to ESP-Hosted (espressif/esp_hosted, Apache-2.0), for the
 * firmware's Rust (boards/corep4x/src/ffi/hosted.rs): the C6 module on SDIO slot 1, reset as M5Stack's
 * factory firmware resets it (github.com/m5stack/M5CoreP4X-UserDemo at 2bd4c443:
 * `m5_corep4_tool::esp_hosted_manual_reset()` in
 * `components/m5_corep4_component/m5_corep4_component.cpp`, run from `main/main.cpp` by
 * `start_esp_hosted_reset_task()` of `main/tools.cpp` once the L3B rail is on), the link to it,
 * and the versions of both sides.
 *
 * ESP-Hosted starts its side of the transport before `app_main()` (a constructor of its own,
 * `esp_hosted_host_init()`: the SDMMC host on slot 1, its tasks); nothing reaches the module until
 * the link is asked for, here or by `esp_wifi_init()`.
 *
 * Bluetooth LE (#51) goes over the same link: `esp_hosted_bt_controller_init()` and
 * `esp_hosted_bt_controller_enable()` on the module, then NimBLE on the host.
 */
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "driver/gpio.h"
#include "esp_err.h"
#include "esp_hosted.h"
#include "esp_hosted_transport_config.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"

/* `esp_hosted_manual_reset()`'s delays: the reset line held low 100 ms, then 1200 ms "for the
 * device to start completely". */
#define FC_HOSTED_RESET_LOW_MS 100
#define FC_HOSTED_RESET_START_MS 1200

/* The module's strings, each at most this long with its terminating zero. */
#define FC_HOSTED_TEXT 40

/*
 * Resets the module as `esp_hosted_manual_reset()` does: its reset line (ESP-Hosted's
 * configuration, CONFIG_ESP_HOSTED_SDIO_GPIO_RESET_SLAVE: GPIO 42) made an output, low 100 ms,
 * high, then 1200 ms for the module to start. `pin` gets the line's GPIO. The factory firmware
 * runs it in a task of its own at the boot; here it runs on the radio's thread.
 */
esp_err_t fc_hosted_reset(int *pin)
{
    gpio_pin_t reset_pin = {.port = NULL, .pin = 0};
    if (esp_hosted_transport_get_reset_config(&reset_pin) != ESP_TRANSPORT_OK) {
        return ESP_ERR_INVALID_STATE;
    }
    *pin = reset_pin.pin;
    if (reset_pin.pin == -1 || reset_pin.pin == 0) {
        return ESP_ERR_INVALID_ARG;
    }
    gpio_num_t gpio = (gpio_num_t)reset_pin.pin;
    esp_err_t err = gpio_reset_pin(gpio);
    if (err == ESP_OK) {
        err = gpio_set_direction(gpio, GPIO_MODE_OUTPUT);
    }
    if (err != ESP_OK) {
        return err;
    }
    gpio_set_level(gpio, 0);
    vTaskDelay(pdMS_TO_TICKS(FC_HOSTED_RESET_LOW_MS));
    gpio_set_level(gpio, 1);
    vTaskDelay(pdMS_TO_TICKS(FC_HOSTED_RESET_START_MS));
    return ESP_OK;
}

/*
 * Brings the link up: ESP-Hosted's `esp_hosted_connect_to_slave()`, which initialises the
 * module's SDIO card (resetting it if it does not answer, CONFIG_ESP_HOSTED_SLAVE_RESET_ONLY_IF_NECESSARY)
 * and waits for its first event, 20 s at most. It returns ESP_OK whether the module came or not:
 * the link is up when the module answers what comes next (`fc_hosted_module_version()`).
 */
esp_err_t fc_hosted_connect(void)
{
    return esp_hosted_connect_to_slave();
}

/* The host's ESP-Hosted version, the one built in. */
void fc_hosted_host_version(uint32_t *major, uint32_t *minor, uint32_t *patch)
{
    *major = ESP_HOSTED_VERSION_MAJOR_1;
    *minor = ESP_HOSTED_VERSION_MINOR_1;
    *patch = ESP_HOSTED_VERSION_PATCH_1;
}

/* The module's ESP-Hosted firmware version (an RPC: ESP_FAIL while the link is down). */
esp_err_t fc_hosted_module_version(uint32_t *major, uint32_t *minor, uint32_t *patch)
{
    esp_hosted_coprocessor_fwver_t version = {0};
    esp_err_t err = esp_hosted_get_coprocessor_fwversion(&version);
    if (err == ESP_OK) {
        *major = version.major1;
        *minor = version.minor1;
        *patch = version.patch1;
    }
    return err;
}

/* The module's chip (its id and ESP-IDF's target name, "esp32c6"); its firmware may not know the
 * request. */
esp_err_t fc_hosted_module_chip(uint32_t *chip_id, char *name, size_t len)
{
    memset(name, 0, len);
    return esp_hosted_get_cp_info(chip_id, name, len - 1);
}

/* The module's firmware: its project's name, its version, the ESP-IDF it was built with and when;
 * each of `FC_HOSTED_TEXT` bytes. Its firmware may not know the request. */
esp_err_t fc_hosted_module_app(char *project, char *version, char *idf, char *built)
{
    esp_hosted_app_desc_t app;
    memset(&app, 0, sizeof(app));
    esp_err_t err = esp_hosted_get_coprocessor_app_desc(&app);
    if (err != ESP_OK) {
        return err;
    }
    snprintf(project, FC_HOSTED_TEXT, "%.*s", (int)sizeof(app.project_name), app.project_name);
    snprintf(version, FC_HOSTED_TEXT, "%.*s", (int)sizeof(app.version), app.version);
    snprintf(idf, FC_HOSTED_TEXT, "%.*s", (int)sizeof(app.idf_ver), app.idf_ver);
    snprintf(built, FC_HOSTED_TEXT, "%.*s %.*s", (int)sizeof(app.date), app.date, (int)sizeof(app.time),
             app.time);
    return ESP_OK;
}
