#include "sdkconfig.h"
#ifdef CONFIG_FEMTOCHESS_JIT_REGIONS
#include "esp_cache.h"
#include "hal/cache_ll.h"
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include "arenas.h"

__attribute__((section(".noinit.jit"), aligned(128))) uint8_t femto_traces[sizeof femto_traces];
__attribute__((section(".ext_ram_noinit.jit"), aligned(128))) uint8_t femto_regions[sizeof femto_regions];

static bool contains(const uint8_t *base, size_t capacity, uintptr_t p, size_t span)
{
    return span <= capacity && p - (uintptr_t)base <= capacity - span;
}

// The publisher owns all these cache lines exclusively. The instruction
// view is read-only. Complete the uncached stores before invalidation.
bool femto_publish_code(void *address, const void *source, size_t length)
{
    const uintptr_t p = (uintptr_t)address;
    if (!length || (p & 63) || (length & 3)) {
        return false;
    }
    const size_t span = (length + 63) & ~(size_t)63;
    if (span < length || (!contains(femto_traces, sizeof femto_traces, p, span) &&
                          !contains(femto_regions, sizeof femto_regions, p, span))) {
        return false;
    }
    memcpy((void *)CACHE_LL_L2MEM_NON_CACHE_ADDR(p), source, length);
    __asm__ volatile ("fence rw,rw" ::: "memory");
    const int invalidate = ESP_CACHE_MSYNC_FLAG_DIR_M2C;
    return esp_cache_msync(address, span, invalidate | ESP_CACHE_MSYNC_FLAG_TYPE_DATA) == ESP_OK &&
           memcmp(address, source, length) == 0 &&
           esp_cache_msync(address, span, invalidate | ESP_CACHE_MSYNC_FLAG_TYPE_INST) == ESP_OK;
}
#endif
