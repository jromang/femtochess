/*
 * The calling core's cycle counter, for the firmware's Rust (boards/corep4x/src/pie_check.rs):
 * ESP-IDF's esp_cpu_get_cycle_count() is an inline function, which bindgen does not bind.
 */
#include <stdint.h>

#include "esp_cpu.h"

uint32_t femtochess_pie_cycles(void)
{
    return esp_cpu_get_cycle_count();
}
