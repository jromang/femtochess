# Applies a patch of this folder to copies of the ESP-IDF sources it names, in the build folder: the
# installed ESP-IDF is never touched. README.md says how the series is kept.
#
#   femtochess_idf_patch(<out> <patch>)
#
# The patched files are written side by side in the calling component's build folder, under their own
# names (ESP-IDF's linker fragments go by the names of the objects). <out> receives a list of
# "component|original|patched".
#
# The `index` lines of a patch hold the git hash of each original: another ESP-IDF, or an edited one,
# stops the build here instead of taking a patch that was reviewed against something else.
find_package(Git REQUIRED)

function(femtochess_idf_patch out patch)
    set(patch "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/${patch}")
    get_filename_component(stem "${patch}" NAME_WE)
    set(work "${CMAKE_CURRENT_BINARY_DIR}/${stem}")
    file(REMOVE_RECURSE "${work}")
    file(STRINGS "${patch}" headers REGEX "^(--- a/|index [0-9a-f]+\\.\\.)")
    set(files "")
    set(expected "")
    foreach(header IN LISTS headers)
        if(header MATCHES "^index ([0-9a-f]+)")
            set(expected "${CMAKE_MATCH_1}")
            continue()
        endif()
        string(REGEX REPLACE "^--- a/" "" file "${header}")
        set(original "${IDF_PATH}/${file}")
        execute_process(COMMAND "${GIT_EXECUTABLE}" hash-object --no-filters "${original}"
            OUTPUT_VARIABLE actual OUTPUT_STRIP_TRAILING_WHITESPACE COMMAND_ERROR_IS_FATAL ANY)
        if(NOT actual STREQUAL expected)
            message(FATAL_ERROR "${original} is not the file ${patch} was made for: "
                "see boards/corep4x/patches/README.md")
        endif()
        set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${original}")
        get_filename_component(folder "${work}/${file}" DIRECTORY)
        file(COPY "${original}" DESTINATION "${folder}")
        list(APPEND files "${file}")
    endforeach()
    if(NOT files)
        message(FATAL_ERROR "${patch} changes no file")
    endif()
    # The build folder may lie in a git repository, whose root `git apply` would take for its own.
    get_filename_component(above "${work}" DIRECTORY)
    execute_process(
        COMMAND "${CMAKE_COMMAND}" -E env --unset=GIT_DIR "GIT_CEILING_DIRECTORIES=${above}"
            "${GIT_EXECUTABLE}" apply --whitespace=nowarn "${patch}"
        WORKING_DIRECTORY "${work}" COMMAND_ERROR_IS_FATAL ANY)
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${patch}")
    set(patched "")
    foreach(file IN LISTS files)
        get_filename_component(name "${file}" NAME)
        configure_file("${work}/${file}" "${CMAKE_CURRENT_BINARY_DIR}/${name}" COPYONLY)
        string(REGEX REPLACE "^components/([^/]+)/.*" "\\1" component "${file}")
        list(APPEND patched "${component}|${IDF_PATH}/${file}|${CMAKE_CURRENT_BINARY_DIR}/${name}")
    endforeach()
    set(${out} "${patched}" PARENT_SCOPE)
endfunction()

# The same, the patched sources compiled in place of the originals in their own components, with
# `include_dir` (the calling component's) on the path for what the patch includes.
function(femtochess_idf_replace_sources patch include_dir)
    femtochess_idf_patch(patched "${patch}")
    foreach(entry IN LISTS patched)
        string(REPLACE "|" ";" entry "${entry}")
        list(GET entry 0 component)
        list(GET entry 1 original)
        list(GET entry 2 copy)
        idf_component_get_property(lib ${component} COMPONENT_LIB)
        # A source ESP-IDF no longer builds would leave the original's twin, or nothing.
        get_target_property(sources ${lib} SOURCES)
        get_target_property(root ${lib} SOURCE_DIR)
        set(count 0)
        foreach(source IN LISTS sources)
            get_filename_component(source "${source}" ABSOLUTE BASE_DIR "${root}")
            if(source STREQUAL original)
                math(EXPR count "${count} + 1")
            endif()
        endforeach()
        if(NOT count EQUAL 1)
            message(FATAL_ERROR "${component} compiles ${original} ${count} times, not once")
        endif()
        set_source_files_properties("${original}" TARGET_DIRECTORY ${lib} PROPERTIES HEADER_FILE_ONLY TRUE)
        target_include_directories(${lib} PRIVATE "${include_dir}")
        target_sources(${lib} PRIVATE "${copy}")
    endforeach()
endfunction()
