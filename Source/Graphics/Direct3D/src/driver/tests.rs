// SPDX-License-Identifier: Apache-2.0
//! Native hardware tests. Run with --ignored on Windows, optionally with
//! OVERDONE_D3D_WARP=1 for the software adapter.
use super::{
    fxc::Compiler,
    gl::*,
    images::{Images, Transfer},
    screen::Screen,
    types::*,
};
use windows::{
    core::w,
    Win32::{Foundation::HWND, UI::WindowsAndMessaging::*},
};

pub(crate) fn window() -> Result<HWND> {
    unsafe {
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
    .map_err(super::adapter::error)
}

fn verify(version: u32) -> Result {
    let window = window()?;
    let mut scene = super::scene::Scene::new(version, window, false, None, || {})?;
    assert_eq!(
        scene.frames, 0,
        "the display check must not count as a game frame"
    );
    println!("Adapter {}", scene.device.name());
    external_resolve(&mut scene)?;
    check(&mut *scene.device)?;
    instance_ring(&mut scene)?;
    drop(scene);
    unsafe { DestroyWindow(window) }.map_err(super::adapter::error)
}

#[test]
fn compact_instance_window() {
    let mut input = Input {
        len: 1,
        ..Default::default()
    };
    input.attrs[0] = Attribute {
        size: 3,
        ..Default::default()
    };
    input.streams[0] = Stream {
        buffer: 5,
        offset: 24,
        stride: 12,
        divisor: 2,
    };
    assert_eq!(input.instance_range(0, 3), Some(24..48));
    assert_eq!(input.instance_range(0, u32::MAX), None);
    input.attrs[0].offset = 8;
    assert_eq!(input.instance_range(0, 2), None);
    input.attrs[0].offset = 0;
    input.streams[0].offset = u32::MAX;
    assert_eq!(input.instance_range(0, 2), None);
    input.streams[0].offset = 0;
    input.streams[0].divisor = 0;
    assert_eq!(input.instance_range(0, 2), None);
}

// Overwrite the same subrange between two draws before flushing. Both
// rows of quads must retain the positions they were submitted with.
fn instance_ring(scene: &mut super::scene::Scene) -> Result {
    let shader = scene.compiler.internal(
        "struct SPIRV_Cross_Input { float2 center : TEXCOORD0; uint id : SV_VertexID; };
         float4 main(SPIRV_Cross_Input v) : SV_Position {
            float2 p = float2((v.id & 1) ? 0.5 : -0.5, (v.id & 2) ? 0.5 : -0.5);
            return float4(v.center + p, 0.5, 1);
         }",
        "float4 main() : SV_Target { return float4(0, 1, 0, 1); }",
        vec![],
    )?;
    scene.programs.insert(31, shader);
    scene.images.create(32, TEXTURE_2D);
    let d = &mut *scene.device;
    scene
        .images
        .allocate(d, 32, 1, RGBA8, [16, 16, 1], 1, false)?;
    let mut target = Target {
        count: 1,
        ..Default::default()
    };
    target.colors[0].texture = 32;
    let dst = scene.images.target(d, &target)?;
    d.clear(&dst, Some([1., 0., 0., 1.]), false)?;
    let mut input = Input {
        len: 1,
        ..Default::default()
    };
    input.attrs[0] = Attribute {
        kind: FLOAT,
        size: 2,
        ..Default::default()
    };
    input.streams[0] = Stream {
        buffer: 33,
        offset: 8,
        stride: 8,
        divisor: 1,
    };
    scene.input = input;
    scene.buffer(33, 40, None)?;
    for y in [-0.5, 0.5] {
        let bytes = [-0.5f32, y, 0.5, y].map(f32::to_ne_bytes);
        let buffer = scene.get_buffer(33)?;
        buffer.data[8..24].copy_from_slice(bytes.as_flattened());
        buffer.mark(8, 16)?;
        let state = State {
            viewport: [0, 0, 16, 16],
            style: Style {
                mask: 15,
                src: ONE,
                src_alpha: ONE,
                ..Default::default()
            },
            ..Default::default()
        };
        let cmd = Command {
            program: 31,
            topology: TRIANGLE_STRIP,
            count: 4,
            instances: 2,
            ..Default::default()
        };
        scene.draw(&target, state, cmd, &[TextureUnit::default(); NUNIT])?;
    }
    let mut rgba = [0; 16 * 16 * 4];
    scene.images.transfer(
        &mut *scene.device,
        32,
        0,
        [0; 3],
        [16, 16, 1],
        Transfer::Read(&mut rgba),
    )?;
    assert!(rgba
        .as_chunks::<4>()
        .0
        .iter()
        .all(|p| *p == [0, 255, 0, 255]));
    Ok(())
}
// Simulate a driver recycling a tiled render target through a round
// transition. The top-left quarter is the only area the new scene writes.
// Name reuse, resizing and mip aliases must not leak an old frame or
// overwrite a previous draw in the same target.
fn clipped_first_frame(d: &mut dyn Device) -> Result {
    let mut images = Images::default();
    let mut compiler = Compiler::default();
    let mut screen = Screen::default();
    for size in [128, 134, 130, 128, 134, 130] {
        images.create(7, TEXTURE_2D);
        images.allocate(d, 7, 2, RGBA8, [size, size, 1], 1, false)?;
        let (view, _) = images.get(7)?;
        let mut poison = Surface {
            width: size,
            height: size,
            count: 1,
            samples: 1,
            ..Default::default()
        };
        poison.colors[0] = View { levels: 1, ..view };
        // Bypass the engine's knowledge of which areas have been written.
        d.clear(&poison, Some([1., 0., 1., 1.]), false)?;
        let mut target = Target {
            count: 1,
            ..Default::default()
        };
        target.colors[0].texture = 7;
        let dst = images.target(d, &target)?;
        let half = (size / 2) as i32;
        screen.clear(
            d,
            &mut compiler,
            &dst,
            Some([0., 1., 0., 1.]),
            false,
            Some([0, 0, half, half]),
        )?;
        images.create(8, TEXTURE_2D);
        images.alias(d, 8, 7, View { levels: 1, ..view })?;
        images.delete(d, 7);
        let mut pixel = [255; 4];
        images.transfer(
            d,
            8,
            0,
            [size - 1, size - 1, 0],
            [1; 3],
            Transfer::Read(&mut pixel),
        )?;
        assert_eq!(pixel, [0; 4]);
        images.transfer(d, 8, 0, [0; 3], [1; 3], Transfer::Read(&mut pixel))?;
        assert_eq!(pixel, [0, 255, 0, 255]);
        images.delete(d, 8);
    }
    Ok(())
}

fn check(d: &mut dyn Device) -> Result {
    compressed_mips(d)?;
    clipped_first_frame(d)?;
    let mut compiler = Compiler::default();
    let mut images = Images::default();
    let mut screen = Screen::default();
    for id in 1..=3 {
        images.create(id, TEXTURE_2D);
        images.allocate(d, id, 3, RGBA8, [64, 64, 1], 1, false)?;
    }
    let target = |id| Target {
        count: 1,
        colors: [Attachment {
            texture: id,
            ..Default::default()
        }; 8],
        ..Default::default()
    };
    let src = images.target(d, &target(1))?;
    let dst = images.target(d, &target(2))?;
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
    if d.timestamp_bits() > 0 {
        d.timestamp(41)?;
        assert_eq!(d.occlusion(Query::Poll(41))?, None);
    }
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
    if d.timestamp_bits() > 0 {
        d.timestamp(43)?;
    }
    let mut data = vec![0; 64 * 64 * 4];
    images.transfer(d, 2, 0, [0; 3], [64, 64, 1], Transfer::Read(&mut data))?;
    assert_eq!(d.occlusion(Query::Poll(42))?, Some(64 * 64));
    if d.timestamp_bits() > 0 {
        let first = d.occlusion(Query::Poll(41))?.expect("completed timestamp");
        let last = d.occlusion(Query::Poll(43))?.expect("completed timestamp");
        assert!(first > 0 && last >= first);
        // A reused name must not expose its old value before submission.
        d.timestamp(41)?;
        assert_eq!(d.occlusion(Query::Poll(41))?, None);
        d.occlusion(Query::Delete(41))?;
        d.occlusion(Query::Delete(43))?;
    }
    d.occlusion(Query::Begin(42))?;
    d.occlusion(Query::End)?;
    assert_eq!(&data[..4], &[0, 0, 255, 255]);
    assert_eq!(&data[data.len() - 4..], &[255, 0, 0, 255]);
    images.transfer(d, 3, 0, [0; 3], [64, 64, 1], Transfer::Write(&data))?;
    for (a, b, desc) in images.mipmap(3)? {
        images.prepare(d, a)?;
        screen.mip(d, &mut compiler, a, b, desc)?;
        images.written(b);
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
        images.allocate(d, id, 1, format, [16, 16, 1], 1, false)?;
    }
    let mut target = Target {
        count: 1,
        ..Default::default()
    };
    target.colors[0].texture = 10;
    target.depth.texture = 11;
    let dst = images.target(d, &target)?;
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
            instances: &[&[]; NSLOT],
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
    verify(11)
}

#[test]
#[ignore = "needs a Direct3D 12 device and Windows desktop"]
fn direct3d12() -> Result {
    verify(12)
}

#[test]
#[ignore = "needs a Direct3D 12 device and Windows desktop"]
fn replace_missing_attachments_before_retrying() -> Result {
    use super::api::{self as dx, PresentResult};
    let window = window()?;
    // SAFETY: this thread owns the window through dx_shutdown.
    assert!(unsafe { dx::start(12, window.0, false, None, None, || {}) });
    let mut target = Target {
        count: 1,
        ..Default::default()
    };
    target.colors[0].texture = 1;
    target.depth.texture = 2;
    for frames in 0..2 {
        dx::dx_texture(1, TEXTURE_2D);
        dx::dx_texture(2, TEXTURE_2D);
        assert_eq!(dx::dx_present(1, 0), PresentResult::Recreate);
        dx::dx_storage(1, 1, RGBA8, 127, 95, 1, 1, false);
        assert_eq!(dx::dx_present(1, 2), PresentResult::Recreate);
        assert_eq!(dx::dx_frames(), frames);
        dx::dx_storage(2, 1, DEPTH_COMPONENT32F, 127, 95, 1, 1, false);
        dx::dx_clear(&target, 1, 1, &[0.; 4], 0, &[0, 0, 127, 95]);
        assert_eq!(dx::dx_present(1, 2), PresentResult::Presented);
        assert_eq!(dx::dx_frames(), frames + 1);
        dx::dx_texture_delete(1);
        dx::dx_texture_delete(2);
    }
    dx::dx_shutdown();
    unsafe { DestroyWindow(window) }.map_err(super::adapter::error)
}

// A 2-D block-compressed mip chain reaches non-block-sized levels even
// when both dimensions of the top level are multiples of four.
fn compressed_mips(d: &mut dyn Device) -> Result {
    let mut images = Images::default();
    let name = 300;
    for fmt in [COMPRESSED_RGB_S3TC_DXT1_EXT, COMPRESSED_RGBA_S3TC_DXT5_EXT] {
        for [width, height] in [[64u32, 44], [44, 64], [44, 44], [64, 64], [17, 13]] {
            let levels = width.ilog2() + 1;
            images.create(name, TEXTURE_2D);
            images.allocate(d, name, levels, fmt, [width, height, 1], 1, false)?;
            let (_, image) = images.get(name)?;
            for mip in 0..image.levels {
                let [w, h, depth] = image.extent(mip);
                let size = [w, h, depth];
                let bytes = (image.format.pitch(w) * image.format.rows(h)) as usize;
                let mut pixels: Vec<_> = (0..bytes)
                    .map(|i| (i as u8).wrapping_add(mip as u8))
                    .collect();
                images.transfer(d, name, mip, [0; 3], size, Transfer::Write(&pixels))?;
                let mut readback = vec![0; bytes];
                images.transfer(d, name, mip, [0; 3], size, Transfer::Read(&mut readback))?;
                assert_eq!(readback, pixels, "{w} x {h}, mip {mip}");
                // Change just the last block, including a partially covered
                // right or bottom edge. The other blocks must survive.
                let x = (w - 1) & !3;
                let y = (h - 1) & !3;
                let last = bytes - image.format.bytes as usize;
                pixels[last..].fill(0xa7);
                images.transfer(
                    d,
                    name,
                    mip,
                    [x, y, 0],
                    [w - x, h - y, 1],
                    Transfer::Write(&pixels[last..]),
                )?;
                images.transfer(d, name, mip, [0; 3], size, Transfer::Read(&mut readback))?;
                assert_eq!(readback, pixels, "edge of {w} x {h}, mip {mip}");
            }
            images.delete(d, name);
        }
    }
    Ok(())
}

// Exercise the optional post pass and its state transitions even on the
// software adapter or in a build without an upscaling SDK. Follow it with
// the normal shader, stream, visibility and readback tests above.
fn external_resolve(scene: &mut super::scene::Scene) -> Result {
    use super::upscale::resolve;
    use windows::{
        core::Interface,
        Win32::Graphics::{Direct3D11::*, Direct3D12::*},
    };
    let names = [41, 42, 43, 44];
    let version = scene.version;
    for output in [[96, 72], [64, 48]] {
        let input = [64, 48];
        for (i, id) in names.into_iter().enumerate() {
            let format = [RGBA16F, DEPTH_COMPONENT32F, RG16F, RGBA16F][i];
            let [w, h] = if i == 3 { output } else { input };
            scene.images.create(id, TEXTURE_2D);
            scene
                .images
                .allocate(&mut *scene.device, id, 7, format, [w, h, 1], 1, i == 3)?;
        }
        let mut never = |_, _| panic!("invalid pass reached driver");
        assert!(resolve(scene, names, [1, 1], output, &mut never).is_err());
        assert!(resolve(scene, [41, 42, 43, 41], input, input, &mut never).is_err());
        assert!(resolve(scene, [41, 43, 42, 44], input, output, &mut never).is_err());
        // Both failure and success may alter the command context.
        assert!(resolve(scene, names, input, output, &mut |_, _| Err(
            "unavailable".into()
        ))
        .is_err());
        let mut called = 0;
        resolve(scene, names, input, output, &mut |commands, textures| {
            called += 1;
            // SAFETY: checked resources and context are valid for this
            // callback only. Borrowing does not transfer COM ownership.
            unsafe {
                if version == 12 {
                    let list = ID3D12GraphicsCommandList::from_raw_borrowed(&commands).unwrap();
                    for (i, raw) in textures.iter().enumerate() {
                        let image = ID3D12Resource::from_raw_borrowed(raw).unwrap();
                        let flags = image.GetDesc().Flags;
                        assert_eq!(
                            flags.contains(D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),
                            i == 3
                        );
                    }
                    list.ClearState(None);
                } else {
                    let ctx = ID3D11DeviceContext::from_raw_borrowed(&commands).unwrap();
                    for (i, raw) in textures.iter().enumerate() {
                        let image: ID3D11Texture2D = ID3D11Resource::from_raw_borrowed(raw)
                            .unwrap()
                            .cast()
                            .map_err(super::adapter::error)?;
                        let mut desc = D3D11_TEXTURE2D_DESC::default();
                        image.GetDesc(&mut desc);
                        assert_eq!(
                            desc.BindFlags & D3D11_BIND_UNORDERED_ACCESS.0 as u32 != 0,
                            i == 3
                        );
                    }
                    ctx.ClearState();
                }
            }
            Ok(())
        })?;
        assert_eq!(called, 1);
        scene.device.drain_external()?;
        for name in names {
            scene.images.delete(&mut *scene.device, name);
        }
    }
    Ok(())
}
