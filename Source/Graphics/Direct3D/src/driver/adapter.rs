// SPDX-License-Identifier: Apache-2.0
//! DXGI is shared. Both devices own a flip-model swap chain for the
//! game's existing HWND. Only the final, upright image reaches it.
use super::types::Result;
use windows::{
    core::Interface,
    Win32::{
        Foundation::HWND,
        Graphics::Dxgi::{Common::*, *},
        UI::WindowsAndMessaging::GetClientRect,
    },
};
pub struct Adapter {
    pub factory: IDXGIFactory2,
    pub gpu: IDXGIAdapter1,
    pub name: String,
    pub vendor: u32,
    pub hwnd: HWND,
}
pub fn error(e: windows::core::Error) -> String {
    format!("{} ({:#x})", e.message(), e.code().0)
}
impl Adapter {
    pub fn enumerate(hwnd: HWND) -> Result<Vec<Self>> {
        let f: IDXGIFactory2 = unsafe { CreateDXGIFactory1() }.map_err(error)?;
        let mut devices = Vec::new();
        let fast = f.cast::<IDXGIFactory6>().ok();
        for n in 0..32 {
            let item = match &fast {
                Some(f) => unsafe {
                    f.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                        n,
                        DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
                    )
                },
                None => unsafe { f.EnumAdapters1(n) },
            };
            let Ok(gpu) = item else { break };
            let info = unsafe { gpu.GetDesc1() }.map_err(error)?;
            if info.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let name = String::from_utf16_lossy(
                info.Description
                    .split(|&c| c == 0)
                    .next()
                    .unwrap_or_default(),
            );
            devices.push(Self {
                factory: f.clone(),
                gpu,
                name,
                vendor: info.VendorId,
                hwnd,
            });
        }
        if std::env::var_os("OVERDONE_D3D_WARP").is_some() {
            let warp = unsafe { f.cast::<IDXGIFactory4>().map_err(error)?.EnumWarpAdapter() }
                .map_err(error)?;
            return Ok(vec![Self {
                factory: f,
                gpu: warp,
                name: "Microsoft WARP".into(),
                vendor: 0x1414,
                hwnd,
            }]);
        }
        if devices.is_empty() {
            return Err("no DXGI graphics adapters".into());
        }
        Ok(devices)
    }
    pub fn size(&self) -> [u32; 2] {
        let mut rect = Default::default();
        if unsafe { GetClientRect(self.hwnd, &mut rect) }.is_err() {
            return [0; 2];
        }
        [rect.right.max(0) as u32, rect.bottom.max(0) as u32]
    }
    pub fn swap(&self, device: &windows::core::IUnknown) -> Result<IDXGISwapChain1> {
        let [w, h] = self.size();
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: w.max(1),
            Height: h.max(1),
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 3,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Scaling: DXGI_SCALING_STRETCH,
            ..Default::default()
        };
        // SAFETY: hwnd belongs to the render thread, device is either the D3D11
        // device or the direct command queue of this adapter's D3D12 device.
        let swap = unsafe {
            self.factory
                .CreateSwapChainForHwnd(device, self.hwnd, &desc, None, None)
        }
        .map_err(error)?;
        unsafe {
            self.factory
                .MakeWindowAssociation(self.hwnd, DXGI_MWA_NO_ALT_ENTER)
        }
        .map_err(error)?;
        Ok(swap)
    }
}
