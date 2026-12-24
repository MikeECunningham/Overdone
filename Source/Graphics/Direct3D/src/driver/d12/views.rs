// SPDX-License-Identifier: Apache-2.0
//! D3D12 attachment handles are consumed when recording. Shader-visible
//! descriptor tables are held until the submission completes.
use super::*;
fn sampling() -> D3D12_RESOURCE_STATES {
    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE
}
impl D12 {
    // Consecutive batches of scenery often share the same attachments.
    // Scene::draw excludes output aliases, except read-only depth, which
    // has its own state. Volume slices share one subresource per mip.
    pub(super) fn targets(&mut self, p: &Packet) -> Result {
        let read = p.read_depth();
        if self.bound.targets.as_ref() == Some(&(p.dst, read)) {
            return Ok(());
        }
        self.bound.targets = None;
        let mut colors = [D3D12_CPU_DESCRIPTOR_HANDLE::default(); MAX_MRT];
        let mut volume = false;
        for (i, &v) in p.dst.outputs().iter().enumerate() {
            colors[i] = self.color(v, i as u32)?;
            volume |= v.kind == TEXTURE_3D;
        }
        let depth = if p.dst.depth.id != 0 {
            Some(self.depth(p.dst.depth, read)?)
        } else {
            None
        };
        unsafe {
            self.batches[self.batch].list.OMSetRenderTargets(
                p.dst.count as u32,
                Some(colors.as_ptr()),
                false,
                depth.as_ref().map(ptr::from_ref),
            );
        }
        if !volume {
            self.bound.targets = Some((p.dst, read));
        }
        Ok(())
    }

    pub(super) fn color(&mut self, v: View, index: u32) -> Result<D3D12_CPU_DESCRIPTOR_HANDLE> {
        let h = self.rtv.cpu(index);
        let mut desc = D3D12_RENDER_TARGET_VIEW_DESC {
            Format: v.render(),
            ..Default::default()
        };
        let list = &self.batches[self.batch].list;
        let raw = if v.id == PRESENT {
            let index = unsafe { self.swap.GetCurrentBackBufferIndex() } as usize;
            let (back, state) = self.back.get_mut(index).ok_or("missing back buffer")?;
            transition(list, back, 0, state, D3D12_RESOURCE_STATE_RENDER_TARGET);
            desc.ViewDimension = D3D12_RTV_DIMENSION_TEXTURE2D;
            &*back
        } else {
            let t = self.images.get_mut(&v.id).ok_or("missing render target")?;
            t.view(list, v, D3D12_RESOURCE_STATE_RENDER_TARGET);
            let d = t.desc;
            if d.volume() {
                desc.ViewDimension = D3D12_RTV_DIMENSION_TEXTURE3D;
                desc.Anonymous.Texture3D = D3D12_TEX3D_RTV {
                    MipSlice: v.mip,
                    FirstWSlice: v.layer,
                    WSize: 1,
                };
            } else if d.layers > 1 || d.kind == TEXTURE_2D_ARRAY {
                desc.ViewDimension = D3D12_RTV_DIMENSION_TEXTURE2DARRAY;
                desc.Anonymous.Texture2DArray = D3D12_TEX2D_ARRAY_RTV {
                    MipSlice: v.mip,
                    FirstArraySlice: v.layer,
                    ArraySize: 1,
                    PlaneSlice: 0,
                };
            } else if d.samples > 1 {
                desc.ViewDimension = D3D12_RTV_DIMENSION_TEXTURE2DMS
            } else {
                desc.ViewDimension = D3D12_RTV_DIMENSION_TEXTURE2D;
                desc.Anonymous.Texture2D = D3D12_TEX2D_RTV {
                    MipSlice: v.mip,
                    PlaneSlice: 0,
                };
            }
            &t.raw
        };
        unsafe { self.device.CreateRenderTargetView(raw, Some(&desc), h) }
        Ok(h)
    }
    pub(super) fn depth(&mut self, v: View, read: bool) -> Result<D3D12_CPU_DESCRIPTOR_HANDLE> {
        let h = self.dsv.cpu(0);
        let list = &self.batches[self.batch].list;
        let t = self.images.get_mut(&v.id).ok_or("missing depth buffer")?;
        let mut desc = D3D12_DEPTH_STENCIL_VIEW_DESC {
            Format: v.render(),
            ..Default::default()
        };
        if read {
            t.view(list, v, D3D12_RESOURCE_STATE_DEPTH_READ | sampling());
            desc.Flags = D3D12_DSV_FLAG_READ_ONLY_DEPTH;
        } else {
            t.view(list, v, D3D12_RESOURCE_STATE_DEPTH_WRITE)
        }
        if t.desc.layers > 1 || t.desc.kind == TEXTURE_2D_ARRAY {
            desc.ViewDimension = D3D12_DSV_DIMENSION_TEXTURE2DARRAY;
            desc.Anonymous.Texture2DArray = D3D12_TEX2D_ARRAY_DSV {
                MipSlice: v.mip,
                FirstArraySlice: v.layer,
                ArraySize: 1,
            };
        } else if t.desc.samples > 1 {
            desc.ViewDimension = D3D12_DSV_DIMENSION_TEXTURE2DMS
        } else {
            desc.ViewDimension = D3D12_DSV_DIMENSION_TEXTURE2D;
            desc.Anonymous.Texture2D = D3D12_TEX2D_DSV { MipSlice: v.mip };
        }
        unsafe { self.device.CreateDepthStencilView(&t.raw, Some(&desc), h) }
        Ok(h)
    }
    fn sampled(&mut self, v: View, depth: View, slot: u32) -> Result {
        let batch = &self.batches[self.batch];
        let dest = batch.views.cpu(slot);
        let mut desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            ..Default::default()
        };
        if v.id == 0 {
            desc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
            desc.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2D;
            desc.Anonymous.Texture2D = D3D12_TEX2D_SRV {
                MipLevels: 1,
                ..Default::default()
            };
            unsafe {
                self.device
                    .CreateShaderResourceView(None, Some(&desc), dest)
            }
            return Ok(());
        }
        desc.Format = v.sampled();
        let raw = if v.kind == TEXTURE_BUFFER {
            let b = self
                .buffers
                .get_mut(&v.id)
                .ok_or("unbound texture buffer")?;
            b.move_to(&batch.list, D3D12_RESOURCE_STATE_GENERIC_READ);
            desc.ViewDimension = D3D12_SRV_DIMENSION_BUFFER;
            desc.Anonymous.Buffer = D3D12_BUFFER_SRV {
                NumElements: b.size / formats::Format::new(v.format)?.bytes,
                ..Default::default()
            };
            &b.raw
        } else {
            let t = self.images.get_mut(&v.id).ok_or("missing D3D12 texture")?;
            let mut state = sampling();
            if v.overlaps(depth) {
                state |= D3D12_RESOURCE_STATE_DEPTH_READ;
            }
            t.view(&batch.list, v, state);
            match v.kind {
                TEXTURE_3D => {
                    desc.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE3D;
                    desc.Anonymous.Texture3D = D3D12_TEX3D_SRV {
                        MostDetailedMip: v.mip,
                        MipLevels: v.levels,
                        ResourceMinLODClamp: 0.,
                    };
                }
                TEXTURE_CUBE_MAP if t.desc.layers == 6 => {
                    desc.ViewDimension = D3D12_SRV_DIMENSION_TEXTURECUBE;
                    desc.Anonymous.TextureCube = D3D12_TEXCUBE_SRV {
                        MostDetailedMip: v.mip,
                        MipLevels: v.levels,
                        ResourceMinLODClamp: 0.,
                    };
                }
                TEXTURE_CUBE_MAP_ARRAY | TEXTURE_CUBE_MAP => {
                    desc.ViewDimension = D3D12_SRV_DIMENSION_TEXTURECUBEARRAY;
                    desc.Anonymous.TextureCubeArray = D3D12_TEXCUBE_ARRAY_SRV {
                        MostDetailedMip: v.mip,
                        MipLevels: v.levels,
                        First2DArrayFace: v.layer,
                        NumCubes: v.layers / 6,
                        ResourceMinLODClamp: 0.,
                    };
                }
                TEXTURE_2D_MULTISAMPLE => desc.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2DMS,
                _ if v.kind == TEXTURE_2D_ARRAY || t.desc.layers > 1 => {
                    desc.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2DARRAY;
                    desc.Anonymous.Texture2DArray = D3D12_TEX2D_ARRAY_SRV {
                        MostDetailedMip: v.mip,
                        MipLevels: v.levels,
                        FirstArraySlice: v.layer,
                        ArraySize: v.layers,
                        ..Default::default()
                    };
                }
                _ => {
                    desc.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2D;
                    desc.Anonymous.Texture2D = D3D12_TEX2D_SRV {
                        MostDetailedMip: v.mip,
                        MipLevels: v.levels,
                        ..Default::default()
                    };
                }
            }
            &t.raw
        };
        unsafe { self.device.CreateShaderResourceView(raw, Some(&desc), dest) }
        Ok(())
    }
    fn samplers(&mut self, p: &Packet, ids: &[u32]) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        let batch = &mut self.batches[self.batch];
        let mut states = [Sampler::default(); 16];
        for (s, &i) in states.iter_mut().zip(ids) {
            *s = p.samples[i as usize].sampler
        }
        let group = &states[..ids.len()];
        if let Some(&start) = batch.groups.get(group) {
            return batch.samplers.gpu(start);
        }
        let start = batch.samplers.next;
        for s in group {
            let [u, v, w] = s
                .wrap
                .map(|k| D3D12_TEXTURE_ADDRESS_MODE(formats::address(k)));
            let desc = D3D12_SAMPLER_DESC {
                Filter: D3D12_FILTER(s.filter()),
                AddressU: u,
                AddressV: v,
                AddressW: w,
                ComparisonFunc: D3D12_COMPARISON_FUNC(formats::compare(s.func)),
                MaxAnisotropy: s.aniso,
                BorderColor: [0.; 4],
                MipLODBias: f32::from_bits(s.bias),
                MinLOD: f32::from_bits(s.min_lod),
                MaxLOD: s.max_lod(),
            };
            unsafe {
                self.device
                    .CreateSampler(&desc, batch.samplers.cpu(batch.samplers.next))
            }
            batch.samplers.next += 1;
        }
        batch.groups.insert(group.to_vec(), start);
        batch.samplers.gpu(start)
    }
    pub(super) fn bindings(&mut self, p: &Packet) -> Result {
        let mut root = 0;
        let mut uploaded = [None; NUNIT];
        for stage in [&p.program.vs, &p.program.ps] {
            let count = (stage.images.len() + stage.blocks.len()) as u32;
            if count == 0 {
                continue;
            }
            let start = self.batches[self.batch].views.next;
            let mut next = start;
            for &unit in &stage.images {
                self.sampled(p.samples[unit as usize].view, p.dst.depth, next)?;
                next += 1;
            }
            let b = &mut self.batches[self.batch];
            for &unit in &stage.blocks {
                let i = unit as usize;
                let desc = if let Some(desc) = uploaded[i] {
                    desc
                } else {
                    let data = p.blocks[i];
                    let size = data.len().max(1).next_multiple_of(256);
                    if size > 65536 {
                        return Err("uniform block exceeds 64 KB".into());
                    }
                    let range = b.uploads.stage(&self.device, size, 256)?;
                    range.data[..data.len()].copy_from_slice(data);
                    range.data[data.len()..].fill(0);
                    let address = unsafe { range.raw.GetGPUVirtualAddress() } + range.offset;
                    let desc = D3D12_CONSTANT_BUFFER_VIEW_DESC {
                        BufferLocation: address,
                        SizeInBytes: size as u32,
                    };
                    uploaded[i] = Some(desc);
                    desc
                };
                unsafe {
                    self.device
                        .CreateConstantBufferView(Some(&desc), b.views.cpu(next))
                }
                next += 1;
            }
            unsafe {
                b.list
                    .SetGraphicsRootDescriptorTable(root, b.views.gpu(start))
            }
            root += 1;
            b.views.next += count;
            if !stage.images.is_empty() {
                let handle = self.samplers(p, &stage.images);
                unsafe {
                    self.batches[self.batch]
                        .list
                        .SetGraphicsRootDescriptorTable(root, handle)
                }
                root += 1;
            }
        }
        Ok(())
    }
}
