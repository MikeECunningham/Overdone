// SPDX-License-Identifier: Apache-2.0
//! End-to-end tests with the local SDK. No game content is required.
//! Run sequentially as NGX initializes a process-wide feature per API.
use crate::{
    driver::{api as dx, tests::window},
    ngx::{self, Frame},
};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::DestroyWindow};

struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        ngx::shutdown();
        dx::dx_shutdown();
        // SAFETY: owned here, on the creating thread, until after teardown.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn exercise(version: u32) -> Result<(), String> {
    let w = Window(window()?);
    let logs = std::env::temp_dir().join("overdone-dlss-test");
    std::fs::create_dir_all(&logs).map_err(|e| e.to_string())?;
    // SAFETY: this thread keeps the window and device alive between
    // initialization and shutdown. DirectX never calls the GL loader.
    if !unsafe { dx::start(version, w.0 .0, false, None, None, || {}) } {
        return Err(format!("Cannot start Direct3D {version}"));
    }
    if !unsafe { ngx::available(true, &logs, true, |_| std::ptr::null()) } {
        return Err(format!("DLSS unavailable on {}", dx::device_name()));
    }

    for ([rw, rh], [w, h], quality) in [
        ([854u32, 480u32], [1280u32, 720u32], 2),
        ([1280, 720], [1280, 720], 5),
        ([960, 540], [1920, 1080], 0),
    ] {
        let mut f = Frame {
            images: [501, 502, 503, 504],
            render: [rw, rh],
            display: [w, h],
            jitter: [0.; 2],
            motion_scale: [-(rw as f32), -(rh as f32)],
            quality,
            preset: 0,
            reset: 1,
            elapsed_ms: 16.7,
        };
        for (i, format) in [0x881a, 0x8cac, 0x822f, 0x881a].into_iter().enumerate() {
            let [width, height] = if i == 3 { f.display } else { f.render };
            let id = f.images[i];
            dx::dx_texture(id, 0x0de1);
            dx::dx_storage(
                id,
                width.max(height).ilog2() + 1,
                format,
                width,
                height,
                1,
                1,
                i == 3,
            );
        }
        let count = (rw * rh) as usize;
        let upload = |slot, bytes: &[u8]| dx::upload(f.images[slot], 0, [0; 3], [rw, rh, 1], bytes);
        assert!(upload(1, &0.5f32.to_le_bytes().repeat(count)));
        assert!(upload(2, &vec![0u8; 4 * count]));
        for tick in 0..12 {
            f.reset = u32::from(tick == 0 || tick == 6);
            // Alternating FP16 red and blue detects stale results after a cut.
            let (first, last) = if tick < 6 {
                (0x3c00u16, 0u16)
            } else {
                (0, 0x3c00)
            };
            if f.reset != 0 {
                let pixel = [first, 0x3400u16, last, 0x3c00]
                    .map(u16::to_le_bytes)
                    .concat();
                assert!(upload(0, &pixel.repeat(count)));
            }
            f.jitter = [
                ((tick % 3) as f32 - 1.) * 0.32,
                ((tick % 2) as f32 - 0.5) * 0.8,
            ];
            assert!(ngx::draw(&f), "Direct3D {version} at {rw}x{rh}");
            if matches!(tick, 0 | 5 | 6 | 11) {
                let mut pixel = [0; 8];
                assert!(dx::read(
                    f.images[3],
                    0,
                    [w / 2, h / 2, 0],
                    [1; 3],
                    &mut pixel
                ));
                let red = u16::from_le_bytes([pixel[0], pixel[1]]);
                let blue = u16::from_le_bytes([pixel[4], pixel[5]]);
                let (high, low) = if tick < 6 { (red, blue) } else { (blue, red) };
                assert!(
                    (0x3a00..=0x3e00).contains(&high) && low & 0x7fff < 0x3400,
                    "unexpected FP16 pixel at tick {tick}: {pixel:x?}"
                );
            }
        }
        for id in f.images {
            dx::dx_texture_delete(id);
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires the local Windows SDK and a compatible GPU"]
fn dlss11() -> Result<(), String> {
    exercise(11)
}
#[test]
#[ignore = "requires the local Windows SDK and a compatible GPU"]
fn dlss12() -> Result<(), String> {
    exercise(12)
}
