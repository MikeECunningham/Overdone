# SPDX-License-Identifier: Apache-2.0
# Build the same Direct3D device code used by Lichenthrope. Cargo also
# builds the HLSL translator. The OS supplies the DirectX runtime.
function(overdone_direct3d game)
    if(NOT MSVC OR NOT CMAKE_SIZEOF_VOID_P EQUAL 8)
        message(FATAL_ERROR "The Windows renderer requires Visual Studio x64")
    endif()
    find_program(OVERDONE_CARGO cargo HINTS "$ENV{USERPROFILE}/.cargo/bin")
    if(NOT OVERDONE_CARGO)
        message(FATAL_ERROR "Install stable Rust for x64 Windows (MSVC) from https://rustup.rs/ to build DirectX support")
    endif()
    set(crate "${SRCDIR}/Graphics/Direct3D")
    set(out "${CMAKE_BINARY_DIR}/Direct3D")
    set(triple x86_64-pc-windows-msvc)
    set(ngx_flags)
    set(ngx_env)
    set(ngx_deps)
    if(DLSS_SDK)
        # Keep SDK and ordinary outputs separate when changing configurations.
        string(APPEND out "-ngx")
        set(ngx_flags --features ngx)
        set(ngx_env "DLSS_SDK=${DLSS_SDK}")
        set(ngx_deps "${DLSS_SDK}/include/nvsdk_ngx_defs.h" "${DLSS_SDK}/include/nvsdk_ngx_defs_dlssd.h")
    endif()
    # SPIRV-Cross and the game must agree on the MSVC runtime and STL
    # iterator ABI. Keep the two archives separate in multi-config builds.
    if(CMAKE_VERSION VERSION_LESS 3.20)
        set(out "${out}/${CMAKE_CFG_INTDIR}")
    else()
        set(out "${out}$<$<CONFIG:Debug>:-debug>")
    endif()
    set(debug_flags)
    foreach(var CFLAGS_x86_64_pc_windows_msvc CXXFLAGS_x86_64_pc_windows_msvc)
        list(APPEND debug_flags "$<$<CONFIG:Debug>:${var}=$ENV{${var}} /MDd>")
    endforeach()
    set(lib "${out}/${triple}/release/overdone_direct3d.lib")
    file(GLOB_RECURSE sources CONFIGURE_DEPENDS "${crate}/src/*.rs")
    add_custom_command(OUTPUT "${lib}"
        COMMAND "${CMAKE_COMMAND}" -E env ${debug_flags} ${ngx_env}
            "${OVERDONE_CARGO}" build --lib --release --locked ${ngx_flags} --manifest-path "${crate}/Cargo.toml"
            --target ${triple} --target-dir "${out}"
        DEPENDS ${sources} ${ngx_deps} ${MAPGEN_RS} "${crate}/build.rs" "${crate}/src/ngx/parameters.txt" "${crate}/Cargo.toml" "${crate}/Cargo.lock"
        WORKING_DIRECTORY "${crate}"
        COMMENT "Building the Direct3D 11 and 12 renderers"
        COMMAND_EXPAND_LISTS
        VERBATIM)
    add_custom_target(overdone_direct3d_driver DEPENDS "${lib}")
    add_dependencies(${game} overdone_direct3d_driver)
    set(driver_libs "${lib}" d3d11 d3d12 dxgi d3dcompiler userenv ntdll ws2_32
        dbghelp synchronization bcrypt advapi32)
    target_link_libraries(${game} ${driver_libs})
    if(DLSS_SDK)
        overdone_gl_test(overdone_direct3d_driver ${driver_libs} SDL2)
    endif()
endfunction()

# Both Vulkan and Direct3D compile GLSL with the same glslang runtime.
# Use the installed pair when available, otherwise build it separately.
function(overdone_windows_shaders game)
    if(EXISTS "$ENV{VULKAN_SDK}/Bin/glslang.dll" AND
       EXISTS "$ENV{VULKAN_SDK}/Bin/glslang-default-resource-limits.dll")
        return()
    endif()
    if(POLICY CMP0135)
        cmake_policy(SET CMP0135 NEW)
    endif()
    include(ExternalProject)
    set(out "${CMAKE_BINARY_DIR}/Dependencies/glslang-16.2.0")
    ExternalProject_Add(overdone_glslang
        URL https://codeload.github.com/KhronosGroup/glslang/tar.gz/f0bd0257c308b9a26562c1a30c4748a0219cc951
        URL_HASH SHA256=bd58dca4dac67dcf7640292d7d63e0416274d40ee2200f7301878cec11ac6647
        TLS_VERIFY ON
        CMAKE_ARGS -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=ON -DGLSLANG_TESTS=OFF
            -DENABLE_HLSL=OFF -DENABLE_OPT=OFF -DENABLE_GLSLANG_BINARIES=OFF -DGLSLANG_ENABLE_INSTALL=OFF
            "-DCMAKE_RUNTIME_OUTPUT_DIRECTORY_RELEASE=${out}"
        BUILD_COMMAND "${CMAKE_COMMAND}" --build <BINARY_DIR> --config Release --parallel 4
        INSTALL_COMMAND "${CMAKE_COMMAND}" -E copy_if_different
            <SOURCE_DIR>/LICENSE.txt "${out}/glslang-copyright.txt")
    add_dependencies(${game} overdone_glslang)
    foreach(file IN ITEMS glslang.dll glslang-default-resource-limits.dll glslang-copyright.txt)
        add_custom_command(TARGET ${game} POST_BUILD COMMAND "${CMAKE_COMMAND}" -E
            copy_if_different "${out}/${file}" "$<TARGET_FILE_DIR:${game}>/" VERBATIM)
    endforeach()
endfunction()
