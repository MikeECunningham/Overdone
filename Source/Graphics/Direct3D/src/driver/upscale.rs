// SPDX-License-Identifier: Apache-2.0
//! Run an optional compute resolve on the same device and queue as the game.
//! Only the device reference can survive a call. Scene storage, native
//! textures and the command list are borrowed until the callback returns.
use super::{api, gl::*, scene::Scene, types::*};
use std::ffi::c_void;
use windows::{
    core::Interface,
    Win32::Graphics::{Direct3D11::ID3D11Device, Direct3D12::ID3D12Device},
};

#[derive(PartialEq)]
pub enum NativeDevice {
    Eleven(ID3D11Device),
    Twelve(ID3D12Device),
}

pub(super) type Dispatch<'a> = dyn FnMut(*mut c_void, [*mut c_void; 4]) -> Result + 'a;

impl NativeDevice {
    pub fn current() -> Result<Self> {
        api::with_scene(|s| Ok(s.device.native()))
    }

    pub fn as_raw(&self) -> *mut c_void {
        match self {
            Self::Eleven(d) => d.as_raw(),
            Self::Twelve(d) => d.as_raw(),
        }
    }

    pub fn drain(&self) -> Result {
        api::with_scene(|s| {
            if s.device.native() != *self {
                return Err("Direct3D device changed while upscaling".into());
            }
            s.device.drain_external()
        })
    }

    /// The callback may record work only in this context. Images are
    /// ordered as HDR color, reversed depth, motion, writable HDR output.
    pub fn record(
        &self,
        names: [u32; 4],
        render: [u32; 2],
        display: [u32; 2],
        mut dispatch: impl FnMut(*mut c_void, [*mut c_void; 4]) -> Result,
    ) -> Result {
        api::with_scene(|scene| {
            if scene.device.native() != *self {
                return Err("Direct3D device changed while upscaling".into());
            }
            resolve(scene, names, render, display, &mut dispatch)
        })
    }
}

pub(super) fn resolve(
    s: &mut Scene,
    names: [u32; 4],
    render: [u32; 2],
    display: [u32; 2],
    dispatch: &mut Dispatch<'_>,
) -> Result {
    let mut views = [View::default(); 4];
    for (i, name) in names.into_iter().enumerate() {
        let (view, image) = s.images.get(name)?;
        let expected = [RGBA16F, DEPTH_COMPONENT32F, RG16F, RGBA16F][i];
        let size = if i == 3 { display } else { render };
        // NGX gets resources, not SRVs. It must see mip zero and the same
        // format and dimensions as the game. Reject aliased input/output.
        if image.kind != TEXTURE_2D
            || image.samples != 1
            || image.layers != 1
            || view.mip != 0
            || view.format != expected
            || image.format != super::formats::Format::new(expected)?
            || size != [image.width, image.height]
            || (i == 3 && !image.writable)
            || views[..i].iter().any(|v| v.id == view.id)
        {
            return Err(format!(
                "Invalid Direct3D upscaler texture {i}: {image:?}, expected {size:?}"
            ));
        }
        views[i] = view;
    }
    for &view in &views[..3] {
        s.images.prepare(&mut *s.device, view)?;
    }
    // No initial clear is needed. A successful full frame resolve defines
    // precisely the top mip, which must not be cleared on the next read.
    s.device.resolve(views, dispatch)?;
    s.images.written(views[3]);
    Ok(())
}
