// SPDX-License-Identifier: Apache-2.0
//! Pixels reach us packed by the engine's existing transfer code. In
//! particular RGB is padded to RGBA and depth24 is converted to float.
use super::gl::*;
use windows::Win32::Graphics::Dxgi::Common::*;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) struct Format {
    pub color: DXGI_FORMAT,
    pub block: u32,
    pub bytes: u32,
}
impl Format {
    pub fn new(id: u32) -> Result<Self, String> {
        let (color, bytes, block) = match id {
            RGBA8 | RGBA | RGB8 | RGB => (DXGI_FORMAT_R8G8B8A8_UNORM, 4, 1),
            SRGB8_ALPHA8 | SRGB_ALPHA | SRGB8 | SRGB => (DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, 4, 1),
            R8 => (DXGI_FORMAT_R8_UNORM, 1, 1),
            RG8 => (DXGI_FORMAT_R8G8_UNORM, 2, 1),
            RGBA16 => (DXGI_FORMAT_R16G16B16A16_UNORM, 8, 1),
            RGBA16F | RGB16F => (DXGI_FORMAT_R16G16B16A16_FLOAT, 8, 1),
            RG16F => (DXGI_FORMAT_R16G16_FLOAT, 4, 1),
            R16F => (DXGI_FORMAT_R16_FLOAT, 2, 1),
            RGBA32F | RGB32F => (DXGI_FORMAT_R32G32B32A32_FLOAT, 16, 1),
            RG32F => (DXGI_FORMAT_R32G32_FLOAT, 8, 1),
            R32F => (DXGI_FORMAT_R32_FLOAT, 4, 1),
            R32UI => (DXGI_FORMAT_R32_UINT, 4, 1),
            RG32UI => (DXGI_FORMAT_R32G32_UINT, 8, 1),
            RGBA32UI => (DXGI_FORMAT_R32G32B32A32_UINT, 16, 1),
            DEPTH_COMPONENT16 => (DXGI_FORMAT_D16_UNORM, 2, 1),
            DEPTH_COMPONENT32F | DEPTH_COMPONENT32 | DEPTH_COMPONENT24 | DEPTH_COMPONENT => {
                (DXGI_FORMAT_D32_FLOAT, 4, 1)
            }
            COMPRESSED_RGB_S3TC_DXT1_EXT | COMPRESSED_RGBA_S3TC_DXT1_EXT => {
                (DXGI_FORMAT_BC1_UNORM, 8, 4)
            }
            COMPRESSED_SRGB_S3TC_DXT1_EXT | COMPRESSED_SRGB_ALPHA_S3TC_DXT1_EXT => {
                (DXGI_FORMAT_BC1_UNORM_SRGB, 8, 4)
            }
            COMPRESSED_RGBA_S3TC_DXT3_EXT => (DXGI_FORMAT_BC2_UNORM, 16, 4),
            COMPRESSED_SRGB_ALPHA_S3TC_DXT3_EXT => (DXGI_FORMAT_BC2_UNORM_SRGB, 16, 4),
            COMPRESSED_RGBA_S3TC_DXT5_EXT => (DXGI_FORMAT_BC3_UNORM, 16, 4),
            COMPRESSED_SRGB_ALPHA_S3TC_DXT5_EXT => (DXGI_FORMAT_BC3_UNORM_SRGB, 16, 4),
            _ => return Err(format!("unknown image format {id:#x}")),
        };
        Ok(Self {
            color,
            bytes,
            block,
        })
    }
    pub fn depth(self) -> bool {
        matches!(self.color, DXGI_FORMAT_D32_FLOAT | DXGI_FORMAT_D16_UNORM)
    }
    pub fn storage(self) -> DXGI_FORMAT {
        match self.color {
            DXGI_FORMAT_D16_UNORM => DXGI_FORMAT_R16_TYPELESS,
            DXGI_FORMAT_D32_FLOAT => DXGI_FORMAT_R32_TYPELESS,
            DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => {
                DXGI_FORMAT_R8G8B8A8_TYPELESS
            }
            DXGI_FORMAT_BC1_UNORM | DXGI_FORMAT_BC1_UNORM_SRGB => DXGI_FORMAT_BC1_TYPELESS,
            DXGI_FORMAT_BC2_UNORM | DXGI_FORMAT_BC2_UNORM_SRGB => DXGI_FORMAT_BC2_TYPELESS,
            DXGI_FORMAT_BC3_UNORM | DXGI_FORMAT_BC3_UNORM_SRGB => DXGI_FORMAT_BC3_TYPELESS,
            _ => self.color,
        }
    }
    pub fn sampled(self) -> DXGI_FORMAT {
        match self.color {
            DXGI_FORMAT_D16_UNORM => DXGI_FORMAT_R16_UNORM,
            DXGI_FORMAT_D32_FLOAT => DXGI_FORMAT_R32_FLOAT,
            _ => self.color,
        }
    }
    pub fn pitch(self, w: u32) -> u32 {
        w.div_ceil(self.block) * self.bytes
    }
    pub fn rows(self, h: u32) -> u32 {
        h.div_ceil(self.block)
    }
}

pub(super) fn vertex(kind: u32, size: u32, normalized: bool) -> Result<DXGI_FORMAT, String> {
    let f = match (kind, size, normalized) {
        (FLOAT, 1, _) => DXGI_FORMAT_R32_FLOAT,
        (FLOAT, 2, _) => DXGI_FORMAT_R32G32_FLOAT,
        (FLOAT, 3, _) => DXGI_FORMAT_R32G32B32_FLOAT,
        (FLOAT, 4, _) => DXGI_FORMAT_R32G32B32A32_FLOAT,
        (HALF_FLOAT, 1, _) => DXGI_FORMAT_R16_FLOAT,
        (HALF_FLOAT, 2, _) => DXGI_FORMAT_R16G16_FLOAT,
        (HALF_FLOAT, 4, _) => DXGI_FORMAT_R16G16B16A16_FLOAT,
        (UNSIGNED_BYTE, 1, true) => DXGI_FORMAT_R8_UNORM,
        (UNSIGNED_BYTE, 2, true) => DXGI_FORMAT_R8G8_UNORM,
        (UNSIGNED_BYTE, 4, true) => DXGI_FORMAT_R8G8B8A8_UNORM,
        (BYTE, 4, true) => DXGI_FORMAT_R8G8B8A8_SNORM,
        (UNSIGNED_SHORT, 2, true) => DXGI_FORMAT_R16G16_UNORM,
        (UNSIGNED_SHORT, 4, true) => DXGI_FORMAT_R16G16B16A16_UNORM,
        (SHORT, 2, true) => DXGI_FORMAT_R16G16_SNORM,
        (SHORT, 4, true) => DXGI_FORMAT_R16G16B16A16_SNORM,
        (UNSIGNED_BYTE, 4, false) => DXGI_FORMAT_R8G8B8A8_UINT,
        (UNSIGNED_SHORT, 2, false) => DXGI_FORMAT_R16G16_UINT,
        (UNSIGNED_SHORT, 4, false) => DXGI_FORMAT_R16G16B16A16_UINT,
        (UNSIGNED_INT, 1, _) => DXGI_FORMAT_R32_UINT,
        (UNSIGNED_INT, 2, _) => DXGI_FORMAT_R32G32_UINT,
        (UNSIGNED_INT, 3, _) => DXGI_FORMAT_R32G32B32_UINT,
        (UNSIGNED_INT, 4, _) => DXGI_FORMAT_R32G32B32A32_UINT,
        (INT, 1, _) => DXGI_FORMAT_R32_SINT,
        _ => {
            return Err(format!(
                "unsupported vertex input {kind:#x}x{size} normalized={normalized}"
            ))
        }
    };
    Ok(f)
}
pub(super) fn address(wrap: u32) -> i32 {
    match wrap {
        MIRRORED_REPEAT => 2,
        CLAMP_TO_EDGE => 3,
        CLAMP_TO_BORDER => 4,
        _ => 1,
    }
}
pub(super) fn compare(func: u32) -> i32 {
    if (NEVER..=ALWAYS).contains(&func) {
        (func - NEVER + 1) as i32
    } else {
        8
    }
}
pub(super) fn blend(mode: u32, alpha: bool) -> i32 {
    match mode {
        ZERO => 1,
        ONE => 2,
        SRC_COLOR if !alpha => 3,
        ONE_MINUS_SRC_COLOR if !alpha => 4,
        SRC_ALPHA | SRC_COLOR => 5,
        ONE_MINUS_SRC_ALPHA | ONE_MINUS_SRC_COLOR => 6,
        DST_COLOR if !alpha => 9,
        ONE_MINUS_DST_COLOR if !alpha => 10,
        DST_ALPHA | DST_COLOR => 7,
        ONE_MINUS_DST_ALPHA | ONE_MINUS_DST_COLOR => 8,
        SRC_ALPHA_SATURATE => 11,
        CONSTANT_ALPHA | CONSTANT_COLOR => 14,
        ONE_MINUS_CONSTANT_ALPHA | ONE_MINUS_CONSTANT_COLOR => 15,
        _ => 2,
    }
}
pub(super) fn topology(mode: u32) -> Result<i32, String> {
    Ok(match mode {
        POINTS => 1,
        LINES => 2,
        LINE_STRIP => 3,
        TRIANGLES | PATCHES => 4,
        TRIANGLE_STRIP => 5,
        _ => return Err(format!("unsupported topology {mode:#x}")),
    })
}
