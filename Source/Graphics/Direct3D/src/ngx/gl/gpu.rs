// SPDX-License-Identifier: Apache-2.0
//! A compute queue on the OpenGL device. No swapchain or presentation surface.
use super::super::{
    api::UPSCALE,
    discovery::{extensions, Environment},
};
use super::{functions::Gl, vk_ok, Result};
use ash::{khr, vk};
use std::{ffi::CStr, rc::Rc};

#[cfg(windows)]
pub const MEMORY: vk::ExternalMemoryHandleTypeFlags =
    vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32;
#[cfg(not(windows))]
pub const MEMORY: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;
#[cfg(windows)]
pub const SEMAPHORE: vk::ExternalSemaphoreHandleTypeFlags =
    vk::ExternalSemaphoreHandleTypeFlags::OPAQUE_WIN32;
#[cfg(not(windows))]
pub const SEMAPHORE: vk::ExternalSemaphoreHandleTypeFlags =
    vk::ExternalSemaphoreHandleTypeFlags::OPAQUE_FD;

struct Instance {
    entry: ash::Entry,
    raw: ash::Instance,
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            self.raw.destroy_instance(None);
        }
    }
}

pub struct Gpu {
    parent: Instance,
    pub gl: Gl,
    pub device: ash::Device,
    pub physical: vk::PhysicalDevice,
    pub queue: vk::Queue,
    pub family: u32,
    pub memory: vk::PhysicalDeviceMemoryProperties,
}
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_device(None);
        }
    }
}
impl Gpu {
    pub fn instance(&self) -> &ash::Instance {
        &self.parent.raw
    }
    pub fn entry(&self) -> &ash::Entry {
        &self.parent.entry
    }

    pub fn open(gl: Gl, env: &Environment) -> Result<Rc<Gpu>> {
        let ids = gl.adapters()?;
        let entry = unsafe { ash::Entry::load() }.map_err(|e| format!("Vulkan loader: {e}"))?;
        let available = vk_ok(unsafe { entry.enumerate_instance_extension_properties(None) })?;
        let extra = unsafe { extensions(env, &[UPSCALE], None, &available) };
        let names: Vec<_> = extra.iter().map(|s| s.as_ptr()).collect();
        let app = vk::ApplicationInfo::default()
            .application_name(c"OpenGL temporal resolve")
            .api_version(vk::API_VERSION_1_2);
        let info = vk::InstanceCreateInfo::default()
            .application_info(&app)
            .enabled_extension_names(&names);
        let raw = vk_ok(unsafe { entry.create_instance(&info, None) })?;
        let parent = Instance { raw, entry };
        let instance = &parent.raw;
        let devices = vk_ok(unsafe { instance.enumerate_physical_devices() })?;
        let physical = devices
            .into_iter()
            .find(|&d| {
                let mut device_id = vk::PhysicalDeviceIDProperties::default();
                let mut properties =
                    vk::PhysicalDeviceProperties2::default().push_next(&mut device_id);
                unsafe {
                    instance.get_physical_device_properties2(d, &mut properties);
                }
                properties.properties.vendor_id == 0x10de
                    && properties.properties.api_version >= vk::API_VERSION_1_2
                    && ids.contains(&device_id.device_uuid)
            })
            .ok_or("No NVIDIA Vulkan device matching this OpenGL context")?;
        let families = unsafe { instance.get_physical_device_queue_family_properties(physical) };
        let family = families
            .iter()
            .position(|family| {
                family.queue_count > 0
                    && family
                        .queue_flags
                        .contains(vk::QueueFlags::COMPUTE | vk::QueueFlags::GRAPHICS)
            })
            .ok_or("No graphics/compute queue for DLSS")? as u32;
        let available = vk_ok(unsafe { instance.enumerate_device_extension_properties(physical) })?;
        let mut extra = unsafe {
            extensions(
                env,
                &[UPSCALE],
                Some((instance.handle(), physical)),
                &available,
            )
        };
        #[cfg(windows)]
        let required = [
            khr::external_memory_win32::NAME,
            khr::external_semaphore_win32::NAME,
        ];
        #[cfg(not(windows))]
        let required = [
            khr::external_memory_fd::NAME,
            khr::external_semaphore_fd::NAME,
        ];
        for extension in required {
            if !available
                .iter()
                .any(|e| e.extension_name_as_c_str() == Ok(extension))
            {
                return Err(format!("Missing interop extension {extension:?}"));
            }
            if !extra.iter().any(|e| e.as_c_str() == extension) {
                extra.push(CStr::to_owned(extension));
            }
        }
        let mut sem = vk::ExternalSemaphoreProperties::default();
        let info = vk::PhysicalDeviceExternalSemaphoreInfo::default().handle_type(SEMAPHORE);
        unsafe {
            instance.get_physical_device_external_semaphore_properties(physical, &info, &mut sem);
        }
        if !sem
            .external_semaphore_features
            .contains(vk::ExternalSemaphoreFeatureFlags::EXPORTABLE)
        {
            return Err("External semaphores unavailable".into());
        }
        let names: Vec<_> = extra.iter().map(|n| n.as_ptr()).collect();
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.])];
        let features = unsafe { instance.get_physical_device_features(physical) };
        let device_info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_features(&features)
            .enabled_extension_names(&names);
        let device = vk_ok(unsafe { instance.create_device(physical, &device_info, None) })?;
        let memory = unsafe { instance.get_physical_device_memory_properties(physical) };
        let queue = unsafe { device.get_device_queue(family, 0) };
        Ok(Rc::new(Self {
            parent,
            gl,
            physical,
            device,
            memory,
            queue,
            family,
        }))
    }

    /// Only used for a new render size, backend switch or teardown. Normal
    /// frames pass GPU ownership with shared binary semaphores.
    pub fn retire(&self) -> Result<()> {
        self.gl.finish();
        vk_ok(unsafe { self.device.device_wait_idle() })
    }

    pub fn import_texture(
        &self,
        memory: vk::DeviceMemory,
        size: u64,
        format: u32,
        extent: [u32; 2],
    ) -> Result<u32> {
        #[cfg(not(windows))]
        {
            use khr::external_memory_fd::Device;
            let info = vk::MemoryGetFdInfoKHR::default()
                .memory(memory)
                .handle_type(MEMORY);
            let fd =
                vk_ok(unsafe { Device::new(self.instance(), &self.device).get_memory_fd(&info) })?;
            use std::os::fd::{FromRawFd, OwnedFd};
            // SAFETY: successful Vulkan export hands us a new descriptor.
            self.gl
                .texture(format, extent, size, unsafe { OwnedFd::from_raw_fd(fd) })
        }
        #[cfg(windows)]
        {
            use khr::external_memory_win32::Device;
            use std::os::windows::io::{FromRawHandle, OwnedHandle};
            let info = vk::MemoryGetWin32HandleInfoKHR::default()
                .memory(memory)
                .handle_type(MEMORY);
            let handle = vk_ok(unsafe {
                Device::new(self.instance(), &self.device).get_memory_win32_handle(&info)
            })?;
            // GL doesn't take ownership of an NT handle.
            let owned = unsafe { OwnedHandle::from_raw_handle(handle as _) };
            self.gl.texture(format, extent, size, owned)
        }
    }
    pub fn import_semaphore(&self, semaphore: vk::Semaphore) -> Result<u32> {
        #[cfg(not(windows))]
        {
            use khr::external_semaphore_fd::Device;
            let info = vk::SemaphoreGetFdInfoKHR::default()
                .semaphore(semaphore)
                .handle_type(SEMAPHORE);
            let fd = vk_ok(unsafe {
                Device::new(self.instance(), &self.device).get_semaphore_fd(&info)
            })?;
            use std::os::fd::{FromRawFd, OwnedFd};
            // SAFETY: successful Vulkan export hands us a new descriptor.
            self.gl.semaphore(unsafe { OwnedFd::from_raw_fd(fd) })
        }
        #[cfg(windows)]
        {
            use khr::external_semaphore_win32::Device;
            use std::os::windows::io::{FromRawHandle, OwnedHandle};
            let info = vk::SemaphoreGetWin32HandleInfoKHR::default()
                .semaphore(semaphore)
                .handle_type(SEMAPHORE);
            let handle = vk_ok(unsafe {
                Device::new(self.instance(), &self.device).get_semaphore_win32_handle(&info)
            })?;
            let owned = unsafe { OwnedHandle::from_raw_handle(handle as _) };
            self.gl.semaphore(owned)
        }
    }
}
