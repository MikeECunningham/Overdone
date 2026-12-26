// SPDX-License-Identifier: Apache-2.0
//! Common resolution pass for both game clients. Optional SDK builds only.
//! State is local to the rendering thread and must be shut down before
//! dropping its current graphics context.
pub(crate) mod api;
pub(crate) mod discovery;
#[cfg(windows)]
mod dx;
mod gl;
mod sr;

use discovery::Environment;
use std::{
    cell::RefCell,
    ffi::{c_void, CStr},
    path::Path,
};
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct Frame {
    /// Native GL names or the D3D renderer's logical names. Color, depth,
    /// motion, then the full resolution FP16 output.
    pub images: [u32; 4],
    pub render: [u32; 2],
    pub display: [u32; 2],
    pub jitter: [f32; 2],
    pub motion_scale: [f32; 2],
    pub quality: i32,
    pub preset: u32,
    pub reset: u32,
    pub elapsed_ms: f32,
}
impl Frame {
    fn valid(&self) -> bool {
        self.images
            .iter()
            .enumerate()
            .all(|(i, &t)| t != 0 && !self.images[..i].contains(&t))
            && self
                .render
                .into_iter()
                .zip(self.display)
                .all(|(x, y)| x > 0 && x <= y && y <= 16384)
            && self
                .jitter
                .iter()
                .chain(&self.motion_scale)
                .all(|x| x.is_finite())
            && self.elapsed_ms.is_finite()
            && self.elapsed_ms >= 0.0
            && matches!(self.quality, 0..=3 | 5)
    }
}

#[derive(Default)]
enum Backend {
    #[default]
    Cold,
    Unavailable,
    Gl(Box<gl::Bridge>),
    #[cfg(windows)]
    Dx(Box<dx::Bridge>),
}
thread_local! { static STATE: RefCell<Backend> = const { RefCell::new(Backend::Cold) }; }

/// The context must be active on this thread, and stay current up to shutdown.
pub(crate) unsafe fn available(
    direct: bool,
    base: &Path,
    debug: bool,
    load: impl FnMut(&CStr) -> *const c_void,
) -> bool {
    STATE.with_borrow_mut(|state| {
        match state {
            Backend::Unavailable => return false,
            Backend::Gl(_) => return !direct,
            #[cfg(windows)]
            Backend::Dx(_) => return direct,
            Backend::Cold => (),
        }
        let env = Environment::new(base, debug);
        let opened = if direct {
            #[cfg(windows)]
            {
                dx::Bridge::open(env).map(Box::new).map(Backend::Dx)
            }
            #[cfg(not(windows))]
            {
                Err("Direct3D unavailable on this platform".to_owned())
            }
        } else {
            unsafe { gl::Bridge::open(env, load) }
                .map(Box::new)
                .map(Backend::Gl)
        };
        match opened {
            Ok(backend) => {
                *state = backend;
                true
            }
            Err(e) => {
                eprintln!("DLSS unavailable: {e}. Using temporal AA.");
                *state = Backend::Unavailable;
                false
            }
        }
    })
}
pub(crate) fn draw(f: &Frame) -> bool {
    if !f.valid() {
        return false;
    }
    STATE.with_borrow_mut(|state| {
        let result = match state {
            Backend::Gl(bridge) => bridge.render(f),
            #[cfg(windows)]
            Backend::Dx(bridge) => bridge.render(f),
            _ => return false,
        };
        if let Err(e) = result {
            eprintln!("DLSS stopped: {e}. Using temporal AA.");
            *state = Backend::Unavailable;
            false
        } else {
            true
        }
    })
}

pub(crate) fn shutdown() {
    STATE.with_borrow_mut(|s| *s = Backend::Cold);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_before_calling_the_driver() {
        let frame = Frame {
            images: [1, 2, 3, 4],
            render: [1280, 720],
            display: [1920, 1080],
            jitter: [0.1, -0.2],
            motion_scale: [-1280., -720.],
            quality: 2,
            preset: 0,
            reset: 1,
            elapsed_ms: 16.66,
        };
        assert!(frame.valid());
        for f in [
            Frame {
                display: [0, 0],
                ..frame
            },
            Frame {
                images: [0, 2, 3, 4],
                ..frame
            },
            Frame {
                images: [3, 2, 3, 4],
                ..frame
            },
            Frame {
                images: [1, 2, 3, 1],
                ..frame
            },
            Frame {
                quality: 7,
                ..frame
            },
            Frame {
                jitter: [f32::NAN, 0.],
                ..frame
            },
            Frame {
                elapsed_ms: -1.,
                ..frame
            },
            Frame {
                render: [3840, 2160],
                ..frame
            },
        ] {
            assert!(!f.valid());
        }
        // Changing jitter or cutting to another camera resets temporal
        // history without discarding the allocated reconstruction feature.
        let old = sr::Mode::new(&frame, true);
        let mut next = Frame {
            reset: 0,
            jitter: [-0.1, 0.2],
            ..frame
        };
        assert!(old == sr::Mode::new(&next, true));
        next.quality = 5;
        assert!(old != sr::Mode::new(&next, true));
        next.quality = 2;
        next.display = [2560, 1440];
        assert!(old != sr::Mode::new(&next, true));
    }
}
