#include "esp_cache.h"
#include "esp_ipc.h"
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

// FENCE.I is local to the executing hart. IDF pins each IPC task to its
// requested core. Do this before sharing the immutable mapping so that
// a task can enter either generation on either core without another fence.
static void sync_fetch(void *unused)
{
    (void)unused;
    __asm__ volatile ("fence.i" ::: "memory");
}

// The publisher owns all these cache lines exclusively. The instruction
// view is read-only. Complete the uncached stores before invalidation.
bool femto_publish_code_both_cores(void *address, const void *source, size_t length)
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
    if (esp_cache_msync(address, span, invalidate | ESP_CACHE_MSYNC_FLAG_TYPE_DATA) != ESP_OK ||
        memcmp(address, source, length) != 0 ||
        esp_cache_msync(address, span, invalidate | ESP_CACHE_MSYNC_FLAG_TYPE_INST) != ESP_OK) {
        return false;
    }
    __asm__ volatile ("fence rw,rw" ::: "memory");
    return esp_ipc_call_blocking(0, sync_fetch, NULL) == ESP_OK &&
           esp_ipc_call_blocking(1, sync_fetch, NULL) == ESP_OK;
}

// Called exclusively by the diagnostic firmware on the engine task.
// Count both cores, including the V5 worker, resetting the saturating counters at each phase.
#include "soc/cache_reg.h"
#include "soc/soc.h"
uint32_t femto_bench_l2_bytes(void)
{
    return CONFIG_CACHE_L2_CACHE_SIZE;
}

void femto_bench_cache_sample(uint64_t out[15], bool start)
{
    if (start) {
        REG_SET_BIT(CACHE_L2_CACHE_ACS_CNT_CTRL_REG,
                    CACHE_L2_IBUS1_CNT_CLR | CACHE_L2_DBUS1_CNT_CLR);
        REG_SET_BIT(CACHE_L1_CACHE_ACS_CNT_CTRL_REG,
                    CACHE_L1_IBUS0_CNT_CLR | CACHE_L1_IBUS1_CNT_CLR |
                    CACHE_L1_DBUS0_CNT_CLR | CACHE_L1_DBUS1_CNT_CLR);
    }
    REG_SET_BIT(CACHE_L1_CACHE_ACS_CNT_CTRL_REG,
                CACHE_L1_IBUS0_CNT_ENA | CACHE_L1_IBUS1_CNT_ENA |
                CACHE_L1_DBUS0_CNT_ENA | CACHE_L1_DBUS1_CNT_ENA);
    REG_SET_BIT(CACHE_L2_CACHE_ACS_CNT_CTRL_REG,
                CACHE_L2_IBUS1_CNT_ENA | CACHE_L2_DBUS1_CNT_ENA);
    // Retry if the low word rolled over between the two high reads.
    uint32_t high, low, check;
    do {
        __asm__ volatile ("rdcycleh %0" : "=r"(high));
        __asm__ volatile ("rdcycle %0" : "=r"(low));
        __asm__ volatile ("rdcycleh %0" : "=r"(check));
    } while (high != check);
    out[0] = ((uint64_t)high << 32) | low;
    out[1] = REG_READ(CACHE_L1_IBUS0_ACS_MISS_CNT_REG);
    out[2] = REG_READ(CACHE_L1_IBUS1_ACS_MISS_CNT_REG);
    out[3] = REG_READ(CACHE_L1_DBUS0_ACS_MISS_CNT_REG);
    out[4] = REG_READ(CACHE_L1_DBUS1_ACS_MISS_CNT_REG);
    // The engine runs on core 1. The raw miss counter and requests
    // to the next level have different units on this board.
    out[5] = REG_READ(CACHE_L1_IBUS1_ACS_HIT_CNT_REG);
    out[6] = REG_READ(CACHE_L1_IBUS1_ACS_CONFLICT_CNT_REG);
    out[7] = REG_READ(CACHE_L1_IBUS1_ACS_NXTLVL_RD_CNT_REG);
    out[8] = REG_READ(CACHE_L2_IBUS1_ACS_HIT_CNT_REG);
    out[9] = REG_READ(CACHE_L2_IBUS1_ACS_MISS_CNT_REG);
    out[10] = REG_READ(CACHE_L2_IBUS1_ACS_NXTLVL_RD_CNT_REG);
    out[11] = REG_READ(CACHE_L1_DBUS1_ACS_NXTLVL_RD_CNT_REG);
    out[12] = REG_READ(CACHE_L1_DBUS1_ACS_NXTLVL_WR_CNT_REG);
    out[13] = REG_READ(CACHE_L2_DBUS1_ACS_NXTLVL_RD_CNT_REG);
    out[14] = REG_READ(CACHE_L2_DBUS1_ACS_NXTLVL_WR_CNT_REG);
}
