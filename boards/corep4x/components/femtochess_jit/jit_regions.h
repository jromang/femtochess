// Included in IDF 6.1.1's P4 v3 application PMP setup on both cores.
// Only the two reserved ranges have executable cached views and writable
// uncached views. No writable instruction mapping is needed for either.
#if !CONFIG_ESP_SYSTEM_MEMPROT_PMP || CONFIG_ESP32P4_REV_MIN_FULL < 300 || BOOTLOADER_BUILD
#error "Unsupported JIT memory layout"
#endif
    (void)RWX;
    extern int _iram_text_end, _instruction_reserved_end, _rodata_reserved_end;
#include "arenas.h"
    extern int _ext_ram_noinit_end;
    const uint32_t page_aligned_irom_resv_end = ALIGN_UP_TO_MMU_PAGE_SIZE((uint32_t)(&_instruction_reserved_end));
    const uint32_t page_aligned_drom_resv_end = ALIGN_UP_TO_MMU_PAGE_SIZE((uint32_t)(&_rodata_reserved_end));

    // Keep IDF's IRAM RX and ordinary DRAM RW on both views.
    ESP_FAULT_ASSERT((uintptr_t)femto_traces >= (uintptr_t)&_iram_text_end &&
                     (uintptr_t)(femto_traces + sizeof femto_traces) <= SOC_DRAM_HIGH);
    PMP_ENTRY_SET_CACHED_AND_UNCACHED(4, 9, SOC_IRAM_LOW, NONE);
    PMP_ENTRY_SET_CACHED_AND_UNCACHED(5, 10, (uintptr_t)&_iram_text_end, PMP_TOR | RX);
    PMP_RESET_AND_ENTRY_SET(6, (uintptr_t)femto_traces, PMP_TOR | RW);
    PMP_RESET_AND_ENTRY_SET(7, (uintptr_t)(femto_traces + sizeof femto_traces), PMP_TOR | RX);
    PMP_RESET_AND_ENTRY_SET(8, SOC_DRAM_HIGH, PMP_TOR | RW);
    PMP_RESET_AND_ENTRY_SET(11, CACHE_LL_L2MEM_NON_CACHE_ADDR(SOC_DRAM_HIGH), PMP_TOR | RW);

    // .ext_ram_noinit is the first section and excluded from IDF's heap
    // size. Restored data follows the JIT in RW, non-executable PSRAM.
    // Keep entries 15 and 27 for the bootloader, 16 as a lower bound.
    const uintptr_t code_end = (uintptr_t)(femto_regions + sizeof femto_regions);
    const uintptr_t heap_start = (uintptr_t)&_ext_ram_noinit_end;
    const uintptr_t heap_end = ALIGN_UP(heap_start + esp_psram_get_heap_size_to_protect(), SOC_CPU_PMP_REGION_GRANULARITY);
    ESP_FAULT_ASSERT((uintptr_t)femto_regions == SOC_EXTRAM_LOW &&
                     code_end <= heap_start &&
                     heap_start < heap_end && heap_end <= SOC_EXTRAM_HIGH);
    PMP_ENTRY_CFG_RESET(18);
    PMP_ENTRY_CFG_RESET(19);
    PMP_ENTRY_CFG_RESET(22);
    PMP_ENTRY_SET_CACHED_AND_UNCACHED(12, 16, SOC_EXTRAM_LOW, NONE);
    PMP_RESET_AND_ENTRY_SET(13, code_end, PMP_TOR | RX);
    PMP_ENTRY_SET_CACHED_AND_UNCACHED(14, 17, heap_end, PMP_TOR | RW);
