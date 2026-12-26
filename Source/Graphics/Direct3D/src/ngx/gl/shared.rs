// SPDX-License-Identifier: Apache-2.0
//! Each image has one dedicated, exportable GPU allocation. Both APIs
//! describe the same subresource. There is no host staging or CPU readback.
use super::{
    api::Image,
    functions as gl,
    gpu::{Gpu, MEMORY, SEMAPHORE},
    vk_ok, Result,
};
use ash::vk;
use std::rc::Rc;

pub struct SharedImage {
    gpu: Rc<Gpu>,
    memory: vk::DeviceMemory,
    pub descriptor: Image,
    pub texture: u32,
}
impl Drop for SharedImage {
    fn drop(&mut self) {
        let device = &self.gpu.device;
        self.gpu.gl.destroy_texture(self.texture);
        unsafe {
            device.destroy_image_view(self.descriptor.view, None);
            device.destroy_image(self.descriptor.image, None);
            device.free_memory(self.memory, None);
        }
    }
}
impl SharedImage {
    pub fn allocate(
        gpu: &Rc<Gpu>,
        gl_format: u32,
        [width, height]: [u32; 2],
        writable: bool,
    ) -> Result<Self> {
        let format = match gl_format {
            gl::RGBA16F => vk::Format::R16G16B16A16_SFLOAT,
            gl::RG16F => vk::Format::R16G16_SFLOAT,
            gl::RGBA8 => vk::Format::R8G8B8A8_UNORM,
            gl::D32F => vk::Format::D32_SFLOAT,
            _ => return Err("No matching shareable Vulkan format".into()),
        };
        let mut usage = vk::ImageUsageFlags::SAMPLED
            | vk::ImageUsageFlags::TRANSFER_SRC
            | vk::ImageUsageFlags::TRANSFER_DST;
        if writable {
            usage |= vk::ImageUsageFlags::STORAGE;
        }
        let mut external = vk::PhysicalDeviceExternalImageFormatInfo::default().handle_type(MEMORY);
        let query = vk::PhysicalDeviceImageFormatInfo2::default()
            .ty(vk::ImageType::TYPE_2D)
            .format(format)
            .usage(usage)
            .tiling(vk::ImageTiling::OPTIMAL)
            .push_next(&mut external);
        let mut supported = vk::ExternalImageFormatProperties::default();
        let mut info = vk::ImageFormatProperties2::default().push_next(&mut supported);
        vk_ok(unsafe {
            gpu.instance().get_physical_device_image_format_properties2(
                gpu.physical,
                &query,
                &mut info,
            )
        })?;
        if !supported
            .external_memory_properties
            .external_memory_features
            .contains(vk::ExternalMemoryFeatureFlags::EXPORTABLE)
        {
            return Err(format!("GPU cannot export image format {gl_format:#x}"));
        }

        let mut export = vk::ExternalMemoryImageCreateInfo::default().handle_types(MEMORY);
        let desc = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .push_next(&mut export);
        let device = &gpu.device;
        let image = vk_ok(unsafe { device.create_image(&desc, None) })?;
        let aspect = if gl_format == gl::D32F {
            vk::ImageAspectFlags::DEPTH
        } else {
            vk::ImageAspectFlags::COLOR
        };
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(aspect)
            .level_count(1)
            .layer_count(1);
        let mut item = Self {
            gpu: gpu.clone(),
            memory: vk::DeviceMemory::null(),
            texture: 0,
            descriptor: Image {
                image,
                view: vk::ImageView::null(),
                format,
                width,
                height,
                range,
                writable,
                kind: 0,
            },
        };
        let req = unsafe { device.get_image_memory_requirements(image) };
        let index = (0..gpu.memory.memory_type_count)
            .find(|i| {
                req.memory_type_bits & (1u32 << i) != 0
                    && gpu.memory.memory_types[*i as usize]
                        .property_flags
                        .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
            })
            .ok_or("Missing device-local external memory type")?;
        let mut handle = vk::ExportMemoryAllocateInfo::default().handle_types(MEMORY);
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let alloc = vk::MemoryAllocateInfo::default()
            .allocation_size(req.size)
            .memory_type_index(index)
            .push_next(&mut handle)
            .push_next(&mut dedicated);
        item.memory = vk_ok(unsafe { device.allocate_memory(&alloc, None) })?;
        vk_ok(unsafe { device.bind_image_memory(image, item.memory, 0) })?;
        let view = vk::ImageViewCreateInfo::default()
            .image(image)
            .format(format)
            .view_type(vk::ImageViewType::TYPE_2D)
            .subresource_range(range);
        item.descriptor.view = vk_ok(unsafe { device.create_image_view(&view, None) })?;
        item.texture = gpu.import_texture(item.memory, req.size, gl_format, [width, height])?;
        Ok(item)
    }

    pub fn barrier(&self, transfer: Transfer) -> vk::ImageMemoryBarrier<'static> {
        use vk::{AccessFlags as Access, ImageLayout as Layout};
        let layout = if self.descriptor.writable {
            Layout::GENERAL
        } else {
            Layout::SHADER_READ_ONLY_OPTIMAL
        };
        let access = if self.descriptor.writable {
            Access::SHADER_WRITE | Access::SHADER_READ
        } else {
            Access::SHADER_READ
        };
        let barrier = vk::ImageMemoryBarrier::default()
            .image(self.descriptor.image)
            .subresource_range(self.descriptor.range);
        match transfer {
            Transfer::Acquire => barrier
                .src_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL)
                .dst_queue_family_index(self.gpu.family)
                .old_layout(Layout::GENERAL)
                .new_layout(layout)
                .dst_access_mask(access),
            Transfer::Initial | Transfer::Release => {
                let first = matches!(transfer, Transfer::Initial);
                barrier
                    .src_queue_family_index(self.gpu.family)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL)
                    .old_layout(if first { Layout::UNDEFINED } else { layout })
                    .new_layout(Layout::GENERAL)
                    .src_access_mask(if first { Access::empty() } else { access })
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum Transfer {
    Initial,
    Acquire,
    Release,
}

pub struct Semaphore {
    gpu: Rc<Gpu>,
    pub gl: u32,
    pub vk: vk::Semaphore,
}
impl Semaphore {
    pub fn new(gpu: &Rc<Gpu>) -> Result<Self> {
        let mut external = vk::ExportSemaphoreCreateInfo::default().handle_types(SEMAPHORE);
        let info = vk::SemaphoreCreateInfo::default().push_next(&mut external);
        let vk = vk_ok(unsafe { gpu.device.create_semaphore(&info, None) })?;
        let mut item = Self {
            gpu: gpu.clone(),
            gl: 0,
            vk,
        };
        item.gl = gpu.import_semaphore(vk)?;
        Ok(item)
    }
}
impl Drop for Semaphore {
    fn drop(&mut self) {
        self.gpu.gl.destroy_semaphore(self.gl);
        unsafe {
            self.gpu.device.destroy_semaphore(self.vk, None);
        }
    }
}
