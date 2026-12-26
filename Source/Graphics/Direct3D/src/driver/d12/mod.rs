// SPDX-License-Identifier: Apache-2.0
//! Native D3D12 backend. Draws, transfers, resolves and presentation are
//! ordered on a single direct queue. Only readback, resource pressure,
//! swap-chain resize and teardown can force a CPU wait.
mod memory;
mod pipeline;
mod queries;
mod sync;
mod timestamps;
mod views;
use super::{
    adapter::{error, Adapter},
    formats,
    gl::*,
    startup::Startup,
    types::*,
};
use memory::*;
use pipeline::Pipelines;
use std::{collections::HashMap, mem::ManuallyDrop, ptr};
use windows::{
    core::{s, Interface},
    Win32::{
        Foundation::{CloseHandle, HANDLE, RECT},
        Graphics::{
            Direct3D::*,
            Direct3D12::*,
            Dxgi::{Common::*, *},
        },
        System::Threading::CreateEventW,
    },
};

const IN_FLIGHT: usize = 3;
struct Event(HANDLE);
impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}
pub struct D12 {
    adapter: Adapter,
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    swap: IDXGISwapChain3,
    back: Vec<(ID3D12Resource, D3D12_RESOURCE_STATES)>,
    batches: Vec<Batch>,
    batch: usize,
    serial: u64,
    fence: ID3D12Fence,
    event: Event,
    failure: Option<String>,
    images: HashMap<u32, Texture>,
    buffers: HashMap<u32, Buffer>,
    pipelines: Pipelines,
    bound: Bound,
    rtv: Heap,
    dsv: Heap,
    queries: queries::Queries,
    clock: u64,
    timestamps: Option<timestamps::Timestamps>,
}

// State belongs to a single recording, never to the device or a swap image.
// Vertex/index resources still transition on every use, even on a cache hit.
#[derive(Default)]
struct Bound {
    targets: Option<(Surface, bool)>,
    viewport: Option<[i32; 4]>,
    scissor: Option<[i32; 4]>,
    topology: Option<u32>,
    vertices: Option<[D3D12_VERTEX_BUFFER_VIEW; NSLOT]>,
    indices: Option<D3D12_INDEX_BUFFER_VIEW>,
}
impl D12 {
    pub fn create(gpu: IDXGIAdapter1) -> Result<(ID3D12Device, ID3D12CommandQueue)> {
        if std::env::var_os("OVERDONE_D3D_DEBUG").is_some() {
            let mut debug: Option<ID3D12Debug> = None;
            unsafe { D3D12GetDebugInterface(&mut debug) }.map_err(error)?;
            if let Some(debug) = debug {
                unsafe { debug.EnableDebugLayer() }
            }
        }
        let mut device: Option<ID3D12Device> = None;
        unsafe { D3D12CreateDevice(&gpu, D3D_FEATURE_LEVEL_11_0, &mut device) }
            .map_err(|e| format!("D3D12CreateDevice: {}", error(e)))?;
        let device = device.ok_or("no D3D12 device")?;
        let queue: ID3D12CommandQueue = unsafe {
            device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                ..Default::default()
            })
        }
        .map_err(|e| format!("CreateCommandQueue: {}", error(e)))?;
        Ok((device, queue))
    }
    pub fn new(
        adapter: Adapter,
        (device, queue): (ID3D12Device, ID3D12CommandQueue),
        startup: &mut Startup,
    ) -> Result<Self> {
        startup.note("Creating DXGI swap chain");
        let swap: IDXGISwapChain3 = adapter
            .swap(&queue.cast().map_err(error)?)?
            .cast()
            .map_err(error)?;
        startup.note("Allocating frame resources");
        let fence = unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.map_err(error)?;
        let event = Event(unsafe { CreateEventW(None, false, false, None) }.map_err(error)?);
        let rtv = Heap::new(
            &device,
            D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            MAX_MRT as u32,
            false,
        )?;
        let dsv = Heap::new(&device, D3D12_DESCRIPTOR_HEAP_TYPE_DSV, 1, false)?;
        let mut batches = (0..IN_FLIGHT)
            .map(|_| Batch::new(&device))
            .collect::<Result<Vec<_>>>()?;
        batches[0].reset()?;
        let queries = queries::Queries::new(&device)?;
        let mut d = Self {
            queries,
            clock: unsafe { queue.GetTimestampFrequency() }.unwrap_or(0),
            timestamps: None,
            device,
            queue,
            adapter,
            swap,
            back: Vec::new(),
            batches,
            batch: 0,
            serial: 0,
            fence,
            event,
            failure: None,
            images: HashMap::new(),
            buffers: HashMap::new(),
            pipelines: Pipelines::default(),
            bound: Bound::default(),
            rtv,
            dsv,
        };
        d.get_backbuffers()?;
        d.buffer(
            0,
            16,
            0,
            &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 128, 63],
        )?;
        Ok(d)
    }
    fn get_backbuffers(&mut self) -> Result {
        for i in 0..IN_FLIGHT as u32 {
            self.back.push((
                unsafe { self.swap.GetBuffer(i) }.map_err(error)?,
                D3D12_RESOURCE_STATE_PRESENT,
            ));
        }
        Ok(())
    }
    fn submit(&mut self, present: Option<bool>) -> Result {
        self.ready()?;
        self.submit_batch(present).map_err(|e| self.fail(e))
    }
    fn submit_batch(&mut self, present: Option<bool>) -> Result {
        let b = &mut self.batches[self.batch];
        let resume = self.queries.finish(&b.list, self.serial + 1);
        if let Some(timer) = &self.timestamps {
            timer.resolve(&b.list, self.batch);
        }
        unsafe {
            b.list.Close().map_err(|e| {
                format!(
                    "Closing DX12 command list {}: {}",
                    self.serial + 1,
                    error(e)
                )
            })?;
            self.queue
                .ExecuteCommandLists(&[Some(b.list.cast().map_err(error)?)]);
        }
        // The list is already executing even if DXGI rejects the flip.
        // Keep track of that work and report the original error first.
        let status = present.map(|vsync| self.flip(vsync)).transpose();
        self.serial += 1;
        let signal = unsafe { self.queue.Signal(&self.fence, self.serial) };
        status?;
        signal.map_err(|e| format!("Signalling DX12 queue: {}", error(e)))?;
        self.batches[self.batch].fence = self.serial;
        self.batch = (self.batch + 1) % IN_FLIGHT;
        self.wait_for(self.batches[self.batch].fence)?;
        if let Some(timer) = &mut self.timestamps {
            timer.collect(self.batches[self.batch].fence)?;
        }
        self.batches[self.batch].reset()?;
        self.pipelines.reset();
        self.bound = Bound::default();
        if let Some(name) = resume {
            self.queries.resume(&self.batches[self.batch].list, name)
        }
        // Buffer resources decay to COMMON at ExecuteCommandLists boundaries.
        for v in self.buffers.values_mut() {
            v.state = D3D12_RESOURCE_STATE_COMMON;
        }
        Ok(())
    }
    fn space(&mut self) -> Result {
        self.ready()?;
        let b = &self.batches[self.batch];
        if b.uploads.total > 64 * 1024 * 1024
            || b.views.next + 64 > b.views.capacity
            || b.samplers.next + 32 > b.samplers.capacity
        {
            self.submit(None)?;
        }
        Ok(())
    }
}
impl Drop for D12 {
    fn drop(&mut self) {
        // Unsubmitted commands can be abandoned. Only submitted work may
        // still refer to our resources. Never submit again after a failure.
        let _ = self.wait_for(self.serial);
    }
}
impl Device for D12 {
    fn native(&self) -> super::upscale::NativeDevice {
        super::upscale::NativeDevice::Twelve(self.device.clone())
    }

    fn resolve(
        &mut self,
        textures: [View; 4],
        dispatch: &mut super::upscale::Dispatch<'_>,
    ) -> Result {
        self.ready()?;
        let b = &self.batches[self.batch];
        let mut resources = [ptr::null_mut(); 4];
        for (i, view) in textures.into_iter().enumerate() {
            let t = self
                .images
                .get_mut(&view.id)
                .ok_or("Missing Direct3D 12 upscaler texture")?;
            if i == 3 {
                t.move_to(&b.list, 0, 0, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
            } else {
                t.view(
                    &b.list,
                    view,
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                );
            }
            resources[i] = t.raw.as_raw();
        }
        let result = dispatch(b.list.as_raw(), resources);
        // The external pass may have replaced both descriptor heaps, the
        // root signature and any other cached state, even on failure. The
        // UAV-to-SRV transition also orders the next read or repeated write.
        let output = self
            .images
            .get_mut(&textures[3].id)
            .expect("validated above");
        output.move_to(&b.list, 0, 0, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        b.bind_heaps();
        self.pipelines.reset();
        self.bound = Bound::default();
        result
    }
    fn timestamp_bits(&self) -> u32 {
        if self.clock == 0 {
            0
        } else {
            64
        }
    }
    fn timestamp(&mut self, name: u32) -> Result {
        self.ready()?;
        let timer = match &mut self.timestamps {
            Some(timer) => timer,
            None => self
                .timestamps
                .insert(timestamps::Timestamps::new(&self.device, self.clock)?),
        };
        timer.write(
            &self.batches[self.batch].list,
            self.batch,
            self.serial + 1,
            name,
        );
        Ok(())
    }
    fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }
    fn occlusion(&mut self, op: Query) -> Result<Option<u64>> {
        self.ready()?;
        let done = unsafe { self.fence.GetCompletedValue() };
        if done == u64::MAX {
            return Err(self.fail("DX12 device removed during a query".into()));
        }
        if let Some(timer) = &mut self.timestamps {
            match op {
                Query::Poll(name) => {
                    if let Some(result) = timer.poll(name, done)? {
                        return Ok(result);
                    }
                }
                Query::Delete(name) if timer.delete(name) => return Ok(None),
                _ => {}
            }
        }
        self.queries
            .command(op, &self.batches[self.batch].list, self.serial + 1, done)
    }
    fn name(&self) -> &str {
        &self.adapter.name
    }
    fn vendor(&self) -> u32 {
        self.adapter.vendor
    }
    fn resize(&mut self, w: u32, h: u32) -> Result {
        self.wait()?;
        self.back.clear();
        unsafe {
            self.swap
                .ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))
        }
        .map_err(error)?;
        self.get_backbuffers()
    }
    fn image(&mut self, id: u32, d: Image) -> Result {
        self.bound.targets = None;
        self.ready()?;
        let flags = if d.writable {
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS | D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
        } else if d.format.depth() {
            D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL
        } else if d.format.block == 1 {
            D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
        } else {
            D3D12_RESOURCE_FLAG_NONE
        };
        let format = d.format.storage();
        let dimension = if d.volume() {
            D3D12_RESOURCE_DIMENSION_TEXTURE3D
        } else {
            D3D12_RESOURCE_DIMENSION_TEXTURE2D
        };
        let [w, h, _] = d.copy_extent(0);
        let desc = D3D12_RESOURCE_DESC {
            Dimension: dimension,
            Width: u64::from(w),
            Height: h,
            DepthOrArraySize: d.depth.max(d.layers) as u16,
            MipLevels: d.levels as u16,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: d.samples,
                Quality: 0,
            },
            Flags: flags,
            ..Default::default()
        };
        let state = D3D12_RESOURCE_STATE_COMMON;
        // Supply the typed view format even for typeless backing storage.
        // Our usual clears are transparent black and reversed depth zero.
        let clear = (flags != D3D12_RESOURCE_FLAG_NONE).then_some(D3D12_CLEAR_VALUE {
            Format: d.format.color,
            ..Default::default()
        });
        let create = |device: &ID3D12Device| {
            allocate(
                device,
                D3D12_HEAP_TYPE_DEFAULT,
                &desc,
                state,
                clear.as_ref(),
            )
        };
        let raw = match create(&self.device) {
            Err(e) if e.code() == windows::Win32::Foundation::E_OUTOFMEMORY => {
                // Large menu uploads and old window targets may still be
                // in flight. Only drain the queue under actual pressure.
                self.wait()?;
                for batch in &mut self.batches {
                    batch.retired.clear();
                    batch.uploads = Arena::default();
                }
                create(&self.device)
            }
            other => other,
        }
        .map_err(error)?;
        self.images.insert(
            id,
            Texture {
                raw,
                desc: d,
                states: vec![state; (d.layers * d.levels) as usize],
            },
        );
        Ok(())
    }
    fn drop_image(&mut self, id: u32) {
        self.bound.targets = None;
        if let Some(t) = self.images.remove(&id) {
            self.batches[self.batch].retired.push(t.raw)
        }
    }
    fn upload(&mut self, r: Region, data: &[u8]) -> Result {
        self.bound.targets = None;
        self.space()?;
        let b = &mut self.batches[self.batch];
        let t = self
            .images
            .get_mut(&r.id)
            .ok_or("missing texture for upload")?;
        if t.desc.format.depth() && [r.w, r.h, r.d] != t.desc.copy_extent(r.mip) {
            return Err("partial depth upload".into());
        }
        let stride = r.pitch.next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT);
        let stage = b.uploads.stage(
            &self.device,
            stride as usize * r.rows as usize * r.d as usize,
            D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT as usize,
        )?;
        for (src, dst) in data
            .chunks_exact(r.pitch as usize)
            .zip(stage.data.chunks_exact_mut(stride as usize))
        {
            dst[..src.len()].copy_from_slice(src);
        }
        t.move_to(&b.list, r.mip, r.layer, D3D12_RESOURCE_STATE_COPY_DEST);
        let src = Location::staging(stage.raw, stage.offset, t.desc.format.storage(), r, stride);
        let dst = Location::texture(t, r);
        unsafe {
            b.list
                .CopyTextureRegion(&dst.0, r.x, r.y, r.z, &src.0, None)
        }
        Ok(())
    }
    fn read(&mut self, r: Region, data: &mut [u8]) -> Result {
        self.bound.targets = None;
        self.ready()?;
        let b = &mut self.batches[self.batch];
        let t = self
            .images
            .get_mut(&r.id)
            .ok_or("missing texture for readback")?;
        let fmt = t.desc.format;
        let [w, h, d] = t.desc.copy_extent(r.mip);
        // Depth resources require a complete subresource copy.
        let full = Region {
            x: 0,
            y: 0,
            z: 0,
            w,
            h,
            d,
            pitch: fmt.pitch(w),
            rows: fmt.rows(h),
            ..r
        };
        let stride = full
            .pitch
            .next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT);
        let total = u64::from(stride) * u64::from(full.rows) * u64::from(d);
        let buf = bytes(&self.device, D3D12_HEAP_TYPE_READBACK, total)?;
        t.move_to(&b.list, r.mip, r.layer, D3D12_RESOURCE_STATE_COPY_SOURCE);
        let src = Location::texture(t, r);
        let dst = Location::staging(&buf, 0, fmt.storage(), full, stride);
        unsafe { b.list.CopyTextureRegion(&dst.0, 0, 0, 0, &src.0, None) }
        self.wait()?;
        let mut mapped = ptr::null_mut();
        // SAFETY: the copy is fenced and the region was bounded against this
        // exact subresource in Images::transfer. Its row pitch may be padded.
        unsafe {
            buf.Map(0, None, Some(&mut mapped)).map_err(error)?;
            if mapped.is_null() {
                return Err("D3D12 readback map is null".into());
            }
            for (i, dst) in data.chunks_exact_mut(r.pitch as usize).enumerate() {
                let z = r.z + i as u32 / r.rows;
                let y = r.y / fmt.block + i as u32 % r.rows;
                let offset = (z as usize * full.rows as usize + y as usize) * stride as usize
                    + fmt.pitch(r.x) as usize;
                ptr::copy_nonoverlapping(
                    mapped.cast::<u8>().add(offset),
                    dst.as_mut_ptr(),
                    dst.len(),
                );
            }
            buf.Unmap(0, Some(&D3D12_RANGE::default()));
        }
        Ok(())
    }
    fn buffer(&mut self, id: u32, len: u32, offset: u32, data: &[u8]) -> Result {
        self.space()?;
        let b = &mut self.batches[self.batch];
        let buf = match self.buffers.entry(id) {
            std::collections::hash_map::Entry::Occupied(v) => v.into_mut(),
            std::collections::hash_map::Entry::Vacant(v) => {
                let raw = bytes(&self.device, D3D12_HEAP_TYPE_DEFAULT, u64::from(len))?;
                v.insert(Buffer {
                    raw,
                    size: len,
                    state: D3D12_RESOURCE_STATE_COMMON,
                })
            }
        };
        let src = b.uploads.stage(&self.device, data.len(), 16)?;
        src.data.copy_from_slice(data);
        buf.move_to(&b.list, D3D12_RESOURCE_STATE_COPY_DEST);
        unsafe {
            b.list.CopyBufferRegion(
                &buf.raw,
                offset as u64,
                src.raw,
                src.offset,
                data.len() as u64,
            )
        }
        Ok(())
    }
    fn drop_buffer(&mut self, id: u32) {
        if let Some(b) = self.buffers.remove(&id) {
            self.batches[self.batch].retired.push(b.raw)
        }
    }

    fn draw(&mut self, p: &Packet) -> Result {
        self.space()?;
        let list = &self.batches[self.batch].list;
        self.pipelines.bind(&self.device, list, p)?;
        self.targets(p)?;
        self.bindings(p)?;
        let batch = &mut self.batches[self.batch];
        let list = &batch.list;
        let [x, y, w, h] = p.state.viewport;
        let [left, top, right, bottom] = p.scissor();
        let mut vb = [D3D12_VERTEX_BUFFER_VIEW::default(); NSLOT];
        for (i, s) in p.input.streams.iter().enumerate() {
            if s.buffer == 0 && i != NSLOT - 1 {
                continue;
            }
            let data = p.instances[i];
            if !data.is_empty() {
                let upload = batch.uploads.stage(&self.device, data.len(), 16)?;
                upload.data.copy_from_slice(data);
                vb[i] = D3D12_VERTEX_BUFFER_VIEW {
                    BufferLocation: unsafe { upload.raw.GetGPUVirtualAddress() } + upload.offset,
                    SizeInBytes: data.len() as u32,
                    StrideInBytes: s.stride,
                };
                continue;
            }
            let buf = self
                .buffers
                .get_mut(&s.buffer)
                .ok_or("missing vertex buffer")?;
            buf.move_to(list, D3D12_RESOURCE_STATE_GENERIC_READ);
            vb[i] = D3D12_VERTEX_BUFFER_VIEW {
                BufferLocation: buf.address(s.offset),
                SizeInBytes: buf.size.saturating_sub(s.offset),
                StrideInBytes: s.stride,
            };
        }
        let c = p.cmd;
        unsafe {
            let bound = &mut self.bound;
            if bound.viewport != Some(p.state.viewport) {
                list.RSSetViewports(&[D3D12_VIEWPORT {
                    TopLeftX: x as f32,
                    TopLeftY: y as f32,
                    Width: w as f32,
                    Height: h as f32,
                    MinDepth: 0.,
                    MaxDepth: 1.,
                }]);
                bound.viewport = Some(p.state.viewport);
            }
            let clip = [left, top, right, bottom];
            if bound.scissor != Some(clip) {
                list.RSSetScissorRects(&[RECT {
                    left,
                    top,
                    right,
                    bottom,
                }]);
                bound.scissor = Some(clip);
            }
            if bound.topology != Some(c.topology) {
                list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY(formats::topology(c.topology)?));
                bound.topology = Some(c.topology);
            }
            if bound.vertices.as_ref() != Some(&vb) {
                list.IASetVertexBuffers(0, Some(&vb));
                bound.vertices = Some(vb);
            }
            if c.index_type != 0 {
                let buf = self
                    .buffers
                    .get_mut(&p.input.indices)
                    .ok_or("missing index buffer")?;
                buf.move_to(list, D3D12_RESOURCE_STATE_GENERIC_READ);
                let view = D3D12_INDEX_BUFFER_VIEW {
                    BufferLocation: buf.address(c.offset),
                    SizeInBytes: buf.size.saturating_sub(c.offset),
                    Format: if c.index_type == UNSIGNED_SHORT {
                        DXGI_FORMAT_R16_UINT
                    } else {
                        DXGI_FORMAT_R32_UINT
                    },
                };
                if bound.indices != Some(view) {
                    list.IASetIndexBuffer(Some(&view));
                    bound.indices = Some(view);
                }
                list.DrawIndexedInstanced(c.count, c.instances, 0, 0, 0);
            } else {
                list.DrawInstanced(c.count, c.instances, c.first, 0)
            }
        }
        Ok(())
    }
    fn clear(&mut self, dst: &Surface, color: Option<[f32; 4]>, depth: bool) -> Result {
        self.bound.targets = None;
        self.ready()?;
        if let Some(rgba) = color {
            for (i, &v) in dst.outputs().iter().enumerate() {
                if v.id != 0 {
                    let h = self.color(v, i as u32)?;
                    unsafe {
                        self.batches[self.batch]
                            .list
                            .ClearRenderTargetView(h, &rgba, None)
                    }
                }
            }
        }
        if depth && dst.depth.id != 0 {
            let h = self.depth(dst.depth, false)?;
            unsafe {
                self.batches[self.batch].list.ClearDepthStencilView(
                    h,
                    D3D12_CLEAR_FLAG_DEPTH,
                    0.,
                    0,
                    None,
                )
            }
        }
        Ok(())
    }
    fn present(&mut self, vsync: bool) -> Result {
        self.ready()?;
        let index = unsafe { self.swap.GetCurrentBackBufferIndex() } as usize;
        let (raw, state) = self.back.get_mut(index).ok_or("missing back buffer")?;
        transition(
            &self.batches[self.batch].list,
            raw,
            0,
            state,
            D3D12_RESOURCE_STATE_PRESENT,
        );
        self.submit(Some(vsync))
    }
    fn wait(&mut self) -> Result {
        self.submit(None)?;
        self.wait_for(self.serial)
    }
}
