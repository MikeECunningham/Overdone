//! Narrow Overdone boundary. Lichenthrope imports the safe generator directly.
// SPDX-License-Identifier: Apache-2.0
mod generator;

use generator::objectives::{Point, Request, World};
use std::{
    ffi::{c_char, c_void, CStr},
    panic::catch_unwind,
    path::Path,
};

unsafe fn input<'a>(s: *const c_char) -> Result<&'a str, String> {
    if s.is_null() {
        return Err("Missing argument".into());
    }
    // SAFETY: input strings are c_str() values live for the call.
    unsafe { CStr::from_ptr(s) }
        .to_str()
        .map_err(|_| "Expected a UTF-8 path".into())
}

/// Each callback is synchronous and takes copies of the query coordinates.
/// The C++ world remains on the simulation thread for the entire search.
#[repr(C)]
pub struct Scene {
    context: *mut c_void,
    ray: extern "C" fn(*mut c_void, &Point, &Point, &mut Point) -> bool,
    hazardous: extern "C" fn(&Point) -> bool,
    path: extern "C" fn(*mut c_void, &Point, &Point) -> bool,
    edge: extern "C" fn(*mut c_void, &Point, &mut Point, &mut Point, *mut Point, usize) -> usize,
}

impl World for Scene {
    fn hazardous(&self, p: Point) -> bool {
        (self.hazardous)(&p)
    }

    fn hit(&self, from: Point, to: Point) -> Option<Point> {
        let mut hit = [0.; 3];
        (self.ray)(self.context, &from, &to, &mut hit).then_some(hit)
    }

    fn reachable(&self, from: Point, to: Point) -> bool {
        (self.path)(self.context, &from, &to)
    }

    fn perimeter(&self, from: Point) -> (Point, Point, Vec<Point>) {
        let mut mid = from;
        let mut extent = [0.; 3];
        let mut points = vec![[0.; 3]; 64];
        let n = (self.edge)(
            self.context,
            &from,
            &mut mid,
            &mut extent,
            points.as_mut_ptr(),
            points.len(),
        );
        points.truncate(n);
        (mid, extent, points)
    }
}

/// # Safety
/// Arguments are borrowed for this call only. Strings are NUL-terminated,
/// occupied has length n, and out is writable for count points. Callbacks
/// never unwind and only write to the buffers provided by the caller.
#[no_mangle]
pub unsafe extern "C" fn og_objective_sites(
    scene: &Scene,
    level: *const c_char,
    parent: *const c_char,
    terrain: *const c_char,
    catalog: *const c_char,
    entry: &Point,
    occupied: *const Point,
    n: usize,
    bases: bool,
    count: usize,
    out: *mut Point,
) -> usize {
    catch_unwind(|| {
        let request = Request {
            level: unsafe { input(level) }.unwrap_or_default(),
            parent: unsafe { input(parent) }.unwrap_or_default(),
            terrain: unsafe { input(terrain) }.unwrap_or_default(),
            catalog: unsafe { input(catalog) }.unwrap_or_default(),
            entry: *entry,
            occupied: if n == 0 {
                &[]
            } else {
                unsafe { std::slice::from_raw_parts(occupied, n) }
            },
            bases,
            count,
        };
        let sites = request.plan(scene);
        if !sites.is_empty() {
            unsafe { std::ptr::copy_nonoverlapping(sites.as_ptr(), out, sites.len()) }
        }
        sites.len()
    })
    .unwrap_or(0)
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
