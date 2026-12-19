idf_component_register(PRIV_REQUIRES fatfs)

# IDF 6.1.1 hardcodes FF_FS_EXFAT in ffconf.h. FatFs uses quoted includes
# within src/, so build those sources beside the same headers we export to
# the VFS, disk drivers and esp-idf-sys. Leave the installed SDK untouched.
idf_component_get_property(fatfs fatfs COMPONENT_LIB)
idf_component_get_property(root fatfs COMPONENT_DIR)
set(src "${root}/src")
set(local "${CMAKE_CURRENT_BINARY_DIR}/src")
foreach(file ff.h diskio.h ff.c ffunicode.c)
    configure_file("${src}/${file}" "${local}/${file}" COPYONLY)
endforeach()
# Bindgen keeps the first definition of a macro, so change the definition
# in the build tree instead of redefining it after including the original.
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${src}/ffconf.h")
file(READ "${src}/ffconf.h" config)
if(NOT config MATCHES "#define FF_FS_EXFAT[ \t]+0")
    message(FATAL_ERROR "Review exFAT support in the new ESP-IDF FatFs configuration")
endif()
string(REGEX REPLACE "#define FF_FS_EXFAT[ \t]+0" "#define FF_FS_EXFAT 1" config "${config}")
# The exFAT path tests FF_USE_LABEL in a C expression. Kconfig leaves
# CONFIG_FATFS_USE_LABEL undefined when label access is off.
if(NOT CONFIG_FATFS_USE_LABEL)
    string(REGEX REPLACE "#define FF_USE_LABEL[ \t]+CONFIG_FATFS_USE_LABEL"
                         "#define FF_USE_LABEL 0" config "${config}")
endif()
file(CONFIGURE OUTPUT "${local}/ffconf.h" CONTENT "${config}" @ONLY)
target_include_directories(${fatfs} BEFORE PUBLIC "${local}")
foreach(file ff.c ffunicode.c)
    set_source_files_properties("${src}/${file}" TARGET_DIRECTORY ${fatfs}
                                PROPERTIES HEADER_FILE_ONLY TRUE)
    target_sources(${fatfs} PRIVATE "${local}/${file}")
endforeach()
