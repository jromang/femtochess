idf_component_register(PRIV_REQUIRES pthread)

if(BOOTLOADER_BUILD)
    return()
endif()
include("${CMAKE_CURRENT_LIST_DIR}/../../patches/apply.cmake")
# The patched copy includes a header that lies beside the original.
idf_component_get_property(folder pthread COMPONENT_DIR)
femtochess_idf_replace_sources(0005-keep-thread-data-until-the-destructors-ran.patch "${folder}")
