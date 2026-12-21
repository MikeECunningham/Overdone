// SPDX-License-Identifier: Apache-2.0
//! Native hardware tests. Run with --ignored on Windows, optionally with
//! OVERDONE_D3D_WARP=1 for the software adapter.
use super::{
    adapter::Adapter,
    fxc::Compiler,
    gl::*,
    images::{Images, Transfer},
    screen::Screen,
    types::*,
};
use windows::{core::w, Win32::UI::WindowsAndMessaging::*};

fn verify(make: impl FnOnce(Adapter) -> Result<Box<dyn Device>>) -> Result {
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("Driver test"),
            WS_POPUP,
            0,
            0,
            128,
            128,
            None,
            None,
            None,
            None,
        )
    }
    .map_err(super::adapter::error)?;
    let mut adapter = Adapter::enumerate(window)?;
    let mut dev = make(adapter.remove(0))?;
    println!("Adapter {}", dev.name());
    check(&mut *dev)?;
    drop(dev);
    unsafe { DestroyWindow(window) }.map_err(super::adapter::error)
}
fn check(d: &mut dyn Device) -> Result {
    let mut compiler = Compiler::default();
    let mut images = Images::default();
    let mut screen = Screen::default();
    for id in 1..=3 {
        images.create(id, TEXTURE_2D);
        images.allocate(d, id, 3, RGBA8, [64, 64, 1], 1)?;
    }
    let target = |id| Target {
        count: 1,
        colors: [Attachment {
            texture: id,
            ..Default::default()
        }; 8],
        ..Default::default()
    };
    let src = images.target(&target(1))?;
    let dst = images.target(&target(2))?;
    screen.clear(d, &mut compiler, &src, Some([0., 0., 1., 1.]), false, None)?;
    screen.clear(
        d,
        &mut compiler,
        &src,
        Some([1., 0., 0., 1.]),
        false,
        Some([0, 0, 64, 32]),
    )?;
    let (_, desc) = images.get(1)?;
    d.occlusion(Query::Begin(42))?;
    screen.blit(
        d,
        &mut compiler,
        src.colors[0],
        desc,
        [0, 64, 64, 0],
        dst,
        [0, 0, 64, 64],
        false,
    )?;
    d.occlusion(Query::End)?;
    let mut data = vec![0; 64 * 64 * 4];
    images.transfer(d, 2, 0, [0; 3], [64, 64, 1], Transfer::Read(&mut data))?;
    assert_eq!(d.occlusion(Query::Poll(42))?, Some(64 * 64));
    d.occlusion(Query::Begin(42))?;
    d.occlusion(Query::End)?;
    assert_eq!(&data[..4], &[0, 0, 255, 255]);
    assert_eq!(&data[data.len() - 4..], &[255, 0, 0, 255]);
    images.transfer(d, 3, 0, [0; 3], [64, 64, 1], Transfer::Write(&data))?;
    for (a, b, desc) in images.mipmap(3)? {
        screen.mip(d, &mut compiler, a, b, desc)?
    }
    let mut mip = vec![0; 16 * 16 * 4];
    images.transfer(d, 3, 2, [0; 3], [16, 16, 1], Transfer::Read(&mut mip))?;
    assert_eq!(d.occlusion(Query::Poll(42))?, Some(0));
    d.occlusion(Query::Delete(42))?;
    assert_eq!(&mip[..4], &[0, 0, 255, 255]);
    assert_eq!(&mip[mip.len() - 4..], &[255, 0, 0, 255]);
    screen.blit(
        d,
        &mut compiler,
        dst.colors[0],
        desc,
        [0, 64, 64, 0],
        Surface::backbuffer(128, 128),
        [0, 0, 128, 128],
        true,
    )?;
    d.present(false)?;
    d.resize(112, 112)?;
    screen.blit(
        d,
        &mut compiler,
        dst.colors[0],
        desc,
        [0, 64, 64, 0],
        Surface::backbuffer(112, 112),
        [0, 0, 112, 112],
        true,
    )?;
    d.present(true)?;
    for i in 1..=3 {
        images.delete(d, i)
    }
    assert_eq!(images.bytes, 0);
    indexed_depth(d, &mut compiler)?;
    d.wait()
}

// Overgrowth uses reversed depth. A nearer red quad must survive a second,
// farther green draw using the same shader with new constants.
fn indexed_depth(d: &mut dyn Device, compiler: &mut Compiler) -> Result {
    let program = compiler.internal(
        "struct SPIRV_Cross_Input { float2 pos : TEXCOORD0; };
         cbuffer Draw : register(b0) { float4 params; };
         float4 main(SPIRV_Cross_Input v) : SV_Position { return float4(v.pos, params.w, 1); }",
        "cbuffer Draw : register(b0) { float4 params; };
         float4 main() : SV_Target { return float4(params.xyz, 1); }",
        vec![],
    )?;
    let mut images = Images::default();
    for (id, format) in [(10, RGBA8), (11, DEPTH_COMPONENT32F)] {
        images.create(id, TEXTURE_2D);
        images.allocate(d, id, 1, format, [16, 16, 1], 1)?;
    }
    let mut target = Target {
        count: 1,
        ..Default::default()
    };
    target.colors[0].texture = 10;
    target.depth.texture = 11;
    let dst = images.target(&target)?;
    d.clear(&dst, Some([0., 0., 1., 1.]), true)?;
    let mut input = Input {
        len: 1,
        indices: 3,
        ..Default::default()
    };
    input.attrs[0] = Attribute {
        kind: FLOAT,
        size: 2,
        ..Default::default()
    };
    input.streams[0] = Stream {
        buffer: 2,
        stride: 8,
        ..Default::default()
    };
    let vertices = [-1f32, -1., 1., -1., -1., 1., 1., 1.].map(f32::to_ne_bytes);
    let indices = [0u16, 0, 0, 1, 2, 1, 3, 2].map(u16::to_ne_bytes);
    d.buffer(2, 32, 0, vertices.as_flattened())?;
    d.buffer(3, 16, 0, indices.as_flattened())?;
    let state = State {
        viewport: [0, 0, 16, 16],
        style: Style {
            test: 1,
            write: 1,
            func: 0x0204, // GL_GREATER
            mask: 15,
            src: ONE,
            src_alpha: ONE,
            ..Default::default()
        },
        ..Default::default()
    };
    let cmd = Command {
        topology: TRIANGLES,
        count: 6,
        instances: 1,
        index_type: UNSIGNED_SHORT,
        offset: 4,
        ..Default::default()
    };
    for params in [[1f32, 0., 0., 0.75], [0., 1., 0., 0.25]] {
        let block = params.map(f32::to_ne_bytes);
        d.draw(&Packet {
            dst,
            program: &program,
            state,
            input: &input,
            cmd,
            samples: &[],
            blocks: &[block.as_flattened()],
        })?;
    }
    // Retire the source before readback to exercise deferred buffer lifetime.
    d.drop_buffer(2);
    d.drop_buffer(3);
    let mut rgba = [0; 16 * 16 * 4];
    images.transfer(d, 10, 0, [0; 3], [16, 16, 1], Transfer::Read(&mut rgba))?;
    assert!(
        rgba.as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [255, 0, 0, 255]),
        "first pixel {:?}",
        &rgba[..4]
    );
    images.delete(d, 10);
    images.delete(d, 11);
    Ok(())
}
#[test]
#[ignore = "needs a Direct3D 11 device and Windows desktop"]
fn direct3d11() -> Result {
    verify(|a| Ok(Box::new(super::d11::D11::new(a)?)))
}

#[test]
#[ignore = "needs a Direct3D 12 device and Windows desktop"]
fn direct3d12() -> Result {
    verify(|a| Ok(Box::new(super::d12::D12::new(a)?)))
}
