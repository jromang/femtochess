/*
 * SPDX-FileCopyrightText: 2026 Espressif Systems (Shanghai) CO LTD
 * SPDX-License-Identifier: Apache-2.0
 * Adapted from cache-arbiter-livelock-last-4, vectors_clic.S, for
 * IDF 6.1.1 without user mode. Included by the application vector table.
 */
#include "arbiter.h"
    .section .exception_vectors.text, "ax"
    /*
     * Lightweight pre-dispatcher for ETS_ASSIST_DEBUG_INUM (level-triggered).
     * Assumes only DRAM0_EXCEPTION_MONITOR (livelock workaround) and, when
     * enabled, SP_SPILL (CONFIG_ESP_SYSTEM_HW_STACK_GUARD) are active on
     * ASSIST_DEBUG/BUS_MONITOR. If other level-triggered ASSIST_DEBUG interrupt
     * sources (e.g., AREA_DRAM0 or IRAM0_EXCEPTION_MONITOR) are ever enabled,
     * they must also be handled/cleared or forwarded here to avoid an interrupt storm.
     */
    .global _assist_debug_handler
    .type _assist_debug_handler, @function
    .balign 4
_assist_debug_handler:
    addi    sp, sp, -16
    sw      t0, 0(sp)
    sw      t1, 4(sp)
    sw      t2, 8(sp)
    sw      t3, 12(sp)

    /* Read Core 0 raw status and clear DRAM0 exception monitor if set */
    li      t2, ASSIST_DEBUG_CORE_0_INTR_RAW_REG
    lw      t0, 0(t2)
    li      t3, FEMTO_DRAM0_STALL
    and     t2, t0, t3
    beqz    t2, .Lassist_check_core1
    li      t2, ASSIST_DEBUG_CORE_0_INTR_CLR_REG
    li      t3, FEMTO_DRAM0_STALL
    sw      t3, 0(t2)

.Lassist_check_core1:
    /* Read Core 1 raw status and clear DRAM0 exception monitor if set */
    li      t2, ASSIST_DEBUG_CORE_1_INTR_RAW_REG
    lw      t1, 0(t2)
    li      t3, FEMTO_DRAM0_STALL
    and     t2, t1, t3
    beqz    t2, .Lassist_check_sp_spill
    li      t2, ASSIST_DEBUG_CORE_1_INTR_CLR_REG
    li      t3, FEMTO_DRAM0_STALL
    sw      t3, 0(t2)

.Lassist_check_sp_spill:
#if CONFIG_ESP_SYSTEM_HW_STACK_GUARD
    /* If either core triggered a hardware stack guard fault, hand off to _panic_handler */
    or      t0, t0, t1
    li      t3, (ASSIST_DEBUG_CORE_0_SP_SPILL_MIN_RAW | ASSIST_DEBUG_CORE_0_SP_SPILL_MAX_RAW)
    and     t2, t0, t3
    bnez    t2, .Lassist_to_panic
#endif /* CONFIG_ESP_SYSTEM_HW_STACK_GUARD */

    lw      t0, 0(sp)
    lw      t1, 4(sp)
    lw      t2, 8(sp)
    lw      t3, 12(sp)
    addi    sp, sp, 16
    mret

#if CONFIG_ESP_SYSTEM_HW_STACK_GUARD
.Lassist_to_panic:
    lw      t0, 0(sp)
    lw      t1, 4(sp)
    lw      t2, 8(sp)
    lw      t3, 12(sp)
    addi    sp, sp, 16
    j       _panic_handler
#endif /* CONFIG_ESP_SYSTEM_HW_STACK_GUARD */

    .size _assist_debug_handler, .-_assist_debug_handler
