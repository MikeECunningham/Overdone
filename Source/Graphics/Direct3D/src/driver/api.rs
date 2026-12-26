// SPDX-License-Identifier: Apache-2.0
//! The render-thread entry points. The Rust game uses the typed entry
//! points directly and the C++ game uses the matching C ABI in direct3d.h.
//! Raw input buffers are borrowed for a single call. Only the explicit
//! map operation returns a pointer that survives a call.
#![allow(clippy::too_many_arguments)]
pub use super::startup::{dx_finish_recovery, dx_retrying};
pub use super::types::{
    Attachment, Attribute, Command, Input, State, Stream, Style, Target, TextureUnit, NUNIT,
};
use super::{gl::*, images::Transfer, scene::Scene, types::*};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    ffi::c_void,
    path::PathBuf,
    ptr,
};
use windows::Win32::Foundation::HWND;
type Log = extern "C" fn(*const u8, usize);
thread_local! {
    static DEVICE:RefCell<Option<Scene>>=const{RefCell::new(None)};
    static LOGGER:Cell<Option<Log>>=const{Cell::new(None)};
    static REPORTED:RefCell<HashSet<String>>=RefCell::default();
}
fn log(text: &str) {
    match LOGGER.get() {
        Some(cb) => cb(text.as_ptr(), text.len()),
        None => eprintln!("Direct3D: {text}"),
    }
}
fn report(message: String) {
    if REPORTED.with_borrow_mut(|seen| seen.len() < 128 && seen.insert(message.clone())) {
        log(&message)
    }
}
fn scene<T>(body: impl FnOnce(&mut Scene) -> Result<T>) -> Result<Option<T>> {
    DEVICE
        .try_with(|cell| {
            let mut state = cell
                .try_borrow_mut()
                .map_err(|_| "nested render operation".to_string())?;
            state.as_mut().map(body).transpose()
        })
        .unwrap_or(Ok(None))
}
// An optional effect may fail without making the whole device unusable.
// Preserve graphics startup recovery for required calls only.
pub(super) fn with_scene<T>(body: impl FnOnce(&mut Scene) -> Result<T>) -> Result<T> {
    scene(body)?.ok_or_else(|| "Direct3D device unavailable".into())
}
fn call<T: Default>(body: impl FnOnce(&mut Scene) -> Result<T>) -> T {
    match scene(|s| {
        body(s).inspect_err(|reason| {
            // A rejected command list can prevent all later allocations.
            // Capture the first error while its cause is still available.
            s.startup.error(reason);
        })
    }) {
        Ok(value) => value.unwrap_or_default(),
        Err(e) => {
            report(e);
            T::default()
        }
    }
}
/// # Safety
/// The HWND must belong to this render thread and remain valid until shutdown.
/// The pump must only buffer native events, without running the game loop.
pub unsafe fn start(
    version: u32,
    hwnd: *mut c_void,
    vsync: bool,
    cache: Option<PathBuf>,
    out: Option<Log>,
    pump: impl Fn(),
) -> bool {
    dx_shutdown();
    REPORTED.with_borrow_mut(HashSet::clear);
    LOGGER.set(out);
    if hwnd.is_null() {
        log("no Windows window handle");
        return false;
    }
    match Scene::new(version, HWND(hwnd), vsync, cache, pump) {
        Ok(scene) => {
            log(&format!("Direct3D {version} on {}", scene.device.name()));
            DEVICE.set(Some(scene));
            true
        }
        Err(e) => {
            log(&format!("Direct3D {version} startup failed: {e}"));
            false
        }
    }
}
/// # Safety
/// The window and the length-delimited UTF-8 cache path must be valid.
/// The logger, when supplied, lives until shutdown and copies its message.
/// The event pump is called synchronously only during startup.
#[no_mangle]
pub unsafe extern "C" fn dx_start(
    version: u32,
    hwnd: *mut c_void,
    vsync: u32,
    path: *const u8,
    len: usize,
    logger: Option<Log>,
    pump: extern "C" fn(),
) -> bool {
    let cache = if path.is_null() || len == 0 {
        None
    } else {
        std::str::from_utf8(unsafe { std::slice::from_raw_parts(path, len) })
            .ok()
            .map(PathBuf::from)
    };
    unsafe { start(version, hwnd, vsync != 0, cache, logger, || pump()) }
}
#[no_mangle]
pub extern "C" fn dx_shutdown() {
    DEVICE.set(None);
    LOGGER.set(None);
}
pub fn device_name() -> String {
    call(|s| Ok(s.device.name().to_owned()))
}
/// # Safety
/// The destination is valid for size bytes. No trailing NUL is written.
#[no_mangle]
pub unsafe extern "C" fn dx_name(dst: *mut u8, size: usize) -> usize {
    if dst.is_null() {
        return 0;
    }
    call(|s| {
        let bytes = s.device.name().as_bytes();
        let count = bytes.len().min(size);
        unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), dst, count) }
        Ok(count)
    })
}
#[no_mangle]
pub extern "C" fn dx_vendor() -> u32 {
    call(|s| Ok(s.device.vendor()))
}
#[no_mangle]
pub extern "C" fn dx_vsync(v: u32) {
    call(|s| {
        s.vsync = v != 0;
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn dx_wait() {
    call(|s| s.device.wait())
}
#[no_mangle]
pub extern "C" fn dx_frames() -> u64 {
    call(|s| Ok(s.frames))
}
#[no_mangle]
pub extern "C" fn dx_timestamp_bits() -> u32 {
    call(|s| Ok(s.device.timestamp_bits()))
}
#[no_mangle]
pub extern "C" fn dx_timestamp(name: u32) {
    call(|s| s.device.timestamp(name))
}
#[no_mangle]
pub extern "C" fn dx_query_begin(name: u32) {
    call(|s| s.device.occlusion(Query::Begin(name)));
}
#[no_mangle]
pub extern "C" fn dx_query_end() {
    call(|s| s.device.occlusion(Query::End));
}
#[no_mangle]
pub extern "C" fn dx_query_delete(name: u32) {
    call(|s| s.device.occlusion(Query::Delete(name)));
}
#[no_mangle]
pub extern "C" fn dx_query_ready(name: u32) -> bool {
    !call(|s| Ok(s.device.occlusion(Query::Poll(name))?.is_none()))
}
#[no_mangle]
pub extern "C" fn dx_query_result(name: u32) -> u64 {
    call(|s| s.device.occlusion(Query::Poll(name))).unwrap_or(VISIBLE)
}
#[no_mangle]
pub extern "C" fn dx_errors() -> u32 {
    REPORTED.with_borrow(|r| r.len() as u32)
}
#[no_mangle]
pub extern "C" fn dx_stat(key: u32) -> u64 {
    call(|s| {
        Ok(match key {
            0 => s.images.views.len() as u64,
            1 => s.images.bytes,
            2 => s.buffers.len() as u64,
            3 => s.buffers.values().map(|v| v.data.len() as u64).sum(),
            4 => s.samplers.len() as u64,
            6 => s.uploads,
            7 => s.uploaded,
            8 => s.draws,
            9 => s.programs.len() as u64,
            10 => s.skipped,
            _ => 0,
        })
    })
}
#[no_mangle]
pub extern "C" fn dx_limit(key: u32) -> i32 {
    match key {
        MAX_UNIFORM_BLOCK_SIZE => 65536,
        UNIFORM_BUFFER_OFFSET_ALIGNMENT => 256,
        MAX_TEXTURE_BUFFER_SIZE => 1 << 27,
        MAX_TEXTURE_SIZE | MAX_CUBE_MAP_TEXTURE_SIZE => 16384,
        MAX_3D_TEXTURE_SIZE | MAX_ARRAY_TEXTURE_LAYERS => 2048,
        MAX_VERTEX_ATTRIBS => 32,
        MAX_COMBINED_TEXTURE_IMAGE_UNITS | MAX_TEXTURE_IMAGE_UNITS => NUNIT as i32,
        MAX_UNIFORM_BUFFER_BINDINGS => 14,
        MAX_SAMPLES => 4,
        MAX_TEXTURE_MAX_ANISOTROPY => 16,
        MAX_COLOR_ATTACHMENTS | MAX_DRAW_BUFFERS => 8,
        0x8b4a => 16384, // GL_MAX_VERTEX_UNIFORM_COMPONENTS
        0x8b4b => 128,   // GL_MAX_VARYING_COMPONENTS
        _ => 0,
    }
}
#[no_mangle]
pub extern "C" fn dx_texture(id: u32, kind: u32) {
    call(|s| {
        s.images.create(id, kind);
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn dx_texture_delete(id: u32) {
    call(|s| {
        s.images.delete(&mut *s.device, id);
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn dx_is_texture(id: u32) -> bool {
    call(|s| Ok(s.images.views.contains_key(&id)))
}
#[no_mangle]
pub extern "C" fn dx_storage(
    id: u32,
    levels: u32,
    format: u32,
    w: u32,
    h: u32,
    d: u32,
    samples: u32,
    writable: bool,
) {
    call(|s| {
        s.images.allocate(
            &mut *s.device,
            id,
            levels,
            format,
            [w, h, d],
            samples,
            writable,
        )
    })
}
#[no_mangle]
pub extern "C" fn dx_view(
    name: u32,
    kind: u32,
    original: u32,
    format: u32,
    mip: u32,
    levels: u32,
    layer: u32,
    layers: u32,
) {
    call(|s| {
        s.images.alias(
            &mut *s.device,
            name,
            original,
            View {
                id: 0,
                kind,
                format,
                mip,
                levels,
                layer,
                layers,
            },
        )
    })
}
#[no_mangle]
pub extern "C" fn dx_texture_buffer(name: u32, format: u32, id: u32) {
    call(|s| s.buffer_view(name, format, id))
}
#[no_mangle]
pub extern "C" fn dx_level(name: u32, level: u32, key: u32) -> u32 {
    call(|s| Ok(s.images.level(name, level, key)))
}
pub fn upload(name: u32, level: u32, at: [u32; 3], size: [u32; 3], data: &[u8]) -> bool {
    call(|s| {
        s.images
            .transfer(&mut *s.device, name, level, at, size, Transfer::Write(data))?;
        s.uploaded += data.len() as u64;
        s.uploads += 1;
        Ok(true)
    })
}
pub fn read(name: u32, level: u32, at: [u32; 3], size: [u32; 3], data: &mut [u8]) -> bool {
    call(|s| {
        s.images
            .transfer(&mut *s.device, name, level, at, size, Transfer::Read(data))?;
        Ok(true)
    })
}
/// # Safety
/// Data contains len readable bytes packed in the image's storage format.
#[no_mangle]
pub unsafe extern "C" fn dx_upload(
    name: u32,
    level: u32,
    x: u32,
    y: u32,
    z: u32,
    w: u32,
    h: u32,
    d: u32,
    data: *const u8,
    len: usize,
) -> bool {
    !data.is_null()
        && upload(name, level, [x, y, z], [w, h, d], unsafe {
            std::slice::from_raw_parts(data, len)
        })
}
/// # Safety
/// Data is exclusively writable for len initialized bytes.
#[no_mangle]
pub unsafe extern "C" fn dx_read(
    name: u32,
    level: u32,
    x: u32,
    y: u32,
    z: u32,
    w: u32,
    h: u32,
    d: u32,
    data: *mut u8,
    len: usize,
) -> bool {
    !data.is_null()
        && read(name, level, [x, y, z], [w, h, d], unsafe {
            std::slice::from_raw_parts_mut(data, len)
        })
}
#[no_mangle]
pub extern "C" fn dx_mips(id: u32) {
    call(|s| {
        for (src, dst, desc) in s.images.mipmap(id)? {
            s.images.prepare(&mut *s.device, src)?;
            s.screen
                .mip(&mut *s.device, &mut s.compiler, src, dst, desc)?;
            s.images.written(dst);
        }
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn dx_create_buffer(id: u32) {
    call(|s| s.buffer(id, 0, None))
}
#[no_mangle]
pub extern "C" fn dx_buffer_delete(id: u32) {
    call(|s| {
        s.buffers.remove(&id);
        s.device.drop_buffer(id);
        for slot in &mut s.uniforms {
            if slot.buffer == id {
                *slot = Uniform::default()
            }
        }
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn dx_is_buffer(id: u32) -> bool {
    call(|s| Ok(s.buffers.contains_key(&id)))
}
/// # Safety
/// Non-null data points to len readable bytes for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn dx_buffer(id: u32, len: usize, data: *const u8) {
    let data = if data.is_null() {
        None
    } else {
        Some(unsafe { std::slice::from_raw_parts(data, len) })
    };
    call(|s| s.buffer(id, len, data))
}
/// # Safety
/// Use only the requested range and only until deletion or reallocation.
/// Access is serialized on the render thread. A persistent mapping must
/// mark newly allocated ranges before submission.
#[no_mangle]
pub unsafe extern "C" fn dx_map(id: u32, start: usize, len: usize, persistent: u32) -> *mut u8 {
    call(|s| {
        let b = s.get_buffer(id)?;
        if persistent == 0 {
            b.mark(start, len)?;
        }
        if start.saturating_add(len) > b.data.len() {
            return Err("invalid mapped range".into());
        }
        Ok(b.data.as_mut_ptr().wrapping_add(start))
    })
}
#[no_mangle]
pub extern "C" fn dx_written(id: u32, start: usize, len: usize) {
    call(|s| s.get_buffer(id)?.mark(start, len))
}
/// # Safety
/// The source points to len non-overlapping readable bytes.
#[no_mangle]
pub unsafe extern "C" fn dx_subdata(id: u32, start: usize, len: usize, src: *const u8) {
    if !src.is_null() && len != 0 {
        let dst = unsafe { dx_map(id, start, len, 0) };
        if !dst.is_null() {
            unsafe { ptr::copy_nonoverlapping(src, dst, len) }
        }
    }
}
/// # Safety
/// The destination points to len non-overlapping writable bytes.
#[no_mangle]
pub unsafe extern "C" fn dx_get_buffer(id: u32, start: usize, len: usize, dst: *mut u8) {
    if dst.is_null() || len == 0 {
        return;
    }
    call(|s| {
        let src = s
            .get_buffer(id)?
            .data
            .get(start..start.saturating_add(len))
            .ok_or("invalid buffer read")?;
        unsafe { ptr::copy_nonoverlapping(src.as_ptr(), dst, len) }
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn dx_sampler(id: u32) {
    call(|s| {
        s.samplers.insert(id, Sampler::default());
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn dx_sampler_delete(id: u32) {
    call(|s| {
        s.samplers.remove(&id);
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn dx_param(id: u32, key: u32, value: f32) {
    call(|s| {
        s.samplers
            .get_mut(&id)
            .ok_or("unknown sampler")?
            .set(key, value);
        Ok(())
    })
}
pub fn program(name: u32, vs: &[u32], ps: &[u32]) -> bool {
    call(|s| {
        if s.frames == 0 && s.programs.is_empty() {
            s.startup.note("Compiling first game shader");
        }
        let p = s
            .compiler
            .program(vs, ps)
            .map_err(|e| format!("program {name}: {e}"))?;
        s.programs.insert(name, p);
        Ok(true)
    })
}
/// # Safety
/// The two SPIR-V modules contain the given numbers of words and have
/// already passed engine reflection.
#[no_mangle]
pub unsafe extern "C" fn dx_program(
    name: u32,
    vs: *const u32,
    vlen: usize,
    ps: *const u32,
    plen: usize,
) -> bool {
    if vs.is_null() || ps.is_null() {
        return false;
    }
    unsafe {
        program(
            name,
            std::slice::from_raw_parts(vs, vlen),
            std::slice::from_raw_parts(ps, plen),
        )
    }
}
#[no_mangle]
pub extern "C" fn dx_program_delete(name: u32) {
    call(|s| {
        s.programs.remove(&name);
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn dx_input(input: &Input) {
    call(|s| {
        if input.len as usize > NATTR
            || input.attrs[..input.len as usize]
                .iter()
                .any(|a| a.binding as usize >= NSLOT - 1)
        {
            return Err("invalid vertex declaration".into());
        }
        s.input = input.clone();
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn dx_uniform(slot: u32, buffer: u32, start: usize, size: usize) {
    call(|s| {
        if let Some(v) = s.uniforms.get_mut(slot as usize) {
            *v = Uniform {
                buffer,
                start,
                size,
            }
        }
        Ok(())
    })
}
#[no_mangle]
pub extern "C" fn dx_draw(
    target: &Target,
    state: &State,
    cmd: &Command,
    units: &[TextureUnit; NUNIT],
) {
    call(|s| {
        if s.frames == 0 && s.draws == 0 && s.skipped == 0 {
            s.startup.note("Drawing first game geometry");
        }
        s.draw(target, *state, *cmd, units).map_err(|e| {
            s.skipped += 1;
            format!("draw {}: {e}", cmd.program)
        })
    })
}
#[no_mangle]
pub extern "C" fn dx_clear(
    target: &Target,
    color: u32,
    depth: u32,
    rgba: &[f32; 4],
    clip: u32,
    rect: &[i32; 4],
) {
    call(|s| {
        let dst = s.images.target(&mut *s.device, target)?;
        s.screen.clear(
            &mut *s.device,
            &mut s.compiler,
            &dst,
            (color != 0).then_some(*rgba),
            depth != 0,
            (clip != 0).then_some(*rect),
        )
    })
}
#[no_mangle]
pub extern "C" fn dx_blit(
    src: &Attachment,
    from: &[i32; 4],
    dst: &Attachment,
    to: &[i32; 4],
    depth: u32,
    linear: u32,
) {
    call(|s| s.blit(*src, *from, *dst, *to, depth != 0, linear != 0))
}
/// A texture name alone is not proof that its backing allocation worked.
/// Tell the window owner when to rebuild the pair on the next frame.
#[repr(u32)]
#[derive(Debug, Default, PartialEq, Eq)]
pub enum PresentResult {
    #[default]
    Stop,
    Presented,
    Recreate,
}

#[no_mangle]
pub extern "C" fn dx_present(image: u32, depth: u32) -> PresentResult {
    const LIMIT: u8 = 3;
    call(|s| {
        if s.missed == LIMIT {
            return Ok(PresentResult::Stop);
        }
        let result = if depth != 0 && s.device.failure().is_none() && s.images.get(depth).is_err() {
            Err("Window depth texture has no storage".to_string())
        } else {
            s.present(image)
        };
        if let Err(reason) = result {
            s.startup
                .note(format_args!("Presentation failed: {reason}"));
            s.missed += 1;
            if s.device.failure().is_some() || s.missed == LIMIT {
                s.missed = LIMIT;
                let correction = super::startup::recover(s.version, s.frames);
                s.startup.note(correction);
                return Err(format!("Cannot present a frame: {reason}. {correction}"));
            }
            report(reason);
            return Ok(PresentResult::Recreate);
        }
        s.missed = 0;
        Ok(PresentResult::Presented)
    })
}
