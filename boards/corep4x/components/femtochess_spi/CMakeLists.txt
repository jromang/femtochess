idf_component_register(PRIV_REQUIRES esp_hal_gpspi)

if(BOOTLOADER_BUILD)
    return()
endif()
include("${CMAKE_CURRENT_LIST_DIR}/../../patches/apply.cmake")
idf_component_get_property(folder esp_hal_gpspi COMPONENT_DIR)
femtochess_idf_replace_sources(0006-start-spi-once-the-dma-has-data.patch "${folder}")
