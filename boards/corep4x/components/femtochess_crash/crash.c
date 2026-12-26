// SPDX-License-Identifier: GPL-3.0-or-later
// See crash.h.
#include "crash.h"

#include "esp_attr.h"
#include "esp_private/panic_internal.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"

/* In the low-power memory: the caches do not hold it, so what is written there needs no flush
 * before the reset, and the bootloader does not use it. */
static RTC_NOINIT_ATTR uint32_t s_memory[256];

static fc_crash_handler_t s_handler;

uint8_t *fc_crash_memory(size_t size)
{
    return size <= sizeof(s_memory) ? (uint8_t *)s_memory : NULL;
}

void fc_crash_on_fault(fc_crash_handler_t handler)
{
    s_handler = handler;
}

void __real_esp_panic_handler(panic_info_t *info);

void __wrap_esp_panic_handler(panic_info_t *info)
{
    fc_crash_handler_t handler = s_handler;
    // A fault in the handler comes back here: the second time, only ESP-IDF's own runs.
    s_handler = NULL;
    if (handler) {
        const char *reason = g_panic_abort ? g_panic_abort_details : info->reason;
        handler(pcTaskGetName(NULL), (uint32_t)info->addr, reason);
    }
    __real_esp_panic_handler(info);
}
