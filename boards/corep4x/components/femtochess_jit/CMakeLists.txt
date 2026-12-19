idf_component_register(SRCS "arenas.c" PRIV_REQUIRES esp_hw_support esp_mm WHOLE_ARCHIVE)

if(CONFIG_SPIRAM_ALLOW_NOINIT_SEG_EXTERNAL_MEMORY AND NOT BOOTLOADER_BUILD)
    # IDF has no public per-region hook. Specialize the two RAM ranges in
    # a build-local copy only. Pin the reviewed policy, including bootloader
    # compatibility and P4 errata. Never edit the SDK or patch a new version.
    idf_component_get_property(hw esp_hw_support COMPONENT_LIB)
    set(original "${IDF_PATH}/components/esp_hw_support/port/esp32p4/cpu_region_protect.c")
    file(SHA256 "${original}" digest)
    if(NOT digest STREQUAL "7fdd764f65a88c1cb97f4a05dd8a41c60301a7d7115e4f96853082a0a7ca1ed8")
        message(FATAL_ERROR "Review the PSRAM PMP layout for this IDF version")
    endif()
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${original}")
    file(READ "${original}" source)
    set(generated "${CMAKE_CURRENT_BINARY_DIR}/cpu_region_protect.c")
    if(NOT CONFIG_FEMTOCHESS_JIT_REGIONS)
        # IDF subtracts .ext_ram_noinit from available_psram_heap. Start
        # counting that heap after our static data even without a JIT.
        string(REPLACE "SOC_EXTRAM_LOW + available_psram_heap"
                       "(uintptr_t)&_ext_ram_noinit_end + available_psram_heap"
                       source "${source}")
        file(WRITE "${generated}" "extern int _ext_ram_noinit_end;\n${source}")
    else()
        string(FIND "${source}" "    // 5. IRAM and DRAM" start)
        string(FIND "${source}" "    // 7. I_Cache / D_Cache (flash)" end)
        if(start LESS 0 OR end LESS_EQUAL start)
            message(FATAL_ERROR "Missing IDF region boundaries")
        endif()
        string(SUBSTRING "${source}" 0 ${start} prefix)
        string(SUBSTRING "${source}" ${end} -1 suffix)
        file(WRITE "${generated}" "${prefix}\n#if CONFIG_ESP_SYSTEM_MEMPROT && CONFIG_ESP_SYSTEM_MEMPROT_PMP && !BOOTLOADER_BUILD\n#include \"${CMAKE_CURRENT_LIST_DIR}/jit_regions.h\"\n${suffix}")
    endif()
    get_target_property(sources ${hw} SOURCES)
    list(FILTER sources INCLUDE REGEX "cpu_region_protect[.]c$")
    list(LENGTH sources count)
    if(NOT count EQUAL 1)
        message(FATAL_ERROR "Expected one ESP-IDF region protection source")
    endif()
    set_source_files_properties("${original}" TARGET_DIRECTORY ${hw} PROPERTIES HEADER_FILE_ONLY TRUE)
    target_sources(${hw} PRIVATE "${generated}")
endif()
