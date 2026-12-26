// SPDX-License-Identifier: Apache-2.0
//! Narrow boundary to the C++ client's temporal pass.
use crate::ngx::{self, Frame};
use std::{
    ffi::{c_char, c_void, CStr},
    path::Path,
};

const _: () = assert!(std::mem::size_of::<Frame>() == 64);

#[no_mangle]
unsafe extern "C" fn og_ngx_available(
    direct: bool,
    base: *const c_char,
    debug: bool,
    load: unsafe extern "C" fn(*const c_char) -> *const c_void,
) -> bool {
    if base.is_null() {
        return false;
    }
    let Ok(path) = unsafe { CStr::from_ptr(base) }.to_str() else {
        return false;
    };
    unsafe {
        ngx::available(direct, Path::new(path), debug, |symbol| {
            load(symbol.as_ptr())
        })
    }
}

#[no_mangle]
unsafe extern "C" fn og_ngx_draw(f: *const Frame) -> bool {
    unsafe { f.as_ref() }.is_some_and(ngx::draw)
}

#[no_mangle]
extern "C" fn og_ngx_shutdown() {
    ngx::shutdown();
}

// Standalone GPU tests link the developer's local SDK. The game archive is
// linked only once by CMake, so it must not bundle the SDK in the rlib.
#[cfg(all(test, windows))]
#[link(name = "nvsdk_ngx_d", kind = "static")]
#[link(name = "advapi32")]
unsafe extern "C" {}
#[cfg(all(test, target_os = "linux"))]
#[link(name = "nvsdk_ngx", kind = "static")]
#[link(name = "stdc++")]
unsafe extern "C" {}

#[cfg(all(test, windows))]
#[path = "test_upscaler.rs"]
mod test_upscaler;
