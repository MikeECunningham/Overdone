// SPDX-License-Identifier: Apache-2.0
//! Copies, resolves, mip generation and presentation share a full-screen
//! triangle. Source and destination may be disjoint views of one image.
use super::{fxc::Compiler, gl::*, types::*};
use std::collections::HashMap;

const VS: &str = r#"
cbuffer Params : register(b0) { float4 rect; float4 value; }
struct Vertex { float4 pos : SV_Position; float2 uv : TEXCOORD0; };
Vertex main(uint id : SV_VertexID) {
    Vertex v;
    float2 corner = float2((id << 1) & 2, id & 2);
    v.pos = float4(corner * float2(2,-2) + float2(-1,1),0,1);
    v.uv = lerp(rect.xy,rect.zw,corner);
    return v;
}
"#;
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Flat,
    Array,
    Volume,
    Multi,
    Clear,
}
#[derive(Default)]
pub struct Screen(HashMap<(Kind, bool), Program>);
fn pixel(kind: Kind, depth: bool) -> String {
    let ty = if depth { "float" } else { "float4" };
    let semantic = if depth { "SV_Depth" } else { "SV_Target0" };
    let (tex, body) = match kind {
        Kind::Clear => ("", if depth { "return 0;" } else { "return value;" }),
        Kind::Flat => ("Texture2D", "return image.SampleLevel(filter0,uv,0);"),
        Kind::Array => (
            "Texture2DArray",
            "return image.SampleLevel(filter0,float3(uv,0),0);",
        ),
        Kind::Volume => (
            "Texture3D",
            "return image.SampleLevel(filter0,float3(uv,value.x),0);",
        ),
        Kind::Multi if depth => (
            "Texture2DMS",
            r#"
            uint w,h,n; image.GetDimensions(w,h,n);
            int2 xy = clamp(int2(uv*float2(w,h)),int2(0,0),int2(w,h)-1);
            float z = 0;
            for(uint i=0;i<n;++i) z=max(z,image.Load(xy,i));
            return z;"#,
        ),
        Kind::Multi => (
            "Texture2DMS",
            r#"
            uint w,h,n; image.GetDimensions(w,h,n);
            int2 xy = clamp(int2(uv*float2(w,h)),int2(0,0),int2(w,h)-1);
            float4 sum=0;
            for(uint i=0;i<n;++i) sum+=image.Load(xy,i);
            return sum/n;"#,
        ),
    };
    let image = if tex.is_empty() {
        String::new()
    } else {
        format!("{tex}<{ty}> image : register(t0);")
    };
    format!(
        r#"
cbuffer Params : register(b0) {{ float4 rect; float4 value; }}
{image}
SamplerState filter0 : register(s0);
{ty} main(float4 pos : SV_Position, float2 uv : TEXCOORD0) : {semantic} {{ {body} }}
"#
    )
}
fn surface(v: View, w: u32, h: u32, samples: u32, depth: bool) -> Surface {
    let mut s = Surface {
        width: w,
        height: h,
        samples,
        ..Default::default()
    };
    if depth {
        s.depth = v
    } else {
        s.count = 1;
        s.colors[0] = v
    }
    s
}
impl Screen {
    #[allow(clippy::too_many_arguments)]
    fn triangle(
        &mut self,
        dev: &mut dyn Device,
        compiler: &mut Compiler,
        dst: Surface,
        rect: [i32; 4],
        source: Sample,
        kind: Kind,
        params: [f32; 8],
    ) -> Result {
        let depth = dst.depth.id != 0;
        if rect[2] <= 0 || rect[3] <= 0 {
            return Ok(());
        }
        let key = (kind, depth);
        if let std::collections::hash_map::Entry::Vacant(e) = self.0.entry(key) {
            let images = if kind == Kind::Clear { vec![] } else { vec![0] };
            e.insert(compiler.internal(VS, &pixel(kind, depth), images)?);
        }
        let mut bytes = [0u8; 32];
        for (v, b) in params.iter().zip(bytes.as_chunks_mut::<4>().0.iter_mut()) {
            b.copy_from_slice(&v.to_ne_bytes())
        }
        let state = State {
            viewport: rect,
            style: Style {
                write: depth.into(),
                test: depth.into(),
                func: ALWAYS,
                mask: 15,
                src: ONE,
                src_alpha: ONE,
                ..Default::default()
            },
            ..Default::default()
        };
        dev.draw(&Packet {
            program: &self.0[&key],
            state,
            dst,
            input: &Input::default(),
            instances: &[&[]; NSLOT],
            cmd: Command {
                topology: TRIANGLES,
                count: 3,
                instances: 1,
                ..Default::default()
            },
            samples: &[source],
            blocks: &[&bytes],
        })
    }
    pub fn clear(
        &mut self,
        dev: &mut dyn Device,
        compiler: &mut Compiler,
        dst: &Surface,
        color: Option<[f32; 4]>,
        depth: bool,
        clip: Option<[i32; 4]>,
    ) -> Result {
        let Some(r) = clip.filter(|r| *r != [0, 0, dst.width as i32, dst.height as i32]) else {
            return dev.clear(dst, color, depth);
        };
        let mut params = [0.0; 8];
        if let Some(value) = color {
            params[4..].copy_from_slice(&value);
            for &c in dst.outputs() {
                if c.id != 0 {
                    self.triangle(
                        dev,
                        compiler,
                        surface(c, dst.width, dst.height, dst.samples, false),
                        r,
                        Sample::default(),
                        Kind::Clear,
                        params,
                    )?;
                }
            }
        }
        if depth && dst.depth.id != 0 {
            self.triangle(
                dev,
                compiler,
                surface(dst.depth, dst.width, dst.height, dst.samples, true),
                r,
                Sample::default(),
                Kind::Clear,
                params,
            )?
        }
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    pub fn blit(
        &mut self,
        dev: &mut dyn Device,
        compiler: &mut Compiler,
        src: View,
        desc: Image,
        mut from: [i32; 4],
        dst: Surface,
        mut to: [i32; 4],
        linear: bool,
    ) -> Result {
        let [w, h, _] = desc.extent(src.mip);
        for i in 0..2 {
            if to[i + 2] < to[i] {
                to.swap(i, i + 2);
                from.swap(i, i + 2)
            }
        }
        let rect = [to[0], to[1], to[2] - to[0], to[3] - to[1]];
        let (w, h) = (w as f32, h as f32);
        let mut params = [
            from[0] as f32 / w,
            from[1] as f32 / h,
            from[2] as f32 / w,
            from[3] as f32 / h,
            0.,
            0.,
            0.,
            0.,
        ];
        let kind = if desc.samples > 1 {
            Kind::Multi
        } else if desc.volume() {
            params[4] = (dst.colors[0].layer as f32 + 0.5) / desc.extent(src.mip + 1)[2] as f32;
            Kind::Volume
        } else if desc.layers > 1 || desc.kind == TEXTURE_2D_ARRAY {
            Kind::Array
        } else {
            Kind::Flat
        };
        let mut view = src;
        if kind == Kind::Array {
            view.kind = TEXTURE_2D_ARRAY
        }
        let filter = if linear { LINEAR } else { NEAREST };
        let sampler = Sampler {
            min: filter,
            mag: filter,
            wrap: [CLAMP_TO_EDGE; 3],
            ..Default::default()
        };
        self.triangle(
            dev,
            compiler,
            dst,
            rect,
            Sample { view, sampler },
            kind,
            params,
        )
    }
    pub fn mip(
        &mut self,
        dev: &mut dyn Device,
        compiler: &mut Compiler,
        src: View,
        dst: View,
        d: Image,
    ) -> Result {
        let [w, h, _] = d.extent(src.mip);
        let [dw, dh, _] = d.extent(dst.mip);
        self.blit(
            dev,
            compiler,
            src,
            d,
            [0, 0, w as i32, h as i32],
            surface(dst, dw, dh, 1, d.format.depth()),
            [0, 0, dw as i32, dh as i32],
            true,
        )
    }
}
