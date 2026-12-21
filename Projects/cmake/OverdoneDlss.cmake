# SPDX-License-Identifier: Apache-2.0
# Included only when the developer explicitly requests local DLSS support.
# The SDK remains a separate NVIDIA download. Keep it out of source exports.
function(overdone_fetch_ngx result)
    find_package(Git REQUIRED)
    set(pin "9981c6350dc58c0ce21f024fd65e31e851c31689")
    if(DEFINED ENV{LOCALAPPDATA} AND NOT "$ENV{LOCALAPPDATA}" STREQUAL "")
        file(TO_CMAKE_PATH "$ENV{LOCALAPPDATA}/Overdone/SDK" cache)
    else()
        set(cache "${CMAKE_BINARY_DIR}/Dependencies")
    endif()
    set(sdk "${cache}/dlss-v310.9.16-windows")
    set(files LICENSE.txt include lib/Windows_x86_64/x64/nvsdk_ngx_d.lib
        lib/Windows_x86_64/rel/nvngx_dlss.dll lib/Windows_x86_64/rel/nvngx_dlssd.dll)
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
