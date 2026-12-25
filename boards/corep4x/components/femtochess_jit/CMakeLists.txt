idf_component_register(SRCS "arenas.c" PRIV_REQUIRES esp_hw_support esp_mm WHOLE_ARCHIVE)

if(NOT BOOTLOADER_BUILD)
    if(NOT CONFIG_FEMTOCHESS_JIT_REGIONS)
        message(FATAL_ERROR "CoreP4X requires protected SRAM and PSRAM for the vintage JIT")
    endif()
    # IDF has no public per-region hook.
    include("${CMAKE_CURRENT_LIST_DIR}/../../patches/apply.cmake")
    femtochess_idf_replace_sources(0003-protect-the-jit-arenas.patch "${CMAKE_CURRENT_LIST_DIR}")
endif()
