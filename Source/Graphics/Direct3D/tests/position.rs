// SPDX-License-Identifier: Apache-2.0
use overdone_direct3d::driver::shader::translate;
use rspirv::{
    binary::Assemble,
    dr::{Builder, Operand},
    spirv::{
        AddressingModel, BuiltIn, Capability, Decoration, ExecutionModel, FunctionControl,
        MemoryModel, StorageClass::Output,
    },
};

// Generate a small vertex shader with either a standalone position output
// or a gl_PerVertex block. Put Position second to exercise member lookup.
fn vertex_shader(block: bool) -> Vec<u32> {
    let mut b = Builder::new();
    b.set_version(1, 0);
    b.capability(Capability::Shader);
    b.memory_model(AddressingModel::Logical, MemoryModel::GLSL450);
    let float = b.type_float(32, None);
    let vec4 = b.type_vector(float, 4);
    let position = [Operand::BuiltIn(BuiltIn::Position)];
    let output_type = if block {
        let ty = b.type_struct([float, vec4]);
        b.decorate(ty, Decoration::Block, []);
        b.member_decorate(
            ty,
            0,
            Decoration::BuiltIn,
            [Operand::BuiltIn(BuiltIn::PointSize)],
        );
        b.member_decorate(ty, 1, Decoration::BuiltIn, position.clone());
        ty
    } else {
        vec4
    };
    let ptr = b.type_pointer(None, Output, output_type);
    let out = b.variable(ptr, None, Output, None);
    if !block {
        b.decorate(out, Decoration::BuiltIn, position);
    }
    let void = b.type_void();
    let sig = b.type_function(void, []);
    let main = b
        .begin_function(void, None, FunctionControl::NONE, sig)
        .unwrap();
    b.begin_block(None).unwrap();
    let dest = if block {
        let ptr = b.type_pointer(None, Output, vec4);
        let uint = b.type_int(32, 0);
        let index = b.constant_bit32(uint, 1);
        b.access_chain(ptr, None, out, [index]).unwrap()
    } else {
        out
    };
    let zero = b.constant_null(vec4);
    b.store(dest, zero, None, []).unwrap();
    b.ret().unwrap();
    b.end_function().unwrap();
    b.entry_point(ExecutionModel::Vertex, main, "main", [out]);
    b.module().assemble()
}

#[test]
fn depth_and_color_passes_get_precise_vertex_positions() {
    for block in [true, false] {
        let shader = translate(&vertex_shader(block), true).unwrap();
        assert!(
            shader
                .hlsl
                .contains("precise float4 gl_Position : SV_Position;"),
            "{}",
            shader.hlsl
        );
    }
}
