// SPDX-License-Identifier: Apache-2.0
//! Only direct-state-access entry points. Neither the framebuffer nor the
//! game's texture unit, sampler and program caches change during the transfer.
use super::{Frame, Result};
use std::{
    ffi::{c_void, CStr},
    ptr,
};

const TEXTURE_2D: u32 = 0x0de1;
pub const RGBA16F: u32 = 0x881a;
pub const RG16F: u32 = 0x822f;
pub const D32F: u32 = 0x8cac;
pub const RGBA8: u32 = 0x8058;
const GENERAL: u32 = 0x958d;
const UUID: u32 = 0x9597;
const NUM_UUIDS: u32 = 0x9596;
const DEDICATED: u32 = 0x9581;
const TILING: u32 = 0x9580;
const OPTIMAL: i32 = 0x9584;
#[cfg(not(windows))]
use std::os::fd::{AsRawFd, OwnedFd as Handle};
#[cfg(windows)]
use std::os::windows::io::{AsRawHandle, OwnedHandle as Handle};
#[cfg(windows)]
pub type External = *mut c_void;
#[cfg(not(windows))]
pub type External = i32;
#[cfg(windows)]
const MEMORY_KIND: u32 = 0x9587; // opaque Win32 NT handle
#[cfg(not(windows))]
const MEMORY_KIND: u32 = 0x9586; // opaque file descriptor

macro_rules! functions {
    ($( $name:ident : $sig:ty ; $symbol:expr ),+ $(,)?) => {
        #[derive(Clone, Copy)]
        pub struct Gl { $( $name: $sig, )+ }
        impl Gl {
            // SAFETY: caller supplies the proc resolver of the current GL
            // context. Load once and never use after that context is lost.
            pub unsafe fn load(mut resolve: impl FnMut(&CStr) -> *const c_void) -> Result<Self> {
                $( let symbol: &CStr = $symbol;
                   let addr = resolve(symbol);
                   if addr.is_null() { return Err(format!("OpenGL does not expose {symbol:?}")); }
                   let $name = unsafe { std::mem::transmute::<*const c_void,$sig>(addr) }; )+
                let gl = Self { $( $name, )+ };
                gl.check_extensions()?;
                Ok(gl)
            }
        }
    };
}

type NameList = unsafe extern "system" fn(i32, *mut u32);
type Delete = unsafe extern "system" fn(i32, *const u32);
type Transfer = unsafe extern "system" fn(u32, u32, *const u32, u32, *const u32, *const u32);
functions! {
    integer: unsafe extern "system" fn(u32,*mut i32) ; c"glGetIntegerv",
    string: unsafe extern "system" fn(u32,u32)->*const i8 ; c"glGetStringi",
    error: unsafe extern "system" fn()->u32 ; c"glGetError",
    bytes: unsafe extern "system" fn(u32,u32,*mut u8) ; c"glGetUnsignedBytei_vEXT",
    gen_memory: NameList ; c"glCreateMemoryObjectsEXT",
    delete_memory: Delete ; c"glDeleteMemoryObjectsEXT",
    memory_param: unsafe extern "system" fn(u32,u32,*const i32) ; c"glMemoryObjectParameterivEXT",
    memory_import: unsafe extern "system" fn(u32,u64,u32,External) ;
        if cfg!(windows) { c"glImportMemoryWin32HandleEXT" } else { c"glImportMemoryFdEXT" },
    texture_param: unsafe extern "system" fn(u32,u32,i32) ; c"glTextureParameteri",
    create_textures: unsafe extern "system" fn(u32,i32,*mut u32) ; c"glCreateTextures",
    delete_textures: Delete ; c"glDeleteTextures",
    storage: unsafe extern "system" fn(u32,i32,u32,i32,i32,u32,u64) ; c"glTextureStorageMem2DEXT",
    level: unsafe extern "system" fn(u32,i32,u32,*mut i32) ; c"glGetTextureLevelParameteriv",
    copy_image: unsafe extern "system" fn(u32,u32,i32,i32,i32,i32,u32,u32,i32,i32,i32,i32,i32,i32,i32) ; c"glCopyImageSubData",
    gen_semaphores: NameList ; c"glGenSemaphoresEXT",
    delete_semaphores: Delete ; c"glDeleteSemaphoresEXT",
    semaphore_import: unsafe extern "system" fn(u32,u32,External) ;
        if cfg!(windows) { c"glImportSemaphoreWin32HandleEXT" } else { c"glImportSemaphoreFdEXT" },
    signal: Transfer ; c"glSignalSemaphoreEXT",
    wait: Transfer ; c"glWaitSemaphoreEXT",
    flush: unsafe extern "system" fn() ; c"glFlush",
    finish: unsafe extern "system" fn() ; c"glFinish",
}

impl Gl {
    fn check_extensions(&self) -> Result<()> {
        const NUM_EXTENSIONS: u32 = 0x821d;
        const EXTENSIONS: u32 = 0x1f03;
        let mut n = 0;
        let required = if cfg!(windows) {
            [c"GL_EXT_memory_object_win32", c"GL_EXT_semaphore_win32"]
        } else {
            [c"GL_EXT_memory_object_fd", c"GL_EXT_semaphore_fd"]
        };
        unsafe {
            (self.integer)(NUM_EXTENSIONS, &mut n);
        }
        for name in required {
            if !(0..n).any(|i| unsafe {
                let p = (self.string)(EXTENSIONS, i as u32);
                !p.is_null() && CStr::from_ptr(p) == name
            }) {
                return Err(format!("Missing OpenGL extension {name:?}"));
            }
        }
        self.check("context check")
    }
    fn check(&self, op: &str) -> Result<()> {
        match unsafe { (self.error)() } {
            0 => Ok(()),
            error => Err(format!("OpenGL {op} returned {error:#x}")),
        }
    }
    pub fn adapters(&self) -> Result<Vec<[u8; 16]>> {
        let mut count = 0;
        unsafe {
            (self.integer)(NUM_UUIDS, &mut count);
        }
        if !(1..=32).contains(&count) {
            return Err("No OpenGL device UUIDs".into());
        }
        let mut ids = vec![[0; 16]; count as usize];
        for (i, uuid) in ids.iter_mut().enumerate() {
            unsafe {
                (self.bytes)(UUID, i as u32, uuid.as_mut_ptr());
            }
        }
        self.check("device identity")?;
        Ok(ids)
    }
    fn info(&self, texture: u32) -> ([u32; 2], u32) {
        let get = |key| {
            let mut value = 0;
            unsafe {
                (self.level)(texture, 0, key, &mut value);
            }
            value as u32
        };
        ([get(0x1000), get(0x1001)], get(0x1003))
    }
    pub fn formats(&self, f: &Frame) -> Result<[u32; 4]> {
        let mut result = [0; 4];
        for (i, &id) in f.images.iter().enumerate() {
            let (size, mut format) = self.info(id);
            let expected = if i == 3 { f.display } else { f.render };
            // An unsized GL_RGBA allocation uses normalized RGBA8 storage.
            if format == 0x1908 {
                format = RGBA8;
            }
            if size != expected {
                return Err(format!(
                    "OpenGL input {i}: expected {expected:?}, got {size:?}"
                ));
            }
            result[i] = format;
        }
        self.check("texture formats")?;
        match result {
            [RGBA16F | RGBA8, D32F, RG16F, RGBA16F] => Ok(result),
            _ => Err(format!("Incompatible OpenGL texture formats {result:x?}")),
        }
    }
    pub fn copy(&self, src: u32, dst: u32, [w, h]: [u32; 2]) {
        unsafe {
            (self.copy_image)(
                src, TEXTURE_2D, 0, 0, 0, 0, dst, TEXTURE_2D, 0, 0, 0, 0, w as i32, h as i32, 1,
            );
        }
    }
    pub fn finish(&self) {
        unsafe {
            (self.finish)();
        }
    }
    pub fn signal(&self, semaphore: u32, textures: &[u32; 4]) -> Result<()> {
        unsafe {
            (self.signal)(
                semaphore,
                0,
                ptr::null(),
                4,
                textures.as_ptr(),
                [GENERAL; 4].as_ptr(),
            );
            // Enqueue the signal before Vulkan is permitted to wait on it.
            (self.flush)();
        }
        self.check("input transfer")
    }
    pub fn wait(&self, semaphore: u32, textures: &[u32; 4]) -> Result<()> {
        unsafe {
            (self.wait)(
                semaphore,
                0,
                ptr::null(),
                4,
                textures.as_ptr(),
                [GENERAL; 4].as_ptr(),
            );
        }
        self.check("output transfer")
    }

    /// GL takes ownership of a Unix descriptor only on a successful import.
    /// NT handles always remain ours. Check preceding calls separately so
    /// an earlier error cannot make us close an already-consumed descriptor.
    fn import(&self, handle: Handle, op: &str, transfer: impl FnOnce(External)) -> Result<()> {
        self.check("before external handle import")?;
        #[cfg(windows)]
        transfer(handle.as_raw_handle());
        #[cfg(not(windows))]
        transfer(handle.as_raw_fd());
        self.check(op)?;
        #[cfg(not(windows))]
        std::mem::forget(handle);
        Ok(())
    }

    pub fn texture(
        &self,
        format: u32,
        [w, h]: [u32; 2],
        bytes: u64,
        handle: Handle,
    ) -> Result<u32> {
        let mut mem = 0;
        let mut id = 0;
        unsafe {
            (self.gen_memory)(1, &mut mem);
            (self.memory_param)(mem, DEDICATED, &1);
            let imported = self.import(handle, "import image memory", |raw| {
                (self.memory_import)(mem, bytes, MEMORY_KIND, raw)
            });
            if imported.is_ok() {
                (self.create_textures)(TEXTURE_2D, 1, &mut id);
                (self.texture_param)(id, TILING, OPTIMAL);
                (self.storage)(id, 1, format, w as i32, h as i32, mem, 0);
            }
            // Storage retains the imported memory until texture deletion.
            (self.delete_memory)(1, &mem);
            if let Err(error) = imported.and_then(|_| self.check("external texture storage")) {
                self.destroy_texture(id);
                return Err(error);
            }
        }
        Ok(id)
    }
    pub fn semaphore(&self, handle: Handle) -> Result<u32> {
        let mut id = 0;
        let imported = unsafe {
            (self.gen_semaphores)(1, &mut id);
            self.import(handle, "import semaphore", |raw| {
                (self.semaphore_import)(id, MEMORY_KIND, raw)
            })
        };
        if let Err(err) = imported {
            self.destroy_semaphore(id);
            return Err(err);
        }
        Ok(id)
    }
    pub fn destroy_texture(&self, id: u32) {
        if id != 0 {
            unsafe { (self.delete_textures)(1, &id) }
        }
    }
    pub fn destroy_semaphore(&self, id: u32) {
        if id != 0 {
            unsafe { (self.delete_semaphores)(1, &id) }
        }
    }
}
