// SPDX-License-Identifier: Apache-2.0
//! Translate the same linked SPIR-V the engine reflects for its uniforms.
//! D3D's per-stage sampler and constant registers are much smaller than the
//! engine's sparse logical slot space. Assign dense registers independently
//! for each stage, retaining the engine units for submission.
#![forbid(unsafe_code)]
use spirv_cross2::{
    compile::hlsl::{CompilerOptions, HlslShaderModel},
    reflect::BuiltinResource,
    spirv::{BuiltIn, Decoration},
    targets::Hlsl,
    Compiler, Module,
};

#[derive(Clone, Debug, Default)]
pub struct Source {
    pub hlsl: String,
    pub images: Vec<u32>,
    pub blocks: Vec<u32>,
}

pub fn translate(words: &[u32], vertex: bool) -> Result<Source, String> {
    let mut compiler = Compiler::<Hlsl>::new(Module::from_words(words)).map_err(err)?;
    let active = compiler.active_interface_variables().map_err(err)?;
    let resources = compiler
        .shader_resources_for_active_variables(active)
        .map_err(err)?
        .all_resources()
        .map_err(err)?;
    let mut out = Source::default();
    if vertex {
        invariant_position(&mut compiler, &resources.builtin_outputs).map_err(err)?;
    }
    for (list, units, block) in [
        (resources.uniform_buffers, &mut out.blocks, true),
        (resources.sampled_images, &mut out.images, false),
    ] {
        for resource in list {
            let binding = compiler
                .decoration(resource.id, Decoration::Binding)
                .map_err(err)?
                .and_then(|n| n.as_literal())
                .ok_or("unbound shader resource")?;
            // Before reflection the two namespaces are separate. The engine
            // moves blocks to 64 + B when combining them into a single set.
            let logical = if block && binding >= 64 {
                binding - 64
            } else {
                binding
            };
            let register = units.len() as u32;
            units.push(logical);
            compiler
                .set_decoration(resource.id, Decoration::Binding, Some(register))
                .map_err(err)?;
        }
    }
    let active = compiler.active_interface_variables().map_err(err)?;
    compiler
        .set_enabled_interface_variables(active)
        .map_err(err)?;
    let mut opts = CompilerOptions::default();
    opts.shader_model = HlslShaderModel::ShaderModel5_0;
    opts.point_size_compat = true;
    opts.point_coord_compat = true;
    // Reversed depth is already [0,1]. Keep engine texture row zero at the
    // origin and turn the finished picture upright only on presentation.
    opts.common.flip_vertex_y = vertex;
    let artifact = compiler.compile(&opts).map_err(err)?;
    out.hlsl = clean_outputs(artifact.as_ref());
    Ok(out)
}

// Skinning feeds both a depth prepass and a separately compiled color pass.
// A rounding difference can make a triangle fail its own depth test. Have
// SPIRV-Cross mark just SV_Position as precise, leaving other math alone.
fn invariant_position(
    compiler: &mut Compiler<Hlsl>,
    outputs: &[BuiltinResource<'_>],
) -> Result<(), spirv_cross2::SpirvCrossError> {
    // SPIRV-Cross lists the members of each gl_PerVertex block consecutively
    // in declaration order. Position can also be a standalone output.
    for group in outputs.chunk_by(|a, b| a.resource.id == b.resource.id) {
        let Some(index) = group.iter().position(|o| o.builtin == BuiltIn::Position) else {
            continue;
        };
        let var = &group[index].resource;
        let block = var.base_type_id;
        if compiler.decoration(block, Decoration::Block)?.is_some() {
            return compiler.set_member_decoration_by_handle(
                block,
                index as u32,
                Decoration::Invariant,
                Some(()),
            );
        }
        return compiler.set_decoration(var.id, Decoration::Invariant, Some(()));
    }
    Ok(())
}

fn err(error: spirv_cross2::SpirvCrossError) -> String {
    error.to_string()
}

// Cross can omit an inactive output from the return type but still
// generate its assignment (e.g. color on a depth-only fullscreen pass).
fn clean_outputs(text: &str) -> String {
    let Some((_, tail)) = text.split_once("struct SPIRV_Cross_Output\n{") else {
        return text.into();
    };
    let Some((fields, _)) = tail.split_once("};") else {
        return text.into();
    };
    let mut result = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        if let Some(name) = line
            .trim_start()
            .strip_prefix("stage_output.")
            .and_then(|s| s.split_once(" = "))
            .map(|(s, _)| s)
        {
            if !name.contains(['[', '.']) && !fields.split_whitespace().any(|f| f == name) {
                continue;
            }
        }
        result.push_str(line);
    }
    result
}

fn signature<'a>(src: &'a str, decl: &str) -> Option<&'a str> {
    src.split_once(decl)?
        .1
        .split_once('{')?
        .1
        .split_once("};")
        .map(|(params, _)| params)
}
pub fn input_locations(src: &str) -> Vec<u32> {
    signature(src, "struct SPIRV_Cross_Input")
        .unwrap_or_default()
        .split(';')
        .filter_map(|field| {
            let (_, semantic) = field.split_once(':')?;
            semantic.trim().strip_prefix("TEXCOORD")?.parse().ok()
        })
        .collect()
}

/// Unused varyings can leave a hole. FXC assigns stage registers by field
/// order. Keep earlier fields in the pixel input even when unread.
pub fn match_registers(vertex: &str, pixel: &mut String) {
    let Some(v) = signature(vertex, "struct SPIRV_Cross_Output") else {
        return;
    };
    let Some(p) = signature(pixel, "struct SPIRV_Cross_Input") else {
        return;
    };
    let mut ordered = String::from("\n");
    for field in v.lines().filter(|s| s.contains(": TEXCOORD")) {
        let Some((decl, id)) = field.split_once(" : ") else {
            continue;
        };
        if let Some(f) = p.lines().find(|f| f.ends_with(id)) {
            ordered.push_str(f);
        } else if let Some((ty, _)) = decl.rsplit_once(' ') {
            ordered.push_str(&format!("{ty} padding_{} : {id}", id.trim_end_matches(';')));
        }
        ordered.push('\n');
    }
    for field in p.lines().filter(|f| f.contains(": SV_")) {
        ordered.push_str(field);
        ordered.push('\n');
    }
    if p != ordered && p.contains(": TEXCOORD") && v.contains(": TEXCOORD") {
        let pos = p.as_ptr() as usize - pixel.as_ptr() as usize;
        pixel.replace_range(pos..pos + p.len(), &ordered);
    }
}

#[test]
fn retains_registers_on_sparse_pixel_interfaces() {
    let vs =
        "struct SPIRV_Cross_Output\n{\n    float4 a : TEXCOORD0;\n    float2 b : TEXCOORD1;\n};";
    let mut ps =
        "struct SPIRV_Cross_Input\n{\n    float2 uv : TEXCOORD1;\n    float4 c : SV_Position;\n};"
            .to_owned();
    match_registers(vs, &mut ps);
    assert_eq!(input_locations(&ps), vec![0, 1]);
    assert!(ps.contains("float2 uv : TEXCOORD1;"));
    assert!(ps.contains("float4 c : SV_Position;"));
}

#[test]
fn reads_each_vertex_attribute_regardless_of_whitespace() {
    let src = "struct SPIRV_Cross_Input { float2 pos : TEXCOORD0; float3 nm:TEXCOORD5; uint v : SV_VertexID; };";
    assert_eq!(input_locations(src), [0, 5]);
}
