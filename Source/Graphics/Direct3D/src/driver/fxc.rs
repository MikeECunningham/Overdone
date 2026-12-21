// SPDX-License-Identifier: Apache-2.0
//! Shader Model 5 bytecode is common to both APIs. Cache by translated
//! source, not by program name: many game variants share one stage.
use super::{
    shader::{self, Source},
    types::*,
};
use std::{collections::HashMap, fs, path::PathBuf, sync::Arc};
use windows::{
    core::{s, PCSTR},
    Win32::Graphics::Direct3D::{Fxc::*, ID3DBlob},
};

#[derive(Default)]
pub struct Compiler {
    objects: HashMap<blake3::Hash, Arc<[u8]>>,
    dir: Option<PathBuf>,
}
pub fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: the owning reference keeps the compiler's allocation alive.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}
fn compile(text: &str, vertex: bool) -> Result<Vec<u8>> {
    let mut blob = None;
    let mut diagnostics = None;
    let profile = if vertex { s!("vs_5_0") } else { s!("ps_5_0") };
    // SAFETY: the input is length-delimited, no includes or macros, and
    // both output objects live until the result has been copied.
    let result = unsafe {
        D3DCompile(
            text.as_ptr().cast(),
            text.len(),
            PCSTR::null(),
            None,
            None,
            s!("main"),
            profile,
            D3DCOMPILE_OPTIMIZATION_LEVEL0 | D3DCOMPILE_SKIP_OPTIMIZATION,
            0,
            &mut blob,
            Some(&mut diagnostics),
        )
    };
    result.map_err(|e| {
        diagnostics
            .as_ref()
            .map(|diag| {
                String::from_utf8_lossy(blob_bytes(diag))
                    .trim_end_matches('\0')
                    .to_owned()
            })
            .unwrap_or_else(|| e.to_string())
    })?;
    Ok(blob_bytes(&blob.ok_or("compiler returned no shader")?).to_vec())
}
impl Compiler {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self {
            dir: dir.filter(|p| fs::create_dir_all(p).is_ok()),
            ..Default::default()
        }
    }
    fn code(&mut self, source: &str, vertex: bool) -> Result<(u64, Arc<[u8]>)> {
        let mut h = blake3::Hasher::new();
        h.update(if vertex { b"vs5-01" } else { b"ps5-01" });
        let key = h.update(source.as_bytes()).finalize();
        let id = u64::from_le_bytes(key.as_bytes()[..8].try_into().unwrap());
        if let Some(code) = self.objects.get(&key) {
            return Ok((id, code.clone()));
        }
        let path = self
            .dir
            .as_ref()
            .map(|dir| dir.join(format!("{}.dxbc", key.to_hex())));
        let cached = path.as_ref().and_then(|p| {
            let size = fs::metadata(p).ok()?.len();
            if !(64..=16 * 1024 * 1024).contains(&size) {
                return None;
            }
            let mut bytes = fs::read(p).ok()?;
            let n = bytes.len().checked_sub(32)?;
            if !bytes.starts_with(b"DXBC") || blake3::hash(&bytes[..n]).as_bytes() != &bytes[n..] {
                return None;
            }
            bytes.truncate(n);
            Some(bytes)
        });
        let mut bytes = if let Some(v) = cached {
            v
        } else {
            let mut bytes = compile(source, vertex)?;
            if let Some(p) = path {
                let n = bytes.len();
                bytes.extend_from_slice(blake3::hash(&bytes).as_bytes());
                let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
                if fs::write(&tmp, &bytes).is_ok() && fs::rename(&tmp, &p).is_err() {
                    let _ = fs::remove_file(&tmp);
                }
                bytes.truncate(n);
            }
            bytes
        };
        let code: Arc<[u8]> = std::mem::take(&mut bytes).into();
        self.objects.insert(key, code.clone());
        Ok((id, code))
    }
    fn stage(&mut self, source: Source, vertex: bool) -> Result<Shader> {
        if source.images.len() > 16
            || source.blocks.len() > 14
            || source
                .images
                .iter()
                .chain(&source.blocks)
                .any(|&n| n as usize >= NUNIT)
        {
            return Err("shader exceeds the Direct3D 11 feature level binding limits".into());
        }
        let inputs = if vertex {
            shader::input_locations(&source.hlsl)
        } else {
            Vec::new()
        };
        let (id, code) = self.code(&source.hlsl, vertex)?;
        Ok(Shader {
            id,
            code,
            images: source.images,
            blocks: source.blocks,
            inputs,
        })
    }
    pub fn program(&mut self, vert: &[u32], frag: &[u32]) -> Result<Program> {
        let vs = shader::translate(vert, true)?;
        let mut ps = shader::translate(frag, false)?;
        shader::match_registers(&vs.hlsl, &mut ps.hlsl);
        Ok(Program {
            vs: self.stage(vs, true)?,
            ps: self.stage(ps, false)?,
        })
    }
    pub fn internal(&mut self, vs: &str, ps: &str, images: Vec<u32>) -> Result<Program> {
        Ok(Program {
            vs: self.stage(
                Source {
                    hlsl: vs.into(),
                    blocks: vec![0],
                    ..Source::default()
                },
                true,
            )?,
            ps: self.stage(
                Source {
                    hlsl: ps.into(),
                    blocks: vec![0],
                    images,
                },
                false,
            )?,
        })
    }
}
