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
include("${CMAKE_CURRENT_LIST_DIR}/../../patches/apply.cmake")
femtochess_idf_patch(patched 0004-enable-exfat.patch)
configure_file("${CMAKE_CURRENT_BINARY_DIR}/ffconf.h" "${local}/ffconf.h" COPYONLY)
target_include_directories(${fatfs} BEFORE PUBLIC "${local}")
foreach(file ff.c ffunicode.c)
    set_source_files_properties("${src}/${file}" TARGET_DIRECTORY ${fatfs}
                                PROPERTIES HEADER_FILE_ONLY TRUE)
    target_sources(${fatfs} PRIVATE "${local}/${file}")
endforeach()
