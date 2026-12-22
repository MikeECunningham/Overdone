//! Narrow Overdone boundary. Lichenthrope imports the safe generator directly.
// SPDX-License-Identifier: Apache-2.0
mod generator;

use std::{
    ffi::{c_char, c_void, CStr},
    panic::catch_unwind,
    path::Path,
};

unsafe fn input<'a>(s: *const c_char) -> Result<&'a str, String> {
    if s.is_null() {
        return Err("Missing argument".into());
    }
    // SAFETY: all three input strings are c_str() values live for the call.
    unsafe { CStr::from_ptr(s) }
        .to_str()
        .map_err(|_| "Expected a UTF-8 path".into())
}

/// On success return the selected level. On failure return a message in the
/// same buffer. No user strings are used to construct output file names.
#[no_mangle]
pub unsafe extern "C" fn og_generate_level(
    game: *const c_char,
    root: *const c_char,
    path: *const c_char,
    players: u8,
    teams: u8,
    out: *mut c_char,
    capacity: usize,
) -> bool {
    if out.is_null() || capacity == 0 {
        return false;
    }
    let result = catch_unwind(|| {
        let (game, root, name) = unsafe {
            (
                Path::new(input(game)?),
                Path::new(input(root)?),
                input(path)?,
            )
        };
        if let Some(current) = name.strip_prefix("@generate:next:") {
            generator::prepare(game, root, generator::Request::following(current)?)
        } else if name.starts_with("@generate:") {
            generator::prepare(game, root, generator::Request::fresh(name, players, teams)?)
        } else {
            generator::ensure(game, root, name).map(|_| name.to_owned())
        }
    })
    .unwrap_or_else(|_| Err("Map generation was interrupted".into()));
    let ok = result.is_ok();
    let answer = result.unwrap_or_else(|message| message);
    let mut n = answer.len().min(capacity - 1);
    while !answer.is_char_boundary(n) {
        n -= 1;
    }
    // SAFETY: the C++ caller supplies an exclusive array with capacity bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(answer.as_ptr(), out.cast(), n);
        out.add(n).write(0);
    }
    ok && n == answer.len()
}

/// The callback synchronously copies the two slices into engine-owned vectors.
#[no_mangle]
pub unsafe extern "C" fn og_read_ground(
    path: *const c_char,
    out: *mut c_void,
    set: unsafe extern "C" fn(*mut c_void, *const f32, usize, *const u32, usize) -> bool,
) -> bool {
    catch_unwind(|| {
        let Ok(name) = (unsafe { input(path) }) else {
            return false;
        };
        let Ok(data) = generator::Ground::read(Path::new(name)) else {
            return false;
        };
        // SAFETY: set does not retain references, mutate the slices or unwind.
        unsafe {
            set(
                out,
                data.vertices.as_ptr(),
                data.vertices.len(),
                data.faces.as_ptr(),
                data.faces.len(),
            )
        }
    })
    .unwrap_or(false)
}
