// SPDX-License-Identifier: Apache-2.0
//! NGX has matching C signatures for both Direct3D versions. The driver
//! supplies the matching borrowed COM pointers for the duration of a call.
use super::*;
use std::ffi::c_char;

type Init = unsafe extern "C" fn(
    *const c_char,
    u32,
    *const c_char,
    *const Wide,
    Raw,
    *const Common,
    u32,
) -> u32;
type Evaluate =
    unsafe extern "C" fn(Raw, Raw, Raw, Option<unsafe extern "C" fn(f32, *mut bool)>) -> u32;
pub(in super::super) struct Functions {
    pub init: Init,
    pub shutdown: unsafe extern "C" fn(Raw) -> u32,
    pub caps: unsafe extern "C" fn(*mut Raw) -> u32,
    pub alloc: unsafe extern "C" fn(*mut Raw) -> u32,
    pub destroy: unsafe extern "C" fn(Raw) -> u32,
    pub create: unsafe extern "C" fn(Raw, u32, Raw, *mut Raw) -> u32,
    pub release: unsafe extern "C" fn(Raw) -> u32,
    pub evaluate: Evaluate,
    pub set_resource: unsafe extern "C" fn(Raw, *const c_char, Raw),
}

macro_rules! interface {
    ($module:ident, $api:literal, $param:literal) => {
        mod $module {
            use super::*;
            unsafe extern "C" {
                #[link_name=concat!("NVSDK_NGX_", $api, "_Init_with_ProjectID")]
                fn init(
                    id: *const c_char,
                    engine: u32,
                    version: *const c_char,
                    data: *const Wide,
                    device: Raw,
                    info: *const Common,
                    api: u32,
                ) -> u32;
                #[link_name=concat!("NVSDK_NGX_", $api, "_Shutdown1")]
                fn shutdown(device: Raw) -> u32;
                #[link_name=concat!("NVSDK_NGX_", $api,"_GetCapabilityParameters")]
                fn caps(p: *mut Raw) -> u32;
                #[link_name=concat!("NVSDK_NGX_", $api,"_AllocateParameters")]
                fn alloc(p: *mut Raw) -> u32;
                #[link_name=concat!("NVSDK_NGX_", $api,"_DestroyParameters")]
                fn destroy(p: Raw) -> u32;
                #[link_name=concat!("NVSDK_NGX_", $api,"_CreateFeature")]
                fn create(cmd: Raw, id: u32, p: Raw, out: *mut Raw) -> u32;
                #[link_name=concat!("NVSDK_NGX_", $api,"_ReleaseFeature")]
                fn release(feature: Raw) -> u32;
                #[link_name=concat!("NVSDK_NGX_", $api,"_EvaluateFeature_C")]
                fn evaluate(
                    cmd: Raw,
                    feature: Raw,
                    p: Raw,
                    progress: Option<unsafe extern "C" fn(f32, *mut bool)>,
                ) -> u32;
                #[link_name=concat!("NVSDK_NGX_Parameter_Set",$param,"Resource")]
                fn set_resource(p: Raw, k: *const c_char, resource: Raw);
            }
            pub(super) static API: Functions = Functions {
                init,
                shutdown,
                caps,
                alloc,
                destroy,
                create,
                release,
                evaluate,
                set_resource,
            };
        }
    };
}
interface!(d11, "D3D11", "D3d11");
interface!(d12, "D3D12", "D3d12");

#[derive(Clone, Copy)]
pub(in super::super) struct Direct {
    pub device: Raw,
    pub api: &'static Functions,
}
impl Direct {
    pub fn new(device: Raw, dx12: bool) -> Self {
        Self {
            device,
            api: if dx12 { &d12::API } else { &d11::API },
        }
    }
}
