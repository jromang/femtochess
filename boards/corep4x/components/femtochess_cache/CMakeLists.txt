idf_component_register(SRCS "arbiter.c" PRIV_REQUIRES esp_hw_support hal)

if(BOOTLOADER_BUILD)
    return()
endif()
if(NOT CONFIG_IDF_TARGET_ESP32P4 OR CONFIG_ESP32P4_REV_MIN_FULL LESS 300 OR
   CONFIG_FREERTOS_UNICORE OR NOT CONFIG_ESP_SYSTEM_HW_STACK_GUARD OR CONFIG_RISCV_USER_MODE_TRAPS)
    message(FATAL_ERROR "Review the cache workaround for this CPU and interrupt configuration")
endif()

# ESP-IDF 6.1.1 has no hooks for the arbiter or the shared interrupt.
# Specialize build-local copies, in their original component and with
# the same basename (IDF linker fragments depend on the object names).
function(adapt component file hash)
    idf_component_get_property(lib ${component} COMPONENT_LIB)
    set(original "${IDF_PATH}/components/${component}/${file}")
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${original}")
    file(SHA256 "${original}" digest)
    if(NOT digest STREQUAL hash)
        message(FATAL_ERROR "Review the ESP-IDF #19369 backport for ${original}")
    endif()
    file(READ "${original}" source)
    cmake_language(CALL "adapt_${component}" source)
    get_filename_component(name "${file}" NAME)
    set(output "${CMAKE_CURRENT_BINARY_DIR}/${name}")
    file(WRITE "${output}" "${source}")
    set_source_files_properties("${original}" TARGET_DIRECTORY ${lib} PROPERTIES HEADER_FILE_ONLY TRUE)
    target_include_directories(${lib} PRIVATE "${CMAKE_CURRENT_LIST_DIR}")
    target_sources(${lib} PRIVATE "${output}")
endfunction()

macro(adapt_hal src)
    string(REPLACE
        "cache_ll_preload_set_strategy(CACHE_LL_LEVEL_ALL, CACHE_TYPE_ALL, CACHE_LL_ID_ALL, CACHE_LL_PRELOAD_ARBITRARY);"
        "cache_ll_preload_set_strategy(2, CACHE_TYPE_ALL, CACHE_LL_ID_ALL, CACHE_LL_PRELOAD_ARBITRARY);
    cache_ll_preload_set_strategy(1, CACHE_TYPE_INSTRUCTION, CACHE_LL_ID_ALL, CACHE_LL_PRELOAD_ARBITRARY);
    cache_ll_preload_set_strategy(1, CACHE_TYPE_DATA, CACHE_LL_ID_ALL, CACHE_LL_PRELOAD_UNTIL_FETCH_DONE);"
        ${src} "${${src}}")
endmacro()

macro(adapt_esp_system src)
    if(file STREQUAL "debug_assist.c")
        string(PREPEND ${src} "#include \"arbiter.h\"\n")
        string(REPLACE "assist_debug_hal_sp_int_enable(core_id);"
            "assist_debug_hal_sp_int_enable(core_id);\n    femto_monitor_enable(core_id);"
            ${src} "${${src}}")
    else()
        # Interrupts can be masked while one core waits on the other.
        # Space out all eight polling loops as in the upstream IPC patch.
        string(REGEX REPLACE "(while \\(esp_ipc_isr_stall_args.func != NULL\\)|while \\(!esp_ipc_isr_[a-z]+_fl\\)) [{}][}];?"
            "\\1 { portNOP(); portNOP(); }" ${src} "${${src}}")
        string(REGEX MATCHALL "portNOP\\(\\)" nops "${${src}}")
        list(LENGTH nops count)
        if(NOT count EQUAL 16)
            message(FATAL_ERROR "Unexpected IPC wait loops")
        endif()
    endif()
endmacro()

macro(adapt_riscv src)
    string(REPLACE "#define ASTDBG_ISR _panic_handler" "#define ASTDBG_ISR _assist_debug_handler"
        ${src} "${${src}}")
    string(APPEND ${src} "\n#include \"stall.S.inc\"\n")
endmacro()

macro(adapt_esp_hw_support src)
    string(PREPEND ${src} "#include \"arbiter.h\"\n")
    string(REPLACE "rng_ll_enable();\n    }\n#endif\n}"
        "rng_ll_enable();\n    }\n#endif\n    femto_monitor_restore();\n}" ${src} "${${src}}")
    # 6.1.1 has two paths for stalling CPU1 during light sleep.
    string(REPLACE "#if CONFIG_PM_ESP_SLEEP_POWER_DOWN_CPU && SOC_PM_CPU_RETENTION_BY_SW\n    sleep_smp_cpu_sleep_prepare();"
        "    femto_cache_sleep_prepare();\n#if CONFIG_PM_ESP_SLEEP_POWER_DOWN_CPU && SOC_PM_CPU_RETENTION_BY_SW\n    sleep_smp_cpu_sleep_prepare();"
        ${src} "${${src}}")
    string(REPLACE "esp_int_wdt_livelock_workaround(true);\n#endif\n#endif\n#endif"
        "esp_int_wdt_livelock_workaround(true);\n#endif\n#endif\n    femto_cache_sleep_restore();\n#endif"
        ${src} "${${src}}")
endmacro()

adapt(hal cache_hal.c d0310302b782ba88228cbe3a2b74485f3ca96954c76ac0ace531a4cab8444c35)
if(CONFIG_CACHE_ARBITER_LIVELOCK_FIX)
    adapt(esp_system debug_assist.c 1736b19adbca792c586e7f6df677d17d87d147ac11012c0dff36e42346cc23cc)
    adapt(esp_system port/esp_ipc_isr.c ee03a46dd7f176880db49dee50508cdb45abfcd3a3003c526004515709212901)
    adapt(riscv vectors_clic.S 366d5809188ab70e7b5534ef247ebaa9c32f197549c4d2c3199b3c38b26c6208)
    adapt(esp_hw_support sleep_modes.c 3b2cb3b5ae796bfde8a949e007e9d2d565f86d3b34f6553133e4a7176deef623)
endif()
