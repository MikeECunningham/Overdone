// SPDX-License-Identifier: Apache-2.0
//! A view can outlive its source name. Resource ids are distinct from
//! public texture names, including when a window changes size.
use super::{formats::Format, gl::*, types::*};
use std::collections::HashMap;
#[derive(Default)]
pub struct Images {
    pub views: HashMap<u32, View>,
    storage: HashMap<u32, (Image, u32)>,
    next: u32,
    pub bytes: u64,
}
impl Images {
    pub fn create(&mut self, name: u32, kind: u32) {
        self.views.insert(
            name,
            View {
                kind,
                ..Default::default()
            },
        );
    }
    pub fn delete(&mut self, device: &mut dyn Device, name: u32) {
        let Some(v) = self.views.remove(&name) else {
            return;
        };
        if v.kind == TEXTURE_BUFFER {
            return;
        }
        if let Some((desc, refs)) = self.storage.get_mut(&v.id) {
            *refs -= 1;
            if *refs == 0 {
                self.bytes -= desc.size();
                self.storage.remove(&v.id);
                device.drop_image(v.id);
            }
        }
    }
    pub fn allocate(
        &mut self,
        device: &mut dyn Device,
        name: u32,
        levels: u32,
        format: u32,
        size: [u32; 3],
        samples: u32,
    ) -> Result {
        let [width, height, n] = size;
        let kind = self.views.get(&name).ok_or("unknown texture name")?.kind;
        if size.contains(&0)
            || width > 16384
            || height > 16384
            || n > 2048
            || !(1..=15).contains(&levels)
            || !matches!(samples, 1 | 2 | 4 | 8)
        {
            return Err(format!(
                "invalid texture size {size:?}, {levels} levels, {samples} samples"
            ));
        }
        let layers = match kind {
            TEXTURE_CUBE_MAP => 6,
            TEXTURE_2D_ARRAY | TEXTURE_CUBE_MAP_ARRAY => n,
            _ => 1,
        };
        let depth = if kind == TEXTURE_3D { n } else { 1 };
        let desc = Image {
            kind,
            width,
            height,
            depth,
            layers,
            levels,
            samples,
            format: Format::new(format)?,
        };
        if levels > width.max(height).max(depth).ilog2() + 1 {
            return Err("too many mip levels".into());
        }
        self.next = self
            .next
            .checked_add(1)
            .filter(|&v| v != PRESENT)
            .ok_or("out of image ids")?;
        let id = self.next;
        device
            .image(id, desc)
            .map_err(|e| format!("allocating {desc:?}: {e}"))?;
        self.delete(device, name);
        self.bytes += desc.size();
        self.storage.insert(id, (desc, 1));
        self.views.insert(
            name,
            View {
                id,
                kind,
                format,
                mip: 0,
                levels,
                layer: 0,
                layers,
            },
        );
        Ok(())
    }
    pub fn alias(
        &mut self,
        device: &mut dyn Device,
        name: u32,
        source: u32,
        mut v: View,
    ) -> Result {
        let (view, desc) = self.get(source)?;
        if name == source
            || v.levels == 0
            || v.layers == 0
            || v.levels > view.levels
            || v.mip > view.levels - v.levels
            || v.layers > view.layers
            || v.layer > view.layers - v.layers
            || desc.format.storage() != Format::new(v.format)?.storage()
        {
            return Err("incompatible texture view".into());
        }
        v.id = view.id;
        v.layer += view.layer;
        v.mip += view.mip;
        self.delete(device, name);
        self.storage.get_mut(&v.id).ok_or("missing image")?.1 += 1;
        self.views.insert(name, v);
        Ok(())
    }
    pub fn get(&self, name: u32) -> Result<(View, Image)> {
        let v = *self.views.get(&name).ok_or("missing texture")?;
        if v.kind == TEXTURE_BUFFER {
            return Err("texture buffer used as image".into());
        }
        Ok((
            v,
            self.storage.get(&v.id).ok_or("texture has no storage")?.0,
        ))
    }
    pub fn level(&self, name: u32, level: u32, query: u32) -> u32 {
        let Ok((v, d)) = self.get(name) else { return 0 };
        if level >= v.levels {
            return 0;
        }
        let [w, h, depth] = d.extent(v.mip + level);
        match query {
            TEXTURE_WIDTH => w,
            TEXTURE_HEIGHT => h,
            TEXTURE_DEPTH => v.layers * depth,
            TEXTURE_INTERNAL_FORMAT => v.format,
            TEXTURE_SAMPLES => d.samples,
            TEXTURE_COMPRESSED => u32::from(d.format.block != 1),
            TEXTURE_COMPRESSED_IMAGE_SIZE => d.format.pitch(w) * d.format.rows(h) * depth,
            _ => 0,
        }
    }
    pub fn transfer(
        &self,
        device: &mut dyn Device,
        name: u32,
        level: u32,
        at: [u32; 3],
        size: [u32; 3],
        mut data: Transfer,
    ) -> Result {
        let (v, s) = self.get(name)?;
        if level >= v.levels || s.samples != 1 {
            return Err("invalid transfer level or multisample image".into());
        }
        let mip = v.mip + level;
        let [w, h, d] = size;
        let [x, y, z] = at;
        let [mw, mh, md] = s.extent(mip);
        if size.contains(&0) {
            return Ok(());
        }
        if x.saturating_add(w) > mw
            || y.saturating_add(h) > mh
            || z.saturating_add(d) > md * v.layers
            || x % s.format.block != 0
            || y % s.format.block != 0
        {
            return Err("transfer outside texture".into());
        }
        let volume = s.volume();
        // The API validates texels above, but both DirectX copy APIs
        // describe a BC transfer in whole blocks. This does not increase
        // the byte count. Pitch and row count already include edge blocks.
        let block = s.format.block;
        let mut r = Region {
            id: v.id,
            mip,
            layer: v.layer,
            x,
            y,
            z: if volume { z } else { 0 },
            w: w.next_multiple_of(block),
            h: h.next_multiple_of(block),
            d: if volume { d } else { 1 },
            pitch: s.format.pitch(w),
            rows: s.format.rows(h),
        };
        let bytes = r.len();
        for i in 0..if volume { 1 } else { d } {
            if !volume {
                r.layer = v.layer + z + i
            }
            let start = i as usize * bytes;
            match data {
                Transfer::Write(src) => device.upload(
                    r,
                    src.get(start..start + bytes)
                        .ok_or("short texture upload")?,
                )?,
                Transfer::Read(ref mut dst) => device.read(
                    r,
                    dst.get_mut(start..start + bytes)
                        .ok_or("short texture readback")?,
                )?,
            }
        }
        Ok(())
    }
    pub fn attachment(&self, a: Attachment) -> Result<(View, Image)> {
        let (mut v, d) = self.get(a.texture)?;
        let layer = a.layer.max(0) as u32;
        if a.mip as u32 >= v.levels || layer >= v.layers * d.extent(v.mip + a.mip as u32)[2] {
            return Err("invalid render attachment".into());
        }
        v.layer += layer;
        v.mip += a.mip as u32;
        v.levels = 1;
        v.layers = 1;
        Ok((v, d))
    }
    pub fn target(&self, src: &Target) -> Result<Surface> {
        let mut out = Surface {
            count: (src.count as usize).min(MAX_MRT),
            ..Default::default()
        };
        let mut add = |a: Attachment| -> Result<View> {
            if a.texture == 0 {
                return Ok(View::default());
            }
            let (v, d) = self.attachment(a)?;
            let [w, h, _] = d.extent(v.mip);
            if out.samples != 0 && d.samples != out.samples {
                return Err("render attachment sample counts differ".into());
            }
            out.width = if out.width == 0 { w } else { w.min(out.width) };
            out.height = if out.height == 0 {
                h
            } else {
                h.min(out.height)
            };
            out.samples = d.samples;
            Ok(v)
        };
        for (i, c) in out.colors[..out.count].iter_mut().enumerate() {
            *c = add(src.colors[i])?
        }
        out.depth = add(src.depth)?;
        if out.samples == 0 {
            return Err("empty render target".into());
        }
        Ok(out)
    }
    pub fn mipmap(&self, name: u32) -> Result<Vec<(View, View, Image)>> {
        let (v, s) = self.get(name)?;
        let mut pairs = Vec::new();
        if s.format.block > 1 || s.samples > 1 {
            return Ok(pairs);
        }
        for level in 1..v.levels {
            for layer in 0..v.layers * s.extent(v.mip + level)[2] {
                let dst = View {
                    mip: v.mip + level,
                    levels: 1,
                    layer: v.layer + layer,
                    layers: 1,
                    ..v
                };
                let src = View {
                    mip: dst.mip - 1,
                    layer: if s.volume() { 0 } else { dst.layer },
                    ..dst
                };
                pairs.push((src, dst, s))
            }
        }
        Ok(pairs)
    }
}
pub enum Transfer<'a> {
    Write(&'a [u8]),
    Read(&'a mut [u8]),
}
