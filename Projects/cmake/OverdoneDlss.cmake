# SPDX-License-Identifier: Apache-2.0
# Included only when the developer explicitly requests local DLSS support.
# The SDK remains a separate NVIDIA download. Keep it out of source exports.
if(WIN32)
    set(ngx_lib lib/Windows_x86_64/x64/nvsdk_ngx_d.lib)
    set(ngx_features lib/Windows_x86_64/rel/nvngx_dlss.dll lib/Windows_x86_64/rel/nvngx_dlssd.dll)
elseif(LINUX)
    set(ngx_lib lib/Linux_x86_64/libnvsdk_ngx.a)
    set(ngx_features lib/Linux_x86_64/rel/libnvidia-ngx-dlss.so.310.9.16
        lib/Linux_x86_64/rel/libnvidia-ngx-dlssd.so.310.9.16)
endif()

function(overdone_fetch_ngx result)
    find_package(Git REQUIRED)
    set(pin "9981c6350dc58c0ce21f024fd65e31e851c31689")
    if(DEFINED ENV{LOCALAPPDATA} AND NOT "$ENV{LOCALAPPDATA}" STREQUAL "")
        file(TO_CMAKE_PATH "$ENV{LOCALAPPDATA}/Overdone/SDK" cache)
    else()
        set(cache "${CMAKE_BINARY_DIR}/Dependencies")
    endif()
    if(WIN32)
        set(sdk "${cache}/dlss-v310.9.16-windows")
    elseif(LINUX)
        set(sdk "${cache}/dlss-v310.9.16-linux")
    else()
        message(FATAL_ERROR "DLSS requires 64-bit Windows or Linux on x86")
    endif()
    set(files LICENSE.txt include ${ngx_lib} ${ngx_features})
    if(NOT EXISTS "${sdk}")
        message(STATUS "Getting the NVIDIA DLSS SDK under https://github.com/NVIDIA/DLSS/blob/v310.9.16/LICENSE.txt")
        file(MAKE_DIRECTORY "${cache}")
        string(RANDOM LENGTH 12 suffix)
        set(tmp "${sdk}.tmp-${suffix}")
        execute_process(COMMAND "${GIT_EXECUTABLE}" clone --no-checkout --depth=1
            --filter=blob:none --branch v310.9.16 https://github.com/NVIDIA/DLSS.git "${tmp}"
            RESULT_VARIABLE failed)
        if(NOT failed)
            execute_process(COMMAND "${GIT_EXECUTABLE}" -C "${tmp}" rev-parse HEAD
                OUTPUT_VARIABLE head OUTPUT_STRIP_TRAILING_WHITESPACE RESULT_VARIABLE failed)
        endif()
        if(NOT failed AND "${head}" STREQUAL "${pin}")
            execute_process(COMMAND "${GIT_EXECUTABLE}" -C "${tmp}" restore --source=HEAD
                --staged --worktree -- ${files} RESULT_VARIABLE failed)
        else()
            set(failed TRUE)
        endif()
        if(failed)
            file(REMOVE_RECURSE "${tmp}")
            message(FATAL_ERROR "Could not check out the pinned DLSS SDK. Supply -DDLSS_SDK=... to use a local copy.")
        endif()
        file(RENAME "${tmp}" "${sdk}")
    endif()
    execute_process(COMMAND "${GIT_EXECUTABLE}" -C "${sdk}" diff --quiet "${pin}" -- ${files}
        RESULT_VARIABLE changed)
    if(changed)
        message(FATAL_ERROR "Local DLSS files differ from the pinned revision in ${sdk}")
    endif()
    set(${result} "${sdk}" PARENT_SCOPE)
endfunction()

function(overdone_check_ngx)
    if(NOT CMAKE_SIZEOF_VOID_P EQUAL 8 OR (WIN32 AND NOT MSVC)
        OR (NOT WIN32 AND NOT (LINUX AND CMAKE_SYSTEM_PROCESSOR MATCHES "^(x86_64|amd64|AMD64)$")))
        message(FATAL_ERROR "DLSS requires x64 Visual Studio or x86-64 Linux")
    endif()
    foreach(file IN ITEMS LICENSE.txt include/nvsdk_ngx_vk.h include/nvsdk_ngx_helpers_dlssd_vk.h
            include/nvsdk_ngx_defs.h include/nvsdk_ngx_defs_dlssd.h ${ngx_lib} ${ngx_features})
        if(NOT EXISTS "${DLSS_SDK}/${file}")
            message(FATAL_ERROR "Incomplete DLSS_SDK. Missing ${DLSS_SDK}/${file}")
        endif()
    endforeach()
    message(STATUS "DLSS: local NGX SDK in ${DLSS_SDK}")
endfunction()

# The opt-in OpenGL bridge and map generator share an archive. Ordinary
# Linux builds keep using rustc alone and have no SDK or Cargo dependency.
function(overdone_linux_graphics game)
    find_program(OVERDONE_CARGO cargo HINTS "$ENV{HOME}/.cargo/bin")
    if(NOT OVERDONE_CARGO)
        message(FATAL_ERROR "The OpenGL DLSS bridge needs Cargo and stable Rust")
    endif()
    set(crate "${SRCDIR}/Graphics/Direct3D")
    set(out "${CMAKE_BINARY_DIR}/GraphicsNGX")
    set(lib "${out}/release/liboverdone_direct3d.a")
    file(GLOB_RECURSE sources CONFIGURE_DEPENDS "${crate}/src/ngx/*")
    add_custom_command(OUTPUT "${lib}"
        COMMAND "${CMAKE_COMMAND}" -E env --unset=MAKEFLAGS "DLSS_SDK=${DLSS_SDK}"
            "${OVERDONE_CARGO}" build --lib --locked --release --no-default-features --features ngx
            --manifest-path "${crate}/Cargo.toml" --target-dir "${out}"
        DEPENDS ${sources} ${MAPGEN_RS} "${crate}/Cargo.toml" "${crate}/Cargo.lock"
            "${crate}/src/lib.rs" "${crate}/src/bridge.rs" "${crate}/build.rs"
            "${DLSS_SDK}/include/nvsdk_ngx_defs.h" "${DLSS_SDK}/include/nvsdk_ngx_defs_dlssd.h"
        WORKING_DIRECTORY "${crate}" VERBATIM COMMENT "Building map generator and OpenGL DLSS support")
    add_custom_target(overdone_linux_driver DEPENDS "${lib}")
    add_dependencies(${game} overdone_linux_driver)
    target_link_libraries(${game} "${lib}" ${CMAKE_DL_LIBS})
    overdone_gl_test(overdone_linux_driver "${lib}" ${CMAKE_DL_LIBS} pthread ${SDL2_LIBRARY})
endfunction()

# Explicit, local-only hardware test. Link the actual renderer archive,
# including the platform-specific external memory and semaphore code.
function(overdone_gl_test driver)
    add_executable(test_dlss_gl EXCLUDE_FROM_ALL "${SRCDIR}/../Tools/test_dlss_gl.cpp")
    add_dependencies(test_dlss_gl ${driver})
    target_include_directories(test_dlss_gl PRIVATE "${SRCDIR}")
    target_link_libraries(test_dlss_gl ${ARGN} glad)
    if(WIN32)
        if(CMAKE_CXX_COMPILER_ID STREQUAL "Clang")
            target_compile_options(test_dlss_gl PRIVATE /FIintrin.h)
        endif()
        add_custom_command(TARGET test_dlss_gl POST_BUILD COMMAND ${CMAKE_COMMAND} -E
            copy_if_different "${LIBDIR}/SDL2-2.0.20/lib/${WINDOWS_LIB_DIR}/SDL2.dll"
            "$<TARGET_FILE_DIR:test_dlss_gl>/" VERBATIM)
    else()
        set_target_properties(test_dlss_gl PROPERTIES SUFFIX "")
    endif()
    overdone_ngx_runtime(test_dlss_gl)
endfunction()

function(overdone_ngx_runtime game)
    target_link_libraries(${game} "${DLSS_SDK}/${ngx_lib}")
    if(WIN32)
        add_custom_command(TARGET ${game} POST_BUILD
            COMMAND ${CMAKE_COMMAND} -E copy_if_different "${DLSS_SDK}/lib/Windows_x86_64/rel/nvngx_dlss.dll" "$<TARGET_FILE_DIR:${game}>/"
            COMMAND ${CMAKE_COMMAND} -E copy_if_different "${DLSS_SDK}/lib/Windows_x86_64/rel/nvngx_dlssd.dll" "$<TARGET_FILE_DIR:${game}>/"
            COMMAND ${CMAKE_COMMAND} -E copy_if_different "${DLSS_SDK}/LICENSE.txt" "$<TARGET_FILE_DIR:${game}>/nvngx_dlss_LICENSE.txt")
    endif()
endfunction()

function(overdone_link_ngx game)
    overdone_ngx_runtime(${game})
    set(ngx_src "${CMAKE_CURRENT_SOURCE_DIR}/../Source/Graphics/Vulkan/vk_ngx.cpp")
    set_property(SOURCE "${ngx_src}" APPEND PROPERTY INCLUDE_DIRECTORIES "${DLSS_SDK}/include")
    set_property(SOURCE "${ngx_src}" APPEND PROPERTY COMPILE_DEFINITIONS OG_DLSS=1)
    if(NOT WIN32)
        set_property(SOURCE "${ngx_src}" APPEND PROPERTY COMPILE_DEFINITIONS
            "OG_NGX_LIBRARY_DIR=\"${DLSS_SDK}/lib/Linux_x86_64/rel\"")
    endif()
endfunction()
