// SPDX-License-Identifier: Apache-2.0
//! OpenGL supplies the game's color, depth and motion textures. Vulkan runs
//! NGX on the same physical GPU, then returns the upscaled image to GL.
//! All frame transfers and both semaphore waits stay on the GPU.
mod functions;
mod gpu;
mod shared;

use super::{
    api,
    discovery::Environment,
    sr::{Mode, Session},
    Frame, Result,
};
use ash::vk;
use functions::Gl;
use gpu::Gpu;
use shared::{Semaphore, SharedImage, Transfer};
use std::{
    ffi::{c_void, CStr},
    rc::Rc,
};

fn vk_ok<T>(r: std::result::Result<T, vk::Result>) -> Result<T> {
    r.map_err(|e| format!("Vulkan interop returned {e}"))
}

struct Commands {
    gpu: Rc<Gpu>,
    pool: vk::CommandPool,
    buffer: vk::CommandBuffer,
    fence: vk::Fence,
}
impl Drop for Commands {
    fn drop(&mut self) {
        unsafe {
            self.gpu.device.destroy_fence(self.fence, None);
            self.gpu.device.destroy_command_pool(self.pool, None);
        }
    }
}
impl Commands {
    fn new(gpu: &Rc<Gpu>) -> Result<Self> {
        let pool_info = vk::CommandPoolCreateInfo::default().queue_family_index(gpu.family);
        let pool = vk_ok(unsafe { gpu.device.create_command_pool(&pool_info, None) })?;
        let mut slot = Self {
            pool,
            gpu: gpu.clone(),
            buffer: vk::CommandBuffer::null(),
            fence: vk::Fence::null(),
        };
        let alloc = vk::CommandBufferAllocateInfo::default()
            .command_pool(pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        slot.buffer = vk_ok(unsafe { gpu.device.allocate_command_buffers(&alloc) })?[0];
        let info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
        slot.fence = vk_ok(unsafe { gpu.device.create_fence(&info, None) })?;
        Ok(slot)
    }
    fn begin(&self) -> Result<()> {
        let device = &self.gpu.device;
        let info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        unsafe {
            vk_ok(device.wait_for_fences(&[self.fence], true, 5_000_000_000))?;
            vk_ok(device.reset_command_pool(self.pool, vk::CommandPoolResetFlags::empty()))?;
            vk_ok(device.begin_command_buffer(self.buffer, &info))
        }
    }
    fn barrier(&self, images: &[SharedImage; 4], transfer: Transfer) {
        let barriers = images.each_ref().map(|image| image.barrier(transfer));
        unsafe {
            self.gpu.device.cmd_pipeline_barrier(
                self.buffer,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &barriers,
            );
        }
    }
    fn submit(&self, wait: Option<&Semaphore>, signal: &Semaphore) -> Result<()> {
        let buffers = [self.buffer];
        let done = [signal.vk];
        let ready = wait.map(|s| s.vk);
        let mut info = vk::SubmitInfo::default()
            .command_buffers(&buffers)
            .signal_semaphores(&done);
        let stages = [vk::PipelineStageFlags::ALL_COMMANDS];
        if ready.is_some() {
            info = info
                .wait_semaphores(ready.as_slice())
                .wait_dst_stage_mask(&stages);
        }
        let device = &self.gpu.device;
        unsafe {
            vk_ok(device.end_command_buffer(self.buffer))?;
            vk_ok(device.reset_fences(&[self.fence]))?;
            vk_ok(device.queue_submit(self.gpu.queue, &[info], self.fence))
        }
    }
}

struct Chain {
    commands: [Commands; 3],
    serial: usize,
    images: [SharedImage; 4],
    input: Semaphore,
    output: Semaphore,
    mode: Mode,
    names: [u32; 4],
}

impl Chain {
    fn new(gpu: &Rc<Gpu>, f: &Frame, formats: [u32; 4]) -> Result<Self> {
        let image = |i| {
            let size = if i == 3 { f.display } else { f.render };
            SharedImage::allocate(gpu, formats[i], size, i == 3)
        };
        let chain = Self {
            commands: [
                Commands::new(gpu)?,
                Commands::new(gpu)?,
                Commands::new(gpu)?,
            ],
            serial: 1,
            images: [image(0)?, image(1)?, image(2)?, image(3)?],
            input: Semaphore::new(gpu)?,
            output: Semaphore::new(gpu)?,
            mode: Mode::new(f, formats[0] == functions::RGBA16F),
            names: f.images,
        };
        Ok(chain)
    }
    fn initialize(&self, gl: &Gl) -> Result<()> {
        // GL must not touch any allocation until Vulkan has established
        // its layout and transferred it to the external queue family.
        let cmd = &self.commands[0];
        cmd.begin()?;
        cmd.barrier(&self.images, Transfer::Initial);
        cmd.submit(None, &self.output)?;
        gl.wait(self.output.gl, &self.images.each_ref().map(|i| i.texture))
    }
    fn run(&mut self, gl: &Gl, session: &mut Session, f: &Frame) -> Result<()> {
        let textures = self.images.each_ref().map(|i| i.texture);
        let slot = self.serial % self.commands.len();
        let cmd = &self.commands[slot];
        cmd.begin()?;
        cmd.barrier(&self.images, Transfer::Acquire);
        let resources = self.images.each_ref().map(|i| i.descriptor);
        session.draw_vk(cmd.buffer, f, self.mode, &resources)?;
        cmd.barrier(&self.images, Transfer::Release);
        for (&src, &dst) in f.images[..3].iter().zip(&textures) {
            gl.copy(src, dst, f.render);
        }
        gl.signal(self.input.gl, &textures)?;
        cmd.submit(Some(&self.input), &self.output)?;
        // Never issue a GL wait if submission failed. The engine can still
        // resolve this frame with TAA when the driver refuses the work.
        gl.wait(self.output.gl, &textures)?;
        gl.copy(textures[3], f.images[3], f.display);
        self.serial = self.serial.wrapping_add(1);
        Ok(())
    }
}

pub(super) struct Bridge {
    session: Session,
    chain: Option<Chain>,
    gpu: Rc<Gpu>,
}
impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.gpu.retire();
        self.session.release();
    }
}
impl Bridge {
    pub(super) unsafe fn open(
        env: Environment,
        load: impl FnMut(&CStr) -> *const c_void,
    ) -> Result<Self> {
        let gl = unsafe { Gl::load(load) }?;
        let gpu = Gpu::open(gl, &env)?;
        let session = unsafe {
            Session::vulkan(
                env,
                gpu.entry(),
                gpu.instance(),
                gpu.physical,
                gpu.device.handle(),
            )
        }?;
        eprintln!("DLSS: OpenGL and Vulkan interop ready on the same GPU");
        Ok(Self {
            gpu,
            session,
            chain: None,
        })
    }
    pub(super) fn render(&mut self, f: &Frame) -> Result<()> {
        let gl = &self.gpu.gl;
        let changed = self
            .chain
            .as_ref()
            .is_none_or(|c| c.names != f.images || c.mode != Mode::new(f, c.mode.hdr));
        if changed || f.reset != 0 {
            let formats = gl.formats(f)?;
            let mode = Mode::new(f, formats[0] == functions::RGBA16F);
            if self.chain.as_ref().is_none_or(|c| c.mode != mode) {
                if self.chain.is_some() {
                    self.gpu.retire()?;
                    self.session.release();
                    self.chain.take();
                }
                let chain = self.chain.insert(Chain::new(&self.gpu, f, formats)?);
                chain.initialize(gl)?;
            }
        }
        let chain = self.chain.as_mut().ok_or("Missing OpenGL exchange")?;
        chain.names = f.images;
        chain.run(gl, &mut self.session, f)
    }
}
