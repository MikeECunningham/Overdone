// SPDX-License-Identifier: Apache-2.0
//! CPU-side handles, uniform ranges and binding state shared by both drivers.
use super::{
    adapter::Adapter,
    d11::D11,
    d12::D12,
    formats::Format,
    fxc::Compiler,
    gl::*,
    images::{Images, Transfer},
    screen::Screen,
    startup::{prepare, Startup},
    types::*,
};
use std::{collections::HashMap, ops::Range, path::PathBuf, time::Duration};
use windows::Win32::Foundation::HWND;

pub struct Buffer {
    pub data: Vec<u8>,
    dirty: Option<Range<usize>>,
    allocated: bool,
}
impl Buffer {
    pub fn mark(&mut self, offset: usize, size: usize) -> Result {
        let end = offset
            .checked_add(size)
            .filter(|&n| n <= self.data.len())
            .ok_or("mapped range outside buffer")?;
        if let Some(old) = &mut self.dirty {
            old.start = old.start.min(offset);
            old.end = old.end.max(end)
        } else {
            self.dirty = Some(offset..end)
        }
        Ok(())
    }
    fn flush(&mut self, device: &mut dyn Device, id: u32) -> Result {
        if self.data.is_empty() {
            return Ok(());
        }
        if let Some(range) = self
            .dirty
            .clone()
            .or_else(|| (!self.allocated).then_some(0..self.data.len()))
        {
            if !range.is_empty() {
                device.buffer(
                    id,
                    self.data.len() as u32,
                    range.start as u32,
                    &self.data[range],
                )?;
                self.allocated = true;
            }
            self.dirty = None;
        }
        Ok(())
    }
}
const FAN_BUFFER: u32 = u32::MAX - 1;

/// Test the actual window, final shader, command queue and display while
/// the engine can still recreate the window on another backend.
/// A black frame here isn't a game frame or a simulation tick.
fn first_frame(
    device: &mut dyn Device,
    compiler: &mut Compiler,
    screen: &mut Screen,
    [w, h]: [u32; 2],
    startup: &mut Startup,
) -> Result {
    startup.note("Preparing display shader");
    let mut images = Images::default();
    images.create(1, TEXTURE_2D);
    images.allocate(device, 1, 1, RGBA8, [1, 1, 1], 1, false)?;
    let (pixel, desc) = images.get(1)?;
    let mut src = Surface {
        width: 1,
        height: 1,
        samples: 1,
        count: 1,
        ..Default::default()
    };
    src.colors[0] = pixel;
    device.clear(&src, Some([0.; 4]), false)?;
    screen.blit(
        device,
        compiler,
        pixel,
        desc,
        [0, 1, 1, 0],
        Surface::backbuffer(w, h),
        [0, 0, w as i32, h as i32],
        false,
    )?;
    startup.note("Submitting display check");
    device.present(false)?;
    // Menu assets use block-compressed mip tails. DX12 validates their
    // copies when closing the command list. Exercise that path
    // while it is still possible to recreate the window on another device.
    // The readback also waits for the display submission above.
    startup.note("Checking compressed texture transfers");
    images.create(2, TEXTURE_2D);
    images.allocate(
        device,
        2,
        2,
        COMPRESSED_RGBA_S3TC_DXT5_EXT,
        [4, 4, 1],
        1,
        false,
    )?;
    let block = [0x5a; 16];
    let mut output = [0; 16];
    images.transfer(device, 2, 1, [0; 3], [2, 2, 1], Transfer::Write(&block))?;
    images.transfer(device, 2, 1, [0; 3], [2, 2, 1], Transfer::Read(&mut output))?;
    if block != output {
        return Err("Compressed texture readback did not match the upload".into());
    }
    images.delete(device, 2);
    images.delete(device, 1);
    Ok(())
}

pub struct Scene {
    pub version: u32,
    pub device: Box<dyn Device>,
    pub images: Images,
    pub samplers: HashMap<u32, Sampler>,
    pub buffers: HashMap<u32, Buffer>,
    pub programs: HashMap<u32, Program>,
    pub compiler: Compiler,
    pub input: Input,
    pub uniforms: [Uniform; NUNIT],
    pub screen: Screen,
    pub size: [u32; 2],
    pub frames: u64,
    pub missed: u8,
    pub draws: u64,
    pub skipped: u64,
    pub uploads: u64,
    pub uploaded: u64,
    pub vsync: bool,
    pub startup: Startup,
}
impl Scene {
    pub fn new(
        version: u32,
        window: HWND,
        vsync: bool,
        dir: Option<PathBuf>,
        pump: impl Fn(),
    ) -> Result<Self> {
        let mut startup = Startup::begin(dir.as_deref(), version, vsync);
        startup.note("Processing initial window events");
        pump();
        startup.note("Enumerating DXGI adapters");
        let adapters = Adapter::enumerate(window).inspect_err(|e| startup.note(e))?;
        let mut errors = Vec::new();
        let mut compiler = Compiler::new(dir);
        for adapter in adapters {
            let size = adapter.size().map(|v| v.max(1));
            let name = adapter.name.clone();
            startup.note(format_args!(
                "Trying {} at {} x {}",
                adapter.name, size[0], size[1]
            ));
            let device: Result<Box<dyn Device>> = match version {
                11 => D11::new(adapter).map(|v| Box::new(v) as Box<dyn Device>),
                12 => {
                    startup.note("Creating Direct3D 12 device and command queue");
                    let gpu = adapter.gpu.clone();
                    // Unsupported adapters can be skipped. If the driver
                    // itself stops responding, don't start another worker.
                    let created = prepare(Duration::from_secs(12), move || D12::create(gpu), &pump)
                        .inspect_err(|e| startup.note(e))?;
                    created
                        .and_then(|pair| D12::new(adapter, pair, &mut startup))
                        .map(|v| Box::new(v) as Box<dyn Device>)
                }
                _ => return Err("unknown Direct3D version".into()),
            };
            let mut device = match device {
                Ok(d) => d,
                Err(e) => {
                    startup.note(format_args!("Device creation failed: {e}"));
                    errors.push(format!("{name}: {e}"));
                    continue;
                }
            };
            let mut screen = Screen::default();
            if let Err(e) =
                first_frame(&mut *device, &mut compiler, &mut screen, size, &mut startup)
            {
                // Do not reuse a window with an existing flip-model swap chain.
                startup.note(format_args!("Display check failed: {e}"));
                return Err(format!("{name}: {e}"));
            }
            pump();
            startup.note("Device ready, loading game");
            return Ok(Self {
                version,
                device,
                images: Images::default(),
                samplers: HashMap::new(),
                buffers: HashMap::new(),
                programs: HashMap::new(),
                compiler,
                input: Input::default(),
                uniforms: [Uniform::default(); NUNIT],
                screen,
                size,
                frames: 0,
                missed: 0,
                draws: 0,
                skipped: 0,
                uploads: 0,
                uploaded: 0,
                vsync,
                startup,
            });
        }
        startup.note("No working device");
        Err(errors.join(" / "))
    }
    pub fn buffer(&mut self, name: u32, len: usize, data: Option<&[u8]>) -> Result {
        if len > i32::MAX as usize {
            return Err("buffer too large".into());
        }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(len).map_err(|e| e.to_string())?;
        if let Some(src) = data {
            bytes.extend_from_slice(src)
        } else {
            bytes.resize(len, 0)
        }
        self.device.drop_buffer(name);
        self.buffers.insert(
            name,
            Buffer {
                data: bytes,
                dirty: data.map(|_| 0..len),
                allocated: false,
            },
        );
        Ok(())
    }
    pub fn get_buffer(&mut self, id: u32) -> Result<&mut Buffer> {
        self.buffers
            .get_mut(&id)
            .ok_or_else(|| format!("buffer {id} is no longer live"))
    }
    pub fn buffer_view(&mut self, name: u32, format: u32, buffer: u32) -> Result {
        Format::new(format)?;
        self.images.delete(&mut *self.device, name);
        self.images.views.insert(
            name,
            View {
                id: buffer,
                format,
                kind: TEXTURE_BUFFER,
                ..Default::default()
            },
        );
        Ok(())
    }
    pub fn present(&mut self, name: u32) -> Result {
        if self.frames == 0 {
            self.startup.note("Presenting first game frame");
        }
        if let Some(reason) = self.device.failure() {
            return Err(reason.to_owned());
        }
        let (mut src, desc) = self.images.get(name)?;
        let [w, h] = [desc.width, desc.height];
        if self.size != [w, h] {
            self.device.resize(w, h)?;
            self.size = [w, h];
        }
        src.levels = 1;
        self.images.prepare(&mut *self.device, src)?;
        self.screen.blit(
            &mut *self.device,
            &mut self.compiler,
            src,
            desc,
            [0, h as i32, w as i32, 0],
            Surface::backbuffer(w, h),
            [0, 0, w as i32, h as i32],
            false,
        )?;
        self.device.present(self.vsync)?;
        self.frames += 1;
        if self.frames <= 120 {
            self.startup.presented(self.frames);
        }
        Ok(())
    }
    pub fn blit(
        &mut self,
        src: Attachment,
        from: [i32; 4],
        dst: Attachment,
        to: [i32; 4],
        depth: bool,
        linear: bool,
    ) -> Result {
        let (v, d) = self.images.attachment(src)?;
        let target = if depth {
            Target {
                depth: dst,
                ..Default::default()
            }
        } else {
            Target {
                colors: [dst; MAX_MRT],
                count: 1,
                ..Default::default()
            }
        };
        self.images.prepare(&mut *self.device, v)?;
        let out = self.images.target(&mut *self.device, &target)?;
        if v.overlaps(out.colors[0]) || v.overlaps(out.depth) {
            return Err("blit source is also the destination".into());
        }
        self.screen.blit(
            &mut *self.device,
            &mut self.compiler,
            v,
            d,
            from,
            out,
            to,
            linear,
        )
    }
    // Direct3D has no fan primitive or byte-sized indices. Convert just
    // these draws into a scratch index buffer, preserving vertex offsets.
    fn indices(&mut self, c: &mut Command) -> Result<Option<Input>> {
        let indexed = c.index_type != 0;
        let width = match c.index_type {
            0 => 0,
            UNSIGNED_BYTE => 1,
            UNSIGNED_SHORT => 2,
            UNSIGNED_INT => 4,
            _ => return Err("invalid index format".into()),
        };
        let count = c.count as usize;
        let bytes = if indexed {
            let start = c.offset as usize;
            self.buffers
                .get(&self.input.indices)
                .and_then(|b| b.data.get(start..start + count * width))
                .ok_or("index stream too short")?
        } else {
            &[]
        };
        if c.topology != TRIANGLE_FAN && c.index_type != UNSIGNED_BYTE {
            return Ok(None);
        }
        let value = |i: usize| match width {
            0 => c.first.wrapping_add(i as u32),
            1 => u32::from(bytes[i]),
            2 => u16::from_le_bytes(bytes[2 * i..2 * i + 2].try_into().unwrap()) as u32,
            _ => u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()),
        };
        let mut dst = Vec::new();
        if c.topology == TRIANGLE_FAN {
            for i in 2..count {
                for n in [0, i - 1, i] {
                    dst.extend_from_slice(&value(n).to_le_bytes())
                }
            }
            c.topology = TRIANGLES;
        } else {
            for i in 0..count {
                dst.extend_from_slice(&value(i).to_le_bytes())
            }
        }
        c.index_type = UNSIGNED_INT;
        c.first = 0;
        c.offset = 0;
        c.count = (dst.len() / 4) as u32;
        if c.count == 0 {
            return Ok(None);
        }
        if self
            .buffers
            .get(&FAN_BUFFER)
            .is_none_or(|b| b.data.len() < dst.len())
        {
            self.buffer(FAN_BUFFER, dst.len().next_power_of_two(), None)?;
        }
        let b = self.get_buffer(FAN_BUFFER)?;
        b.data[..dst.len()].copy_from_slice(&dst);
        b.mark(0, dst.len())?;
        let mut input = self.input.clone();
        input.indices = FAN_BUFFER;
        Ok(Some(input))
    }
    pub fn draw(
        &mut self,
        target: &Target,
        mut state: State,
        mut cmd: Command,
        units: &[TextureUnit; NUNIT],
    ) -> Result {
        if cmd.count == 0 || cmd.instances == 0 || state.viewport[2] <= 0 || state.viewport[3] <= 0
        {
            return Ok(());
        }
        let dst = self.images.target(&mut *self.device, target)?;
        let converted = self.indices(&mut cmd)?;
        if cmd.count == 0 {
            return Ok(());
        }
        let input = converted.as_ref().unwrap_or(&self.input);
        let program = self
            .programs
            .get(&cmd.program)
            .ok_or_else(|| format!("unavailable program {}", cmd.program))?;
        let mut samples = [Sample::default(); NUNIT];
        let mut ensure =
            |device: &mut dyn Device, id: u32, offset: u32, stream: Option<usize>| -> Result {
                if id == 0 {
                    return Ok(());
                }
                let buf = self
                    .buffers
                    .get_mut(&id)
                    .ok_or_else(|| format!("unknown draw buffer {id}"))?;
                if offset as usize >= buf.data.len() {
                    return Err("draw stream outside buffer".into());
                }
                if stream.is_some_and(|end| end <= buf.data.len()) {
                    return Ok(());
                }
                buf.flush(device, id)
            };
        if cmd.index_type != 0 {
            ensure(&mut *self.device, input.indices, cmd.offset, None)?
        }
        let mut streamed = [const { None }; NSLOT];
        for (i, s) in input.streams.iter().enumerate() {
            // The CPU mirrors the ring buffers. DX12 can bind the referenced
            // slice directly in its fenced upload arena, avoiding a resource
            // transition and a GPU copy between every two tree batches.
            if self.version == 12 && s.divisor != 0 {
                streamed[i] = input.instance_range(i, cmd.instances);
            }
            ensure(
                &mut *self.device,
                s.buffer,
                s.offset,
                streamed[i].as_ref().map(|r| r.end),
            )?;
        }
        if state.style.test == 0 {
            state.style.write = 0
        }
        for &unit in program.vs.images.iter().chain(&program.ps.images) {
            let i = unit as usize;
            let u = units[i];
            let view = self
                .images
                .views
                .get(&u.texture)
                .copied()
                .unwrap_or_default();
            if view.kind == TEXTURE_BUFFER {
                ensure(&mut *self.device, view.id, 0, None)?
            }
            if dst.outputs().iter().any(|&a| a.overlaps(view))
                || (state.style.write != 0 && dst.depth.overlaps(view))
            {
                continue;
            }
            self.images.prepare(&mut *self.device, view)?;
            samples[i] = Sample {
                view,
                sampler: self.samplers.get(&u.sampler).copied().unwrap_or_default(),
            };
        }
        let mut instances: [&[u8]; NSLOT] = [&[]; NSLOT];
        for (i, range) in streamed.into_iter().enumerate() {
            if let Some(range) = range {
                let id = input.streams[i].buffer;
                // Short final strides were flushed as regular buffers above.
                instances[i] = self.buffers[&id].data.get(range).unwrap_or_default();
            }
        }
        let mut blocks: [&[u8]; NUNIT] = [&[]; NUNIT];
        for &slot in program.vs.blocks.iter().chain(&program.ps.blocks) {
            let u = self.uniforms[slot as usize];
            if u.buffer == 0 {
                continue;
            }
            if let Some(b) = self.buffers.get(&u.buffer) {
                blocks[slot as usize] = b
                    .data
                    .get(u.start..u.start.saturating_add(u.size))
                    .ok_or("uniform range outside buffer")?;
            }
        }
        self.device.draw(&Packet {
            dst,
            program,
            state,
            input,
            instances: &instances,
            cmd,
            samples: &samples,
            blocks: &blocks,
        })?;
        self.draws += 1;
        Ok(())
    }
}
