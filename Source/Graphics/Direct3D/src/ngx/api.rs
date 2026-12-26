//! Public NGX Vulkan C interface for x86-64 Linux and Windows.
//! Only the image-view variant is used. No SDK helpers or C++ object layouts.
// SPDX-License-Identifier: Apache-2.0
#![allow(non_snake_case, dead_code)]
use ash::vk;
use std::ffi::{c_char, c_void};

// NGX uses wchar_t even for Vulkan data and search directories.
#[cfg(windows)]
pub type Wide = u16;
#[cfg(not(windows))]
pub type Wide = u32;

#[allow(non_upper_case_globals)]
pub(crate) mod key {
    include!(concat!(env!("OUT_DIR"), "/ngx_keys.rs"));
}

pub const UPSCALE: u32 = 1;
pub const RECONSTRUCT: u32 = 13;
pub(crate) use super::super::{ENGINE, PROJECT};
pub const CUSTOM: u32 = 0;
pub const IDENTIFIER_PROJECT: u32 = 1;
pub const HDR: u32 = 1;
pub const LOW_RES_MOTION: u32 = 1 << 1;
pub const REVERSED_Z: u32 = 1 << 3;
pub const AUTO_EXPOSURE: u32 = 1 << 6;

#[repr(C)]
pub struct Common {
    pub directories: *const *const Wide,
    pub count: u32,
    pub reserved: *mut c_void,
    pub log: Option<extern "C" fn(*const c_char, u32, u32)>,
    pub level: u32,
    pub exclusive: bool,
}

#[repr(C)]
pub struct Discovery {
    pub version: u32,
    pub feature: u32,
    pub id_type: u32,
    pub project: *const c_char,
    pub engine: u32,
    pub engine_version: *const c_char,
    pub data: *const Wide,
    pub common: *const Common,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Image {
    pub view: vk::ImageView,
    pub image: vk::Image,
    pub range: vk::ImageSubresourceRange,
    pub format: vk::Format,
    pub width: u32,
    pub height: u32,
    pub kind: u32,
    pub writable: bool,
}

const _: () = {
    assert!(size_of::<Common>() == 40);
    assert!(size_of::<Discovery>() == 56);
    assert!(size_of::<Image>() == 56);
};

pub type Raw = *mut c_void;
pub fn check(result: u32, what: &str) -> Result<(), String> {
    if result & 0xfff0_0000 == 0xbad0_0000 {
        Err(format!("{what} returned {result:#x}"))
    } else {
        Ok(())
    }
}

unsafe extern "C" {
    pub fn NVSDK_NGX_VULKAN_Init_with_ProjectID(
        id: *const c_char,
        engine: u32,
        version: *const c_char,
        data: *const Wide,
        instance: vk::Instance,
        physical: vk::PhysicalDevice,
        device: vk::Device,
        get_instance: vk::PFN_vkGetInstanceProcAddr,
        get_device: vk::PFN_vkGetDeviceProcAddr,
        common: *const Common,
        api: u32,
    ) -> u32;
    pub fn NVSDK_NGX_VULKAN_Shutdown1(device: vk::Device) -> u32;
    pub fn NVSDK_NGX_VULKAN_GetCapabilityParameters(params: *mut Raw) -> u32;
    pub fn NVSDK_NGX_VULKAN_AllocateParameters(params: *mut Raw) -> u32;
    pub fn NVSDK_NGX_VULKAN_DestroyParameters(params: Raw) -> u32;
    pub fn NVSDK_NGX_VULKAN_CreateFeature1(
        device: vk::Device,
        commands: vk::CommandBuffer,
        id: u32,
        params: Raw,
        handle: *mut Raw,
    ) -> u32;
    pub fn NVSDK_NGX_VULKAN_ReleaseFeature(feature: Raw) -> u32;
    pub fn NVSDK_NGX_VULKAN_EvaluateFeature(
        commands: vk::CommandBuffer,
        feature: Raw,
        params: Raw,
        progress: Option<unsafe extern "C" fn(f32, *mut bool)>,
    ) -> u32;
    pub fn NVSDK_NGX_VULKAN_GetFeatureInstanceExtensionRequirements(
        info: *const Discovery,
        count: *mut u32,
        names: *mut *mut vk::ExtensionProperties,
    ) -> u32;
    pub fn NVSDK_NGX_VULKAN_GetFeatureDeviceExtensionRequirements(
        instance: vk::Instance,
        physical: vk::PhysicalDevice,
        info: *const Discovery,
        count: *mut u32,
        names: *mut *mut vk::ExtensionProperties,
    ) -> u32;
    pub fn NVSDK_NGX_Parameter_GetI(params: Raw, key: *const c_char, value: *mut i32) -> u32;
    pub fn NVSDK_NGX_Parameter_SetI(params: Raw, key: *const c_char, value: i32);
    pub fn NVSDK_NGX_Parameter_SetUI(params: Raw, key: *const c_char, value: u32);
    pub fn NVSDK_NGX_Parameter_SetF(params: Raw, key: *const c_char, value: f32);
    pub fn NVSDK_NGX_Parameter_SetVoidPointer(params: Raw, key: *const c_char, value: Raw);
}
