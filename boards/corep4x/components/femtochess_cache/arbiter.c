// SPDX-FileCopyrightText: 2026 Espressif Systems (Shanghai) CO LTD
// SPDX-License-Identifier: Apache-2.0
// Adapted for IDF 6.1.1 from Espressif's cache-arbiter-livelock-last-4.
// Only the L1 data arbiter changes. Keep both the DBUS timeout and
// the stack guard, which shares the interrupt, enabled.
#include "sdkconfig.h"
#include "esp_attr.h"
#include "esp_private/periph_ctrl.h"
#include "hal/cache_ll.h"
#include "hal/assist_debug_ll.h"
#include "arbiter.h"

#if CONFIG_CACHE_ARBITER_LIVELOCK_FIX
#define WINDOW_REG ASSIST_DEBUG_CORE_X_IRAM0_DRAM0_EXCEPTION_MONITOR_0_REG
#define COUNT_REG ASSIST_DEBUG_CORE_X_IRAM0_DRAM0_EXCEPTION_MONITOR_1_REG
#define LIMIT CONFIG_CACHE_LIVELOCK_BUS_MONITOR_LIMIT_CYCLES

// Trigger only if no access completes for the entire observation window.
// IDF calls this on each CPU before enabling its ASSIST_DEBUG interrupt.
void IRAM_ATTR femto_monitor_enable(uint32_t core)
{
    REG_SET_FIELD(WINDOW_REG, ASSIST_DEBUG_CORE_X_IRAM0_DRAM0_LIMIT_CYCLE_0, LIMIT);
    REG_SET_FIELD(COUNT_REG, ASSIST_DEBUG_CORE_X_IRAM0_DRAM0_LIMIT_CYCLE_1, 0);
    REG_WRITE(core ? ASSIST_DEBUG_CORE_1_INTR_CLR_REG : ASSIST_DEBUG_CORE_0_INTR_CLR_REG,
              FEMTO_DRAM0_STALL);
    REG_SET_BIT(core ? ASSIST_DEBUG_CORE_1_INTR_ENA_REG : ASSIST_DEBUG_CORE_0_INTR_ENA_REG,
                FEMTO_DRAM0_STALL);
    REG_SET_BIT(core ? ASSIST_DEBUG_CORE_1_INTR_RLS_REG : ASSIST_DEBUG_CORE_0_INTR_RLS_REG,
                FEMTO_DRAM0_STALL);
}

static bool IRAM_ATTR monitors_ready(void)
{
    return REG_GET_FIELD(WINDOW_REG, ASSIST_DEBUG_CORE_X_IRAM0_DRAM0_LIMIT_CYCLE_0) == LIMIT
        && REG_GET_FIELD(COUNT_REG, ASSIST_DEBUG_CORE_X_IRAM0_DRAM0_LIMIT_CYCLE_1) == 0
        && (REG_READ(ASSIST_DEBUG_CORE_0_INTR_ENA_REG) & REG_READ(ASSIST_DEBUG_CORE_1_INTR_ENA_REG)
          & REG_READ(ASSIST_DEBUG_CORE_0_INTR_RLS_REG) & REG_READ(ASSIST_DEBUG_CORE_1_INTR_RLS_REG)
          & FEMTO_DRAM0_STALL);
}

static cache_ll_preload_strategy_t saved;

void IRAM_ATTR femto_cache_sleep_prepare(void)
{
    saved = CACHE.l1_dcache_ctrl.l1_dcache_undef_op;
    CACHE.l1_dcache_ctrl.l1_dcache_undef_op = CACHE_LL_PRELOAD_UNTIL_FETCH_DONE;
}

void IRAM_ATTR femto_monitor_restore(void)
{
    PERIPH_RCC_ATOMIC() {
        for (unsigned core = 0; core < SOC_CPU_CORES_NUM; ++core) {
            assist_debug_ll_enable_bus_clock(core, true);
        }
    }
    for (unsigned core = 0; core < SOC_CPU_CORES_NUM; ++core) {
        femto_monitor_enable(core);
    }
}

void IRAM_ATTR femto_cache_sleep_restore(void)
{
    if (monitors_ready()) {
        CACHE.l1_dcache_ctrl.l1_dcache_undef_op = saved;
    }
}
#endif

// IDF 6.1.1 lacks ESP_PRE_APP_MAIN_HANDLER_REGISTER. Called once from
// the main task after FreeRTOS startup, before any application workers.
int femto_cache_start(void)
{
    if (CACHE.l1_dcache_ctrl.l1_dcache_undef_op != CACHE_LL_PRELOAD_UNTIL_FETCH_DONE) {
        CACHE.l1_dcache_ctrl.l1_dcache_undef_op = CACHE_LL_PRELOAD_UNTIL_FETCH_DONE;
        return -1;
    }
#if CONFIG_CACHE_ARBITER_LIVELOCK_FIX
    if (monitors_ready()) {
        CACHE.l1_dcache_ctrl.l1_dcache_undef_op = CACHE_LL_PRELOAD_ARBITRARY;
    }
#endif
    return CACHE.l1_dcache_ctrl.l1_dcache_undef_op;
}
