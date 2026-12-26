// SPDX-License-Identifier: Apache-2.0
//! Native Direct3D 11. All commands, resources and queries belong to
//! the immediate context on the rendering thread.
use super::{
    adapter::{error, Adapter},
    formats,
    gl::*,
    types::*,
};
use std::{collections::HashMap, ptr};
use windows::{
    core::{s, Interface},
    Win32::{
        Foundation::{HMODULE, RECT},
        Graphics::{
            Direct3D::*,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
};
struct Texture {
    raw: ID3D11Resource,
    desc: Image,
}
struct Buffer {
    raw: ID3D11Buffer,
    size: u32,
}
struct Pipeline {
    raster: ID3D11RasterizerState,
    depth: ID3D11DepthStencilState,
    blend: ID3D11BlendState,
}
pub struct D11 {
    adapter: Adapter,
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    swap: IDXGISwapChain1,
    images: HashMap<u32, Texture>,
    buffers: HashMap<u32, Buffer>,
    srv: HashMap<View, ID3D11ShaderResourceView>,
    rtv: HashMap<View, ID3D11RenderTargetView>,
    dsv: HashMap<(View, bool), ID3D11DepthStencilView>,
    layouts: HashMap<Layout, ID3D11InputLayout>,
    sampler: HashMap<Sampler, ID3D11SamplerState>,
    states: HashMap<Style, Pipeline>,
    vs: HashMap<u64, ID3D11VertexShader>,
    ps: HashMap<u64, ID3D11PixelShader>,
    constants: [Option<Buffer>; NUNIT],
    used: [usize; 2],
    queries: HashMap<u32, ID3D11Query>,
    active: Option<u32>,
}

fn object<T>(f: impl FnOnce(*mut Option<T>) -> windows::core::Result<()>) -> Result<T> {
    let mut result = None;
    f(&mut result).map_err(error)?;
    result.ok_or_else(|| "empty D3D11 object".into())
}
fn native_extent(image: Image, mip: u32) -> [u32; 3] {
    image.copy_extent(0).map(|n| (n >> mip).max(1))
}

fn bounds(r: Region) -> D3D11_BOX {
    D3D11_BOX {
        left: r.x,
        top: r.y,
        front: r.z,
        right: r.x + r.w,
        bottom: r.y + r.h,
        back: r.z + r.d,
    }
}
impl D11 {
    pub fn new(adapter: Adapter) -> Result<Self> {
        let (mut dev, mut ctx) = (None, None);
        let flags = if std::env::var_os("OVERDONE_D3D_DEBUG").is_some() {
            D3D11_CREATE_DEVICE_DEBUG
        } else {
            D3D11_CREATE_DEVICE_FLAG(0)
        };
        unsafe {
            D3D11CreateDevice(
                &adapter.gpu,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                flags,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            )
        }
        .map_err(error)?;
        let device = dev.ok_or("no D3D11 device")?;
        let ctx = ctx.ok_or("no immediate context")?;
        let swap = adapter.swap(&device.cast().map_err(error)?)?;
        let mut this = Self {
            adapter,
            device,
            ctx,
            swap,
            images: HashMap::new(),
            buffers: HashMap::new(),
            srv: HashMap::new(),
            rtv: HashMap::new(),
            dsv: HashMap::new(),
            layouts: HashMap::new(),
            sampler: HashMap::new(),
            states: HashMap::new(),
            vs: HashMap::new(),
            ps: HashMap::new(),
            constants: std::array::from_fn(|_| None),
            used: [0, 0],
            queries: HashMap::new(),
            active: None,
        };
        this.buffer(
            0,
            16,
            0,
            &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 128, 63],
        )?;
        Ok(this)
    }
    fn make_image(&self, d: Image, read: bool) -> Result<ID3D11Resource> {
        let [w, h, _] = d.copy_extent(0);
        let usage = if read {
            D3D11_USAGE_STAGING
        } else {
            D3D11_USAGE_DEFAULT
        };
        let access = if read {
            D3D11_CPU_ACCESS_READ.0 as u32
        } else {
            0
        };
        let mut flags = D3D11_BIND_SHADER_RESOURCE.0;
        if d.format.depth() {
            flags |= D3D11_BIND_DEPTH_STENCIL.0
        } else if d.format.block == 1 {
            flags |= D3D11_BIND_RENDER_TARGET.0
        }
        if d.writable {
            flags |= D3D11_BIND_UNORDERED_ACCESS.0;
        }
        let flags = if read { 0 } else { flags as u32 };
        let format = d.format.storage();
        if d.volume() {
            let desc = D3D11_TEXTURE3D_DESC {
                Width: w,
                Height: h,
                Depth: d.depth,
                MipLevels: d.levels,
                Format: format,
                Usage: usage,
                BindFlags: flags,
                CPUAccessFlags: access,
                MiscFlags: 0,
            };
            let raw = object(|p| unsafe { self.device.CreateTexture3D(&desc, None, Some(p)) })?;
            raw.cast().map_err(error)
        } else {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                ArraySize: d.layers,
                MipLevels: d.levels,
                Format: format,
                Usage: usage,
                BindFlags: flags,
                CPUAccessFlags: access,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: d.samples,
                    Quality: 0,
                },
                MiscFlags: if d.cube() && !read {
                    D3D11_RESOURCE_MISC_TEXTURECUBE.0 as u32
                } else {
                    0
                },
            };
            let raw = object(|p| unsafe { self.device.CreateTexture2D(&desc, None, Some(p)) })?;
            raw.cast().map_err(error)
        }
    }
    fn texture(&self, id: u32) -> Result<&Texture> {
        self.images
            .get(&id)
            .ok_or_else(|| format!("missing D3D11 image {id}"))
    }
    fn color(&mut self, v: View) -> Result<ID3D11RenderTargetView> {
        if let Some(existing) = self.rtv.get(&v) {
            return Ok(existing.clone());
        }
        let mut desc = D3D11_RENDER_TARGET_VIEW_DESC {
            Format: v.render(),
            ..Default::default()
        };
        let raw = if v.id == PRESENT {
            desc.ViewDimension = D3D11_RTV_DIMENSION_TEXTURE2D;
            let back: ID3D11Texture2D = unsafe { self.swap.GetBuffer(0) }.map_err(error)?;
            back.cast().map_err(error)?
        } else {
            let image = self.texture(v.id)?;
            let d = image.desc;
            if d.volume() {
                desc.ViewDimension = D3D11_RTV_DIMENSION_TEXTURE3D;
                desc.Anonymous.Texture3D = D3D11_TEX3D_RTV {
                    MipSlice: v.mip,
                    FirstWSlice: v.layer,
                    WSize: 1,
                };
            } else if d.layers > 1 || d.kind == TEXTURE_2D_ARRAY {
                desc.ViewDimension = D3D11_RTV_DIMENSION_TEXTURE2DARRAY;
                desc.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_RTV {
                    MipSlice: v.mip,
                    FirstArraySlice: v.layer,
                    ArraySize: 1,
                };
            } else if d.samples > 1 {
                desc.ViewDimension = D3D11_RTV_DIMENSION_TEXTURE2DMS
            } else {
                desc.ViewDimension = D3D11_RTV_DIMENSION_TEXTURE2D;
                desc.Anonymous.Texture2D = D3D11_TEX2D_RTV { MipSlice: v.mip };
            }
            image.raw.clone()
        };
        let result = object(|p| unsafe {
            self.device
                .CreateRenderTargetView(&raw, Some(&desc), Some(p))
        })?;
        self.rtv.insert(v, result.clone());
        Ok(result)
    }
    fn depth(&mut self, v: View, read: bool) -> Result<ID3D11DepthStencilView> {
        if let Some(existing) = self.dsv.get(&(v, read)) {
            return Ok(existing.clone());
        }
        let image = self.texture(v.id)?;
        let mut desc = D3D11_DEPTH_STENCIL_VIEW_DESC {
            Format: v.render(),
            Flags: if read {
                D3D11_DSV_READ_ONLY_DEPTH.0 as u32
            } else {
                0
            },
            ..Default::default()
        };
        if image.desc.layers > 1 || image.desc.kind == TEXTURE_2D_ARRAY {
            desc.ViewDimension = D3D11_DSV_DIMENSION_TEXTURE2DARRAY;
            desc.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_DSV {
                MipSlice: v.mip,
                FirstArraySlice: v.layer,
                ArraySize: 1,
            };
        } else if image.desc.samples > 1 {
            desc.ViewDimension = D3D11_DSV_DIMENSION_TEXTURE2DMS
        } else {
            desc.ViewDimension = D3D11_DSV_DIMENSION_TEXTURE2D;
            desc.Anonymous.Texture2D = D3D11_TEX2D_DSV { MipSlice: v.mip };
        }
        let result = object(|p| unsafe {
            self.device
                .CreateDepthStencilView(&image.raw, Some(&desc), Some(p))
        })?;
        self.dsv.insert((v, read), result.clone());
        Ok(result)
    }
    fn sampled(&mut self, v: View) -> Result<ID3D11ShaderResourceView> {
        if let Some(existing) = self.srv.get(&v) {
            return Ok(existing.clone());
        }
        let mut desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: v.sampled(),
            ..Default::default()
        };
        let raw = if v.kind == TEXTURE_BUFFER {
            let buf = self.buffers.get(&v.id).ok_or("unbound texture buffer")?;
            desc.ViewDimension = D3D_SRV_DIMENSION_BUFFER;
            desc.Anonymous.Buffer = D3D11_BUFFER_SRV {
                Anonymous1: D3D11_BUFFER_SRV_0 { FirstElement: 0 },
                Anonymous2: D3D11_BUFFER_SRV_1 {
                    NumElements: buf.size / formats::Format::new(v.format)?.bytes,
                },
            };
            buf.raw.cast().map_err(error)?
        } else {
            let image = self.texture(v.id)?;
            match v.kind {
                TEXTURE_3D => {
                    desc.ViewDimension = D3D_SRV_DIMENSION_TEXTURE3D;
                    desc.Anonymous.Texture3D = D3D11_TEX3D_SRV {
                        MostDetailedMip: v.mip,
                        MipLevels: v.levels,
                    };
                }
                TEXTURE_CUBE_MAP if image.desc.layers == 6 => {
                    desc.ViewDimension = D3D_SRV_DIMENSION_TEXTURECUBE;
                    desc.Anonymous.TextureCube = D3D11_TEXCUBE_SRV {
                        MostDetailedMip: v.mip,
                        MipLevels: v.levels,
                    };
                }
                TEXTURE_CUBE_MAP_ARRAY | TEXTURE_CUBE_MAP => {
                    desc.ViewDimension = D3D_SRV_DIMENSION_TEXTURECUBEARRAY;
                    desc.Anonymous.TextureCubeArray = D3D11_TEXCUBE_ARRAY_SRV {
                        MostDetailedMip: v.mip,
                        MipLevels: v.levels,
                        First2DArrayFace: v.layer,
                        NumCubes: v.layers / 6,
                    };
                }
                TEXTURE_2D_MULTISAMPLE => desc.ViewDimension = D3D_SRV_DIMENSION_TEXTURE2DMS,
                _ if v.kind == TEXTURE_2D_ARRAY || image.desc.layers > 1 => {
                    desc.ViewDimension = D3D_SRV_DIMENSION_TEXTURE2DARRAY;
                    desc.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_SRV {
                        MostDetailedMip: v.mip,
                        MipLevels: v.levels,
                        FirstArraySlice: v.layer,
                        ArraySize: v.layers,
                    };
                }
                _ => {
                    desc.ViewDimension = D3D_SRV_DIMENSION_TEXTURE2D;
                    desc.Anonymous.Texture2D = D3D11_TEX2D_SRV {
                        MostDetailedMip: v.mip,
                        MipLevels: v.levels,
                    };
                }
            }
            image.raw.clone()
        };
        let result = object(|p| unsafe {
            self.device
                .CreateShaderResourceView(&raw, Some(&desc), Some(p))
        })?;
        self.srv.insert(v, result.clone());
        Ok(result)
    }
    fn sampler(&mut self, s: Sampler) -> Result<ID3D11SamplerState> {
        if let Some(found) = self.sampler.get(&s) {
            return Ok(found.clone());
        }
        let [u, v, w] = s
            .wrap
            .map(|k| D3D11_TEXTURE_ADDRESS_MODE(formats::address(k)));
        let desc = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER(s.filter()),
            AddressU: u,
            AddressV: v,
            AddressW: w,
            ComparisonFunc: D3D11_COMPARISON_FUNC(formats::compare(s.func)),
            MaxAnisotropy: s.aniso,
            BorderColor: [0.; 4],
            MipLODBias: f32::from_bits(s.bias),
            MinLOD: f32::from_bits(s.min_lod),
            MaxLOD: s.max_lod(),
        };
        let result = object(|p| unsafe { self.device.CreateSamplerState(&desc, Some(p)) })?;
        self.sampler.insert(s, result.clone());
        Ok(result)
    }

    fn state(&mut self, s: Style) -> Result {
        if !self.states.contains_key(&s) {
            let rd = D3D11_RASTERIZER_DESC {
                FillMode: if s.wire != 0 {
                    D3D11_FILL_WIREFRAME
                } else {
                    D3D11_FILL_SOLID
                },
                CullMode: if s.cull != 0 {
                    D3D11_CULL_BACK
                } else {
                    D3D11_CULL_NONE
                },
                DepthClipEnable: true.into(),
                ScissorEnable: true.into(),
                MultisampleEnable: true.into(),
                ..Default::default()
            };
            let dd = D3D11_DEPTH_STENCIL_DESC {
                DepthEnable: (s.test != 0).into(),
                DepthWriteMask: if s.write != 0 {
                    D3D11_DEPTH_WRITE_MASK_ALL
                } else {
                    D3D11_DEPTH_WRITE_MASK_ZERO
                },
                DepthFunc: D3D11_COMPARISON_FUNC(formats::compare(s.func)),
                ..Default::default()
            };
            let bd = D3D11_BLEND_DESC {
                AlphaToCoverageEnable: (s.coverage != 0).into(),
                IndependentBlendEnable: true.into(),
                RenderTarget: std::array::from_fn(|i| D3D11_RENDER_TARGET_BLEND_DESC {
                    BlendEnable: (s.blend != 0).into(),
                    SrcBlend: D3D11_BLEND(formats::blend(s.src, false)),
                    DestBlend: D3D11_BLEND(formats::blend(s.dst, false)),
                    BlendOp: D3D11_BLEND_OP_ADD,
                    SrcBlendAlpha: D3D11_BLEND(formats::blend(s.src_alpha, true)),
                    DestBlendAlpha: D3D11_BLEND(formats::blend(s.dst_alpha, true)),
                    BlendOpAlpha: D3D11_BLEND_OP_ADD,
                    RenderTargetWriteMask: ((s.mask >> (i * 4)) & 15) as u8,
                }),
            };
            let raster = object(|p| unsafe { self.device.CreateRasterizerState(&rd, Some(p)) })?;
            let depth = object(|p| unsafe { self.device.CreateDepthStencilState(&dd, Some(p)) })?;
            let blend = object(|p| unsafe { self.device.CreateBlendState(&bd, Some(p)) })?;
            self.states.insert(
                s,
                Pipeline {
                    raster,
                    depth,
                    blend,
                },
            );
        }
        let p = &self.states[&s];
        unsafe {
            self.ctx.RSSetState(&p.raster);
            self.ctx.OMSetDepthStencilState(&p.depth, 0);
            self.ctx.OMSetBlendState(&p.blend, Some(&[0.; 4]), u32::MAX);
        }
        Ok(())
    }
    fn shaders(&mut self, p: &Packet) -> Result {
        let vs = &p.program.vs;
        let ps = &p.program.ps;
        if let std::collections::hash_map::Entry::Vacant(e) = self.vs.entry(vs.id) {
            e.insert(object(|r| unsafe {
                self.device.CreateVertexShader(&vs.code, None, Some(r))
            })?);
        }
        if let std::collections::hash_map::Entry::Vacant(e) = self.ps.entry(ps.id) {
            e.insert(object(|r| unsafe {
                self.device.CreatePixelShader(&ps.code, None, Some(r))
            })?);
        }
        let key = p.layout()?;
        if !key.fields().is_empty() && !self.layouts.contains_key(&key) {
            let desc = key
                .fields()
                .iter()
                .map(|f| D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: s!("TEXCOORD"),
                    SemanticIndex: f.location,
                    Format: DXGI_FORMAT(f.format),
                    InputSlot: f.slot,
                    AlignedByteOffset: f.offset,
                    InputSlotClass: if f.divisor > 0 {
                        D3D11_INPUT_PER_INSTANCE_DATA
                    } else {
                        D3D11_INPUT_PER_VERTEX_DATA
                    },
                    InstanceDataStepRate: f.divisor,
                })
                .collect::<Vec<_>>();
            let input =
                object(|r| unsafe { self.device.CreateInputLayout(&desc, &vs.code, Some(r)) })?;
            unsafe { self.ctx.IASetInputLayout(&input) };
            self.layouts.insert(key, input);
        } else {
            unsafe { self.ctx.IASetInputLayout(self.layouts.get(&key)) };
        }
        unsafe {
            self.ctx.VSSetShader(&self.vs[&vs.id], None);
            self.ctx.PSSetShader(&self.ps[&ps.id], None);
        }
        Ok(())
    }
    fn constant(&mut self, slot: usize, data: &[u8]) -> Result<Option<ID3D11Buffer>> {
        if data.is_empty() {
            return Ok(None);
        }
        let n = data.len().next_multiple_of(16);
        if n > 65536 {
            return Err("uniform block exceeds 64 KB".into());
        }
        if self.constants[slot]
            .as_ref()
            .is_none_or(|buf| buf.size < n as u32)
        {
            let size = n.next_power_of_two() as u32;
            let desc = D3D11_BUFFER_DESC {
                ByteWidth: size,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let raw = object(|p| unsafe { self.device.CreateBuffer(&desc, None, Some(p)) })?;
            self.constants[slot] = Some(Buffer { raw, size });
        }
        let buf = self.constants[slot].as_ref().unwrap();
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the mapped buffer is a multiple of 16 and at least n bytes.
        // WRITE_DISCARD prevents aliasing data still referenced by a draw.
        unsafe {
            self.ctx
                .Map(&buf.raw, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
                .map_err(error)?;
            let target = mapped.pData.cast::<u8>();
            ptr::copy_nonoverlapping(data.as_ptr(), target, data.len());
            target.add(data.len()).write_bytes(0, n - data.len());
            self.ctx.Unmap(&buf.raw, 0);
        }
        Ok(Some(buf.raw.clone()))
    }
    fn bindings(&mut self, p: &Packet) -> Result {
        let mut uploaded: [Option<ID3D11Buffer>; NUNIT] = std::array::from_fn(|_| None);
        for (stage, shader) in [&p.program.vs, &p.program.ps].into_iter().enumerate() {
            let mut blocks: [Option<ID3D11Buffer>; 14] = std::array::from_fn(|_| None);
            for (b, &logical) in shader.blocks.iter().enumerate() {
                let id = logical as usize;
                if uploaded[id].is_none() {
                    uploaded[id] = self.constant(id, p.blocks[id])?;
                }
                blocks[b] = uploaded[id].clone();
            }
            let mut views: [Option<ID3D11ShaderResourceView>; 16] = std::array::from_fn(|_| None);
            let mut samplers: [Option<ID3D11SamplerState>; 16] = std::array::from_fn(|_| None);
            for (i, &unit) in shader.images.iter().enumerate() {
                let sampled = p.samples[unit as usize];
                if sampled.view.id != 0 {
                    views[i] = Some(self.sampled(sampled.view)?)
                }
                samplers[i] = Some(self.sampler(sampled.sampler)?);
            }
            let n = shader.images.len();
            self.used[stage] = n;
            unsafe {
                if stage == 0 {
                    self.ctx
                        .VSSetConstantBuffers(0, Some(&blocks[..shader.blocks.len()]));
                    self.ctx.VSSetShaderResources(0, Some(&views[..n]));
                    self.ctx.VSSetSamplers(0, Some(&samplers[..n]));
                } else {
                    self.ctx
                        .PSSetConstantBuffers(0, Some(&blocks[..shader.blocks.len()]));
                    self.ctx.PSSetShaderResources(0, Some(&views[..n]));
                    self.ctx.PSSetSamplers(0, Some(&samplers[..n]));
                }
            }
        }
        Ok(())
    }
    fn unbind_images(&mut self) {
        let empty = [const { None }; 16];
        unsafe {
            if self.used[0] != 0 {
                self.ctx
                    .VSSetShaderResources(0, Some(&empty[..self.used[0]]))
            }
            if self.used[1] != 0 {
                self.ctx
                    .PSSetShaderResources(0, Some(&empty[..self.used[1]]))
            }
        }
        self.used = [0; 2];
    }
}
impl Device for D11 {
    fn native(&self) -> super::upscale::NativeDevice {
        super::upscale::NativeDevice::Eleven(self.device.clone())
    }

    fn resolve(
        &mut self,
        textures: [View; 4],
        dispatch: &mut super::upscale::Dispatch<'_>,
    ) -> Result {
        let mut resources = [ptr::null_mut(); 4];
        for (resource, view) in resources.iter_mut().zip(textures) {
            *resource = self.texture(view.id)?.raw.as_raw();
        }
        // The prior motion-vector pass still has an RTV bound. Remove it
        // before NGX reads it. Game draws bind the whole graphics pipeline.
        self.used = [0; 2];
        unsafe { self.ctx.ClearState() };
        let result = dispatch(self.ctx.as_raw(), resources);
        unsafe { self.ctx.ClearState() };
        result
    }

    fn drain_external(&mut self) -> Result {
        // Flush by itself doesn't mean the feature can be destroyed.
        use std::time::{Duration, Instant};
        let desc = D3D11_QUERY_DESC {
            Query: D3D11_QUERY_EVENT,
            MiscFlags: 0,
        };
        let event = object(|p| unsafe { self.device.CreateQuery(&desc, Some(p)) })?;
        unsafe {
            self.ctx.End(&event);
            self.ctx.Flush();
        }
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            // Preserve S_FALSE (the typed wrapper maps it to Ok). Passing
            // no data asks for completion only, without reading a BOOL.
            let hr = unsafe {
                (self.ctx.vtable().GetData)(
                    self.ctx.as_raw(),
                    event.as_raw(),
                    ptr::null_mut(),
                    0,
                    D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32,
                )
            };
            hr.ok().map_err(error)?;
            if hr.0 == 0 {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("Timed out retiring Direct3D 11 upscaler work".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    fn occlusion(&mut self, op: Query) -> Result<Option<u64>> {
        match op {
            Query::Begin(name) => {
                self.occlusion(Query::End)?;
                let desc = D3D11_QUERY_DESC {
                    Query: D3D11_QUERY_OCCLUSION,
                    MiscFlags: 0,
                };
                let q = match self.queries.entry(name) {
                    std::collections::hash_map::Entry::Occupied(v) => v.into_mut(),
                    std::collections::hash_map::Entry::Vacant(v) => {
                        v.insert(object(|out| unsafe {
                            self.device.CreateQuery(&desc, Some(out))
                        })?)
                    }
                };
                unsafe { self.ctx.Begin(&*q) }
                self.active = Some(name);
            }
            Query::End => {
                if let Some(name) = self.active.take() {
                    if let Some(q) = self.queries.get(&name) {
                        unsafe { self.ctx.End(q) }
                    }
                }
            }
            Query::Delete(name) => {
                if self.active == Some(name) {
                    self.occlusion(Query::End)?;
                }
                self.queries.remove(&name);
            }
            Query::Poll(name) => {
                let Some(q) = self.queries.get(&name) else {
                    return Ok(Some(VISIBLE));
                };
                if self.active == Some(name) {
                    return Ok(None);
                }
                let mut value = 0u64;
                // The generated GetData wrapper folds S_FALSE into Ok(()).
                // Preserve that distinction so a pending query never hides a pawn.
                let hr = unsafe {
                    (self.ctx.vtable().GetData)(
                        self.ctx.as_raw(),
                        q.as_raw(),
                        (&raw mut value).cast(),
                        8,
                        D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32,
                    )
                };
                hr.ok().map_err(error)?;
                return Ok((hr.0 == 0).then_some(value));
            }
        }
        Ok(None)
    }
    fn name(&self) -> &str {
        &self.adapter.name
    }
    fn vendor(&self) -> u32 {
        self.adapter.vendor
    }
    fn resize(&mut self, w: u32, h: u32) -> Result {
        self.rtv.retain(|v, _| v.id != PRESENT);
        unsafe {
            self.ctx.ClearState();
            self.ctx.Flush();
            self.swap
                .ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))
                .map_err(error)
        }
    }
    fn image(&mut self, id: u32, desc: Image) -> Result {
        let raw = self.make_image(desc, false)?;
        self.images.insert(id, Texture { raw, desc });
        Ok(())
    }
    fn drop_image(&mut self, id: u32) {
        self.srv
            .retain(|v, _| v.kind == TEXTURE_BUFFER || v.id != id);
        self.rtv.retain(|v, _| v.id != id);
        self.dsv.retain(|(v, _), _| v.id != id);
        self.images.remove(&id);
    }
    fn upload(&mut self, r: Region, data: &[u8]) -> Result {
        self.unbind_images();
        let image = self.texture(r.id)?;
        let n = image.desc.subresource(r.mip, r.layer);
        let area = bounds(r);
        let desc = image.desc;
        let [w, h, d] = desc.copy_extent(r.mip);
        let [native_w, native_h, _] = native_extent(desc, r.mip);
        let region = if [r.w, r.h, r.d] == [w, h, d] {
            None
        } else if desc.format.depth() {
            return Err("partial depth upload".into());
        } else if desc.format.block > 1 && (area.right > native_w || area.bottom > native_h) {
            // WARP drops an update whose box ends inside a block. Other
            // drivers reject the padded box because it passes the mip edge.
            // Only this partial edge case needs a read/modify/write of the
            // whole mip. Ordinary full uploads and aligned boxes stay direct.
            let full = Region {
                x: 0,
                y: 0,
                z: 0,
                w,
                h,
                d,
                pitch: desc.format.pitch(w),
                rows: desc.format.rows(h),
                ..r
            };
            let mut mip = vec![0; full.len()];
            self.read(full, &mut mip)?;
            let left = desc.format.pitch(r.x) as usize;
            for (i, row) in data.chunks_exact(r.pitch as usize).enumerate() {
                let z = r.z + i as u32 / r.rows;
                let y = r.y / desc.format.block + i as u32 % r.rows;
                let start = (z * full.rows + y) as usize * full.pitch as usize + left;
                mip[start..start + row.len()].copy_from_slice(row);
            }
            return self.upload(full, &mip);
        } else {
            Some(&area as *const _)
        };
        unsafe {
            self.ctx.UpdateSubresource(
                &image.raw,
                n,
                region,
                data.as_ptr().cast(),
                r.pitch,
                r.pitch * r.rows,
            )
        }
        Ok(())
    }
    fn read(&mut self, r: Region, data: &mut [u8]) -> Result {
        let image = self.texture(r.id)?;
        let desc = image.desc;
        let n = desc.subresource(r.mip, r.layer);
        // BC subresources occupy whole blocks, but their logical dimensions
        // can be smaller. A 2x2 mip copied to the top-left of a 4x4 texture
        // is a partial block on the destination. Stage into an exact-size
        // mip of the smallest legal, block-aligned resource instead.
        let native = native_extent(desc, r.mip);
        let shift = desc
            .format
            .block
            .ilog2()
            .saturating_sub((native[0] | native[1]).trailing_zeros());
        let staging = self.make_image(
            Image {
                levels: shift + 1,
                layers: 1,
                width: native[0] << shift,
                height: native[1] << shift,
                depth: if desc.volume() { native[2] << shift } else { 1 },
                ..desc
            },
            true,
        )?;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: read the complete subresource once, then crop the checked
        // region on the CPU. The driver can pad rows and depth slices.
        unsafe {
            self.ctx
                .CopySubresourceRegion(&staging, shift, 0, 0, 0, &image.raw, n, None);
            self.ctx
                .Map(&staging, shift, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(error)?;
            for (i, out) in data.chunks_exact_mut(r.pitch as usize).enumerate() {
                let z = r.z + i as u32 / r.rows;
                let y = r.y / desc.format.block + i as u32 % r.rows;
                let offset = z as usize * mapped.DepthPitch as usize
                    + y as usize * mapped.RowPitch as usize
                    + desc.format.pitch(r.x) as usize;
                ptr::copy_nonoverlapping(
                    mapped.pData.cast::<u8>().add(offset),
                    out.as_mut_ptr(),
                    out.len(),
                );
            }
            self.ctx.Unmap(&staging, shift);
        }
        Ok(())
    }
    fn buffer(&mut self, id: u32, len: u32, offset: u32, data: &[u8]) -> Result {
        if let std::collections::hash_map::Entry::Vacant(e) = self.buffers.entry(id) {
            let desc = D3D11_BUFFER_DESC {
                ByteWidth: len,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_VERTEX_BUFFER
                    | D3D11_BIND_INDEX_BUFFER
                    | D3D11_BIND_SHADER_RESOURCE)
                    .0 as u32,
                ..Default::default()
            };
            let raw = object(|p| unsafe { self.device.CreateBuffer(&desc, None, Some(p)) })?;
            e.insert(Buffer { raw, size: len });
        }
        let area = D3D11_BOX {
            left: offset,
            right: offset + data.len() as u32,
            top: 0,
            bottom: 1,
            front: 0,
            back: 1,
        };
        unsafe {
            self.ctx.UpdateSubresource(
                &self.buffers[&id].raw,
                0,
                Some(&area),
                data.as_ptr().cast(),
                0,
                0,
            )
        }
        Ok(())
    }
    fn drop_buffer(&mut self, id: u32) {
        self.srv
            .retain(|v, _| v.kind != TEXTURE_BUFFER || v.id != id);
        self.buffers.remove(&id);
    }

    fn draw(&mut self, p: &Packet) -> Result {
        self.unbind_images();
        let mut colors: [Option<ID3D11RenderTargetView>; MAX_MRT] = std::array::from_fn(|_| None);
        for (i, &v) in p.dst.outputs().iter().enumerate() {
            if v.id != 0 {
                colors[i] = Some(self.color(v)?)
            }
        }
        let depth = if p.dst.depth.id != 0 {
            Some(self.depth(p.dst.depth, p.read_depth())?)
        } else {
            None
        };
        unsafe {
            self.ctx
                .OMSetRenderTargets(Some(&colors[..p.dst.count]), depth.as_ref())
        }
        self.shaders(p)?;
        self.state(p.state.style)?;
        self.bindings(p)?;
        let [x, y, w, h] = p.state.viewport;
        let [left, top, right, bottom] = p.scissor();
        let mut vb: [Option<ID3D11Buffer>; NSLOT] = std::array::from_fn(|_| None);
        let mut offsets = [0; NSLOT];
        let mut strides = [0; NSLOT];
        for (i, s) in p.input.streams.iter().enumerate() {
            if s.buffer != 0 || i == NSLOT - 1 {
                let Some(b) = self.buffers.get(&s.buffer) else {
                    continue;
                };
                vb[i] = Some(b.raw.clone());
                offsets[i] = s.offset;
                strides[i] = s.stride;
            }
        }
        let cmd = p.cmd;
        unsafe {
            self.ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: x as f32,
                TopLeftY: y as f32,
                Width: w as f32,
                Height: h as f32,
                MinDepth: 0.,
                MaxDepth: 1.,
            }]));
            self.ctx.RSSetScissorRects(Some(&[RECT {
                left,
                top,
                right,
                bottom,
            }]));
            self.ctx
                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY(formats::topology(cmd.topology)?));
            self.ctx.IASetVertexBuffers(
                0,
                NSLOT as u32,
                Some(vb.as_ptr()),
                Some(strides.as_ptr()),
                Some(offsets.as_ptr()),
            );
            if cmd.index_type != 0 {
                let index = self
                    .buffers
                    .get(&p.input.indices)
                    .ok_or("index buffer missing")?;
                self.ctx.IASetIndexBuffer(
                    &index.raw,
                    if cmd.index_type == UNSIGNED_SHORT {
                        DXGI_FORMAT_R16_UINT
                    } else {
                        DXGI_FORMAT_R32_UINT
                    },
                    cmd.offset,
                );
                self.ctx
                    .DrawIndexedInstanced(cmd.count, cmd.instances, 0, 0, 0);
            } else {
                self.ctx
                    .DrawInstanced(cmd.count, cmd.instances, cmd.first, 0);
            }
        }
        Ok(())
    }
    fn clear(&mut self, dst: &Surface, color: Option<[f32; 4]>, depth: bool) -> Result {
        self.unbind_images();
        if let Some(rgba) = color {
            for &v in dst.outputs() {
                if v.id != 0 {
                    let view = self.color(v)?;
                    unsafe { self.ctx.ClearRenderTargetView(&view, &rgba) }
                }
            }
        }
        if depth && dst.depth.id != 0 {
            let view = self.depth(dst.depth, false)?;
            unsafe {
                self.ctx
                    .ClearDepthStencilView(&view, D3D11_CLEAR_DEPTH.0, 0., 0)
            }
        }
        Ok(())
    }
    fn present(&mut self, vsync: bool) -> Result {
        unsafe { self.swap.Present(vsync.into(), DXGI_PRESENT(0)) }
            .ok()
            .map_err(error)
    }
    fn wait(&mut self) -> Result {
        // The context retains every resource and UpdateSubresource snapshots
        // client memory. Readbacks use a blocking map and need no extra fence.
        unsafe { self.ctx.Flush() };
        Ok(())
    }
}
impl Drop for D11 {
    fn drop(&mut self) {
        unsafe {
            self.ctx.ClearState();
            self.ctx.Flush()
        }
    }
}
