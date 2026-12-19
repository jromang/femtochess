// SPDX-FileCopyrightText: 2026 Espressif Systems (Shanghai) CO LTD
// SPDX-License-Identifier: Apache-2.0
// P4 v3 backport of cache-arbiter-livelock-last-4 (ESP-IDF #19369).
#pragma once
#include "soc/assist_debug_reg.h"

// IDF 6.1.1 has the window registers, but omits bit 11 in the two
// cores' DRAM0 ENA, RLS, RAW and CLR register definitions.
#define FEMTO_DRAM0_STALL (1 << 11)

#ifndef __ASSEMBLER__
#include <stdint.h>
void femto_monitor_enable(uint32_t core);
void femto_monitor_restore(void);
void femto_cache_sleep_prepare(void);
void femto_cache_sleep_restore(void);
int femto_cache_start(void);
#endif
