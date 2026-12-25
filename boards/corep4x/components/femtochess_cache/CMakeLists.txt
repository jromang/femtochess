idf_component_register(SRCS "arbiter.c" PRIV_REQUIRES esp_hw_support hal)

if(BOOTLOADER_BUILD)
    return()
endif()
if(NOT CONFIG_IDF_TARGET_ESP32P4 OR CONFIG_ESP32P4_REV_MIN_FULL LESS 300 OR
   CONFIG_FREERTOS_UNICORE OR NOT CONFIG_ESP_SYSTEM_HW_STACK_GUARD OR CONFIG_RISCV_USER_MODE_TRAPS)
    message(FATAL_ERROR "Review the cache workaround for this CPU and interrupt configuration")
endif()

# ESP-IDF 6.1.1 has no hooks for the arbiter or the shared interrupt.
include("${CMAKE_CURRENT_LIST_DIR}/../../patches/apply.cmake")
femtochess_idf_replace_sources(0001-hal-start-l1-data-cache-on-strategy-0.patch "${CMAKE_CURRENT_LIST_DIR}")
if(CONFIG_CACHE_ARBITER_LIVELOCK_FIX)
    femtochess_idf_replace_sources(0002-detect-and-break-cache-stalls.patch "${CMAKE_CURRENT_LIST_DIR}")
endif()
