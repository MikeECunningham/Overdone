// SPDX-License-Identifier: Apache-2.0
//! Commands shared by the immediate-context and command-list renderers.
//! Only the input structs marked repr(C) cross the C++ boundary.
use super::{formats::Format, gl::*};
use std::sync::Arc;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;

pub type Result<T = ()> = std::result::Result<T, String>;
pub const NATTR: usize = 32;
pub const NSLOT: usize = 16;
pub const NUNIT: usize = 64;
pub const MAX_MRT: usize = 8;
pub const PRESENT: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(C)]
pub struct Attribute {
    pub location: u32,
    pub binding: u32,
    pub size: u32,
    pub kind: u32,
    pub normalized: u32,
    pub offset: u32,
}
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Stream {
    pub buffer: u32,
    pub offset: u32,
    pub stride: u32,
    pub divisor: u32,
}
#[derive(Clone, Default)]
#[repr(C)]
pub struct Input {
    pub attrs: [Attribute; NATTR],
    pub len: u32,
    pub streams: [Stream; NSLOT],
    pub indices: u32,
}

impl Input {
    /// Byte range referenced by a compact per-instance stream starting
    /// at instance zero. Leave unusual layouts and large buffers resident.
    pub fn instance_range(&self, slot: usize, instances: u32) -> Option<std::ops::Range<usize>> {
        let s = self.streams[slot];
        if s.buffer == 0 || s.divisor == 0 || s.stride == 0 || instances == 0 || slot == NSLOT - 1 {
            return None;
        }
        let size = instances.div_ceil(s.divisor).checked_mul(s.stride)?;
        if size > 256 * 1024 {
            return None;
        }
        // All supported input formats use at most four bytes per component.
        // Attribute offsets can exceed a stride in non-interleaved GL layouts.
        for a in self.attrs.get(..self.len as usize)? {
            if a.binding as usize == slot
                && a.offset.checked_add(a.size.checked_mul(4)?)? > s.stride
            {
                return None;
            }
        }
        Some(s.offset as usize..s.offset.checked_add(size)? as usize)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(C)]
pub struct Style {
    pub blend: u32,
    pub src: u32,
    pub dst: u32,
    pub src_alpha: u32,
    pub dst_alpha: u32,
    pub test: u32,
    pub write: u32,
    pub func: u32,
    pub cull: u32,
    pub bias: u32,
    pub coverage: u32,
    pub mask: u32,
    pub wire: u32,
}
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct State {
    pub style: Style,
    pub viewport: [i32; 4],
    pub scissor: [i32; 4],
    pub clip: u32,
}
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Attachment {
    pub texture: u32,
    pub mip: i32,
    pub layer: i32,
}
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Target {
    pub colors: [Attachment; MAX_MRT],
    pub count: u32,
    pub depth: Attachment,
}
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Command {
    pub program: u32,
    pub topology: u32,
    pub first: u32,
    pub count: u32,
    pub index_type: u32,
    pub offset: u32,
    pub instances: u32,
}
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct TextureUnit {
    pub texture: u32,
    pub sampler: u32,
}
// Keep both sides of direct3d.h checked by the respective compilers.
const _: () = {
    assert!(std::mem::size_of::<Target>() == 112);
    assert!(std::mem::size_of::<State>() == 88);
    assert!(std::mem::size_of::<Input>() == 1032);
    assert!(std::mem::size_of::<Command>() == 28);
    assert!(std::mem::size_of::<TextureUnit>() == 8);
};

#[derive(Clone, Copy, Debug, Default)]
pub struct Uniform {
    pub buffer: u32,
    pub start: usize,
    pub size: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sampler {
    pub wrap: [u32; 3],
    pub min: u32,
    pub mag: u32,
    pub compare: u32,
    pub func: u32,
    pub aniso: u32,
    pub bias: u32,
    pub min_lod: u32,
    pub max_lod: u32,
}
impl Default for Sampler {
    fn default() -> Self {
        Self {
            wrap: [REPEAT; 3],
            min: NEAREST_MIPMAP_LINEAR,
            mag: LINEAR,
            compare: 0,
            func: LEQUAL,
            aniso: 1,
            bias: 0,
            min_lod: 0,
            max_lod: f32::MAX.to_bits(),
        }
    }
}
impl Sampler {
    pub fn set(&mut self, key: u32, v: f32) {
        match key {
            TEXTURE_WRAP_S => self.wrap[0] = v as u32,
            TEXTURE_WRAP_T => self.wrap[1] = v as u32,
            TEXTURE_WRAP_R => self.wrap[2] = v as u32,
            TEXTURE_MIN_FILTER => self.min = v as u32,
            TEXTURE_MAG_FILTER => self.mag = v as u32,
            TEXTURE_COMPARE_MODE => self.compare = v as u32,
            TEXTURE_COMPARE_FUNC => self.func = v as u32,
            TEXTURE_MAX_ANISOTROPY => self.aniso = (v as u32).clamp(1, 16),
            TEXTURE_LOD_BIAS => self.bias = v.clamp(-16.0, 15.99).to_bits(),
            TEXTURE_MIN_LOD => self.min_lod = v.to_bits(),
            TEXTURE_MAX_LOD => self.max_lod = v.to_bits(),
            _ => (),
        }
    }
    pub fn filter(self) -> i32 {
        let compare = if self.compare != 0 { 128 } else { 0 };
        if self.aniso > 1 {
            return compare | 0x55;
        }
        let min = matches!(
            self.min,
            LINEAR | LINEAR_MIPMAP_NEAREST | LINEAR_MIPMAP_LINEAR
        );
        let mip = matches!(self.min, NEAREST_MIPMAP_LINEAR | LINEAR_MIPMAP_LINEAR);
        compare | (i32::from(min) << 4) | (i32::from(self.mag == LINEAR) << 2) | i32::from(mip)
    }
    pub fn max_lod(self) -> f32 {
        if matches!(self.min, NEAREST | LINEAR) {
            0.0
        } else {
            f32::from_bits(self.max_lod)
        }
    }
}
#[derive(Debug, Copy, Clone)]
pub struct Image {
    pub kind: u32,
    pub format: Format,
    pub writable: bool,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub layers: u32,
    pub levels: u32,
    pub samples: u32,
}
impl Image {
    pub fn extent(self, mip: u32) -> [u32; 3] {
        [self.width, self.height, self.depth].map(|n| (n >> mip).max(1))
    }
    // A BC texture is allocated with a block-aligned base. Each native
    // mip then occupies whole blocks again, even the 2x2 and 1x1 tail.
    // Keep this separate from the dimensions exposed to the game.
    pub fn copy_extent(self, mip: u32) -> [u32; 3] {
        let block = self.format.block;
        let padded = |n: u32| {
            (n.next_multiple_of(block) >> mip)
                .max(1)
                .next_multiple_of(block)
        };
        [
            padded(self.width),
            padded(self.height),
            (self.depth >> mip).max(1),
        ]
    }
    pub fn subresource(self, mip: u32, layer: u32) -> u32 {
        mip + layer * self.levels
    }
    pub fn cube(self) -> bool {
        matches!(self.kind, TEXTURE_CUBE_MAP | TEXTURE_CUBE_MAP_ARRAY)
    }
    pub fn volume(self) -> bool {
        self.kind == TEXTURE_3D
    }
    pub fn size(self) -> u64 {
        (0..self.levels)
            .map(|i| {
                let [w, h, d] = self.extent(i);
                u64::from(self.format.pitch(w)) * u64::from(self.format.rows(h)) * u64::from(d)
            })
            .sum::<u64>()
            * u64::from(self.layers)
            * u64::from(self.samples)
    }
}
#[derive(Default, Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct View {
    pub id: u32,
    pub kind: u32,
    pub format: u32,
    pub mip: u32,
    pub levels: u32,
    pub layer: u32,
    pub layers: u32,
}
impl View {
    pub fn overlaps(self, other: Self) -> bool {
        self.id != 0
            && self.id == other.id
            && self.kind != TEXTURE_BUFFER
            && other.kind != TEXTURE_BUFFER
            && self.mip < other.mip + other.levels
            && other.mip < self.mip + self.levels
            && self.layer < other.layer + other.layers
            && other.layer < self.layer + self.layers
    }
    pub fn sampled(self) -> DXGI_FORMAT {
        Format::new(self.format)
            .expect("valid image view")
            .sampled()
    }
    pub fn render(self) -> DXGI_FORMAT {
        Format::new(self.format).expect("valid target format").color
    }
}
#[derive(Copy, Clone, Default, Debug, PartialEq, Eq)]
pub struct Surface {
    pub colors: [View; MAX_MRT],
    pub count: usize,
    pub depth: View,
    pub width: u32,
    pub height: u32,
    pub samples: u32,
}
impl Surface {
    pub fn backbuffer(w: u32, h: u32) -> Self {
        let mut s = Self {
            width: w,
            height: h,
            samples: 1,
            count: 1,
            ..Default::default()
        };
        s.colors[0] = View {
            id: PRESENT,
            kind: TEXTURE_2D,
            format: RGBA8,
            levels: 1,
            layers: 1,
            ..Default::default()
        };
        s
    }
    pub fn outputs(&self) -> &[View] {
        &self.colors[..self.count]
    }
}
#[derive(Copy, Clone, Debug)]
pub struct Region {
    pub id: u32,
    pub mip: u32,
    pub layer: u32,
    pub x: u32,
    pub y: u32,
    pub z: u32,
    pub w: u32,
    pub h: u32,
    pub d: u32,
    pub pitch: u32,
    pub rows: u32,
}
impl Region {
    pub fn len(self) -> usize {
        self.pitch as usize * self.rows as usize * self.d as usize
    }
}

pub struct Shader {
    pub id: u64,
    pub code: Arc<[u8]>,
    pub images: Vec<u32>,
    pub blocks: Vec<u32>,
    pub inputs: Vec<u32>,
}
pub struct Program {
    pub vs: Shader,
    pub ps: Shader,
}
#[derive(Copy, Clone, Debug, Default)]
pub struct Sample {
    pub view: View,
    pub sampler: Sampler,
}
pub struct Packet<'a> {
    pub dst: Surface,
    pub program: &'a Program,
    pub state: State,
    pub input: &'a Input,
    pub instances: &'a [&'a [u8]; NSLOT],
    pub cmd: Command,
    pub samples: &'a [Sample],
    pub blocks: &'a [&'a [u8]],
}
impl Packet<'_> {
    pub fn attrs(&self) -> &[Attribute] {
        &self.input.attrs[..self.input.len as usize]
    }
    pub fn scissor(&self) -> [i32; 4] {
        let [w, h] = [self.dst.width as i32, self.dst.height as i32];
        let [x, y, dx, dy] = self.state.scissor;
        if self.state.clip == 0 {
            return [0, 0, w, h];
        }
        let a = x.clamp(0, w);
        let b = y.clamp(0, h);
        [
            a,
            b,
            x.saturating_add(dx).clamp(a, w),
            y.saturating_add(dy).clamp(b, h),
        ]
    }
    pub fn read_depth(&self) -> bool {
        self.state.style.write == 0 && self.samples.iter().any(|s| s.view.overlaps(self.dst.depth))
    }
}
/// The common layer owns handle lifetime, view aliases and CPU data.
/// Implementations own all graphics API objects and their synchronization.
pub const VISIBLE: u64 = 1_000_000;
pub enum Query {
    Begin(u32),
    End,
    Delete(u32),
    Poll(u32),
}

pub trait Device {
    fn native(&self) -> super::upscale::NativeDevice;
    fn resolve(
        &mut self,
        textures: [View; 4],
        dispatch: &mut super::upscale::Dispatch<'_>,
    ) -> Result;
    // Required only at feature resize/retirement. Ordinary frames stay async.
    fn drain_external(&mut self) -> Result {
        self.wait()
    }
    fn timestamp_bits(&self) -> u32 {
        0
    }
    fn timestamp(&mut self, _name: u32) -> Result {
        Err("timestamp queries unavailable".into())
    }
    fn failure(&self) -> Option<&str> {
        None
    }
    fn occlusion(&mut self, op: Query) -> Result<Option<u64>>;
    fn name(&self) -> &str;
    fn vendor(&self) -> u32;
    fn resize(&mut self, w: u32, h: u32) -> Result;
    fn image(&mut self, id: u32, desc: Image) -> Result;
    fn drop_image(&mut self, id: u32);
    fn upload(&mut self, r: Region, data: &[u8]) -> Result;
    fn read(&mut self, r: Region, data: &mut [u8]) -> Result;
    fn buffer(&mut self, id: u32, len: u32, offset: u32, data: &[u8]) -> Result;
    fn drop_buffer(&mut self, id: u32);
    fn draw(&mut self, packet: &Packet<'_>) -> Result;
    fn clear(&mut self, dst: &Surface, color: Option<[f32; 4]>, depth: bool) -> Result;
    fn present(&mut self, vsync: bool) -> Result;
    fn wait(&mut self) -> Result;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Field {
    pub location: u32,
    pub slot: u32,
    pub format: i32,
    pub offset: u32,
    pub divisor: u32,
}
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub vs: u64,
    fields: [Field; NATTR],
    n: usize,
}
impl std::hash::Hash for Layout {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.vs.hash(state);
        self.fields().hash(state);
    }
}
impl Layout {
    pub fn fields(&self) -> &[Field] {
        &self.fields[..self.n]
    }
}
impl Packet<'_> {
    pub fn layout(&self) -> Result<Layout> {
        let loc = &self.program.vs.inputs;
        if loc.len() > NATTR {
            return Err("too many vertex inputs".into());
        }
        let mut layout = Layout {
            vs: self.program.vs.id,
            n: loc.len(),
            ..Default::default()
        };
        for (dst, &location) in layout.fields.iter_mut().zip(loc) {
            *dst = if let Some(attr) = self
                .attrs()
                .iter()
                .find(|a| a.location == location && (a.binding as usize) < NSLOT - 1)
            {
                Field {
                    location,
                    slot: attr.binding,
                    format: super::formats::vertex(attr.kind, attr.size, attr.normalized != 0)?.0,
                    offset: attr.offset,
                    divisor: self.input.streams[attr.binding as usize].divisor,
                }
            } else {
                // Absent optional streams receive GL's (0,0,0,1).
                Field {
                    location,
                    slot: (NSLOT - 1) as u32,
                    format: super::formats::vertex(FLOAT, 4, false)?.0,
                    offset: 0,
                    divisor: 0,
                }
            };
        }
        Ok(layout)
    }
}
