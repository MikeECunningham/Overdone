// SPDX-License-Identifier: Apache-2.0
//! Direct3D uses native NGX calls on the current graphics device. No
//! second adapter, Vulkan runtime, readback, or per-frame queue drain.
use super::super::driver::upscale::NativeDevice;
use super::{
    sr::{Direct, Mode, Session},
    Environment, Frame, Result,
};

pub(super) struct Bridge {
    // Drop the feature and shut down NGX before dropping the device ref.
    session: Session,
    device: NativeDevice,
}
impl Bridge {
    pub(super) fn open(env: Environment) -> Result<Self> {
        let device = NativeDevice::current()?;
        let twelve = matches!(device, NativeDevice::Twelve(_));
        let direct = Direct::new(device.as_raw(), twelve);
        // SAFETY: we own a strong reference to the exact device for this API.
        let session = unsafe { Session::direct(env, direct) }?;
        eprintln!(
            "DLSS: native Direct3D {} ready",
            if twelve { 12 } else { 11 }
        );
        Ok(Self { session, device })
    }

    pub(super) fn render(&mut self, f: &Frame) -> Result<()> {
        let mode = Mode::new(f, true);
        if self.session.mode().is_some_and(|old| old != mode) {
            self.device.drain()?;
            self.session.release();
        }
        self.device
            .record(f.images, f.render, f.display, |cmd, images| {
                // SAFETY: the renderer has verified device identity, formats,
                // sizes and bindings. All four images live until GPU retirement.
                unsafe { self.session.draw_dx(cmd, f, mode, images) }
            })
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        if self.session.mode().is_some() {
            if let Err(e) = self.device.drain() {
                eprintln!("DLSS shutdown: {e}");
            }
        }
    }
}
