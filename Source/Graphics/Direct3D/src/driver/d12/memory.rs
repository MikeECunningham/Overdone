// SPDX-License-Identifier: Apache-2.0
//! Resource transitions and per-submission storage. A batch may be
//! recycled only after its fence is complete, including during resizing.
use super::*;
pub(super) fn allocate(
    device: &ID3D12Device,
    heap: D3D12_HEAP_TYPE,
    desc: &D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
    clear: Option<&D3D12_CLEAR_VALUE>,
) -> windows::core::Result<ID3D12Resource> {
    let props = D3D12_HEAP_PROPERTIES {
        Type: heap,
        CreationNodeMask: 1,
        VisibleNodeMask: 1,
        ..Default::default()
    };
    let mut result = None;
    unsafe {
        device.CreateCommittedResource(
            &props,
            D3D12_HEAP_FLAG_NONE,
            desc,
            state,
            clear.map(ptr::from_ref),
            &mut result,
        )
    }?;
    result.ok_or_else(|| windows::Win32::Foundation::E_UNEXPECTED.into())
}
pub(super) fn bytes(
    device: &ID3D12Device,
    heap: D3D12_HEAP_TYPE,
    size: u64,
) -> Result<ID3D12Resource> {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let state = match heap {
        D3D12_HEAP_TYPE_UPLOAD => D3D12_RESOURCE_STATE_GENERIC_READ,
        D3D12_HEAP_TYPE_READBACK => D3D12_RESOURCE_STATE_COPY_DEST,
        _ => D3D12_RESOURCE_STATE_COMMON,
    };
    allocate(device, heap, &desc, state, None).map_err(error)
}
pub(super) fn transition(
    list: &ID3D12GraphicsCommandList,
    raw: &ID3D12Resource,
    n: u32,
    old: &mut D3D12_RESOURCE_STATES,
    next: D3D12_RESOURCE_STATES,
) {
    if *old == next {
        return;
    }
    let t = D3D12_RESOURCE_TRANSITION_BARRIER {
        pResource: ManuallyDrop::new(Some(raw.clone())),
        Subresource: n,
        StateBefore: *old,
        StateAfter: next,
    };
    let mut b = D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: ManuallyDrop::new(t),
        },
    };
    // SAFETY: the union contains the transition above. Release its temporary
    // COM reference after the call. The owner retains the resource to fence.
    unsafe {
        list.ResourceBarrier(std::slice::from_ref(&b));
        ManuallyDrop::drop(&mut (*b.Anonymous.Transition).pResource);
    }
    *old = next;
}
pub(super) struct Texture {
    pub raw: ID3D12Resource,
    pub desc: Image,
    pub states: Vec<D3D12_RESOURCE_STATES>,
}
impl Texture {
    pub fn move_to(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        mip: u32,
        layer: u32,
        state: D3D12_RESOURCE_STATES,
    ) {
        let sub = self
            .desc
            .subresource(mip, if self.desc.volume() { 0 } else { layer });
        transition(list, &self.raw, sub, &mut self.states[sub as usize], state)
    }
    pub fn view(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        v: View,
        state: D3D12_RESOURCE_STATES,
    ) {
        for layer in v.layer..v.layer + v.layers {
            for mip in v.mip..v.mip + v.levels {
                self.move_to(list, mip, layer, state)
            }
        }
    }
}
pub(super) struct Buffer {
    pub raw: ID3D12Resource,
    pub size: u32,
    pub state: D3D12_RESOURCE_STATES,
}
impl Buffer {
    pub fn move_to(&mut self, list: &ID3D12GraphicsCommandList, state: D3D12_RESOURCE_STATES) {
        transition(list, &self.raw, 0, &mut self.state, state)
    }
    pub fn address(&self, offset: u32) -> u64 {
        unsafe { self.raw.GetGPUVirtualAddress() + u64::from(offset) }
    }
}

/// Only transient upload heaps stay mapped. Nothing mapped here can
/// escape into gameplay, and the GPU never reads a reused frame page.
struct Page {
    raw: ID3D12Resource,
    ptr: *mut u8,
    len: usize,
    head: usize,
}
impl Page {
    fn new(device: &ID3D12Device, len: usize) -> Result<Self> {
        let raw = bytes(device, D3D12_HEAP_TYPE_UPLOAD, len as u64)?;
        let mut ptr = ptr::null_mut();
        unsafe { raw.Map(0, Some(&D3D12_RANGE::default()), Some(&mut ptr)) }.map_err(error)?;
        if ptr.is_null() {
            return Err("D3D12 upload map is null".into());
        }
        Ok(Self {
            raw,
            ptr: ptr.cast(),
            len,
            head: 0,
        })
    }
    fn take(&mut self, n: usize, alignment: usize) -> Option<Upload<'_>> {
        let start = self.head.next_multiple_of(alignment);
        let end = start.checked_add(n)?;
        if end > self.len {
            return None;
        }
        self.head = end;
        // SAFETY: checked, nonoverlapping portion of this page. The
        // exclusive borrow prevents any concurrent reset or unmap.
        let data = unsafe { std::slice::from_raw_parts_mut(self.ptr.add(start), n) };
        Some(Upload {
            data,
            offset: start as u64,
            raw: &self.raw,
        })
    }
}
impl Drop for Page {
    fn drop(&mut self) {
        unsafe { self.raw.Unmap(0, None) }
    }
}
pub(super) struct Upload<'a> {
    pub data: &'a mut [u8],
    pub offset: u64,
    pub raw: &'a ID3D12Resource,
}
#[derive(Default)]
pub(super) struct Arena {
    pages: Vec<Page>,
    current: usize,
    pub total: usize,
}
impl Arena {
    pub fn stage(
        &mut self,
        device: &ID3D12Device,
        n: usize,
        alignment: usize,
    ) -> Result<Upload<'_>> {
        while let Some(page) = self.pages.get(self.current) {
            if page.head.next_multiple_of(alignment) + n <= page.len {
                break;
            }
            self.current += 1;
        }
        if self.current == self.pages.len() {
            self.pages.push(Page::new(device, n.max(4 * 1024 * 1024))?)
        }
        self.total += n;
        self.pages[self.current]
            .take(n, alignment)
            .ok_or_else(|| "upload allocation failed".into())
    }
    pub fn reset(&mut self) {
        self.pages.retain(|p| p.len <= 8 * 1024 * 1024);
        self.pages.truncate(4);
        for p in &mut self.pages {
            p.head = 0
        }
        self.current = 0;
        self.total = 0;
    }
}
pub(super) struct Location(pub D3D12_TEXTURE_COPY_LOCATION);
impl Location {
    pub fn texture(t: &Texture, r: Region) -> Self {
        let sub = t.desc.subresource(r.mip, r.layer);
        Self(D3D12_TEXTURE_COPY_LOCATION {
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            pResource: ManuallyDrop::new(Some(t.raw.clone())),
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: sub,
            },
        })
    }
    pub fn staging(
        raw: &ID3D12Resource,
        offset: u64,
        format: DXGI_FORMAT,
        r: Region,
        stride: u32,
    ) -> Self {
        let f = D3D12_SUBRESOURCE_FOOTPRINT {
            Format: format,
            Width: r.w,
            Height: r.h,
            Depth: r.d,
            RowPitch: stride,
        };
        Self(D3D12_TEXTURE_COPY_LOCATION {
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            pResource: ManuallyDrop::new(Some(raw.clone())),
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: offset,
                    Footprint: f,
                },
            },
        })
    }
}
impl Drop for Location {
    fn drop(&mut self) {
        // SAFETY: both constructors store one owned resource reference.
        unsafe { ManuallyDrop::drop(&mut self.0.pResource) }
    }
}

pub(super) struct Heap {
    pub raw: ID3D12DescriptorHeap,
    cpu: D3D12_CPU_DESCRIPTOR_HANDLE,
    gpu: D3D12_GPU_DESCRIPTOR_HANDLE,
    increment: u32,
    pub capacity: u32,
    pub next: u32,
}
impl Heap {
    pub fn new(
        device: &ID3D12Device,
        kind: D3D12_DESCRIPTOR_HEAP_TYPE,
        capacity: u32,
        visible: bool,
    ) -> Result<Self> {
        let flags = if visible {
            D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE
        } else {
            D3D12_DESCRIPTOR_HEAP_FLAG_NONE
        };
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: kind,
            NumDescriptors: capacity,
            Flags: flags,
            NodeMask: 0,
        };
        let raw: ID3D12DescriptorHeap =
            unsafe { device.CreateDescriptorHeap(&desc) }.map_err(error)?;
        let cpu = unsafe { raw.GetCPUDescriptorHandleForHeapStart() };
        let gpu = if visible {
            unsafe { raw.GetGPUDescriptorHandleForHeapStart() }
        } else {
            Default::default()
        };
        let increment = unsafe { device.GetDescriptorHandleIncrementSize(kind) };
        Ok(Self {
            raw,
            cpu,
            gpu,
            increment,
            capacity,
            next: 0,
        })
    }
    pub fn cpu(&self, index: u32) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        assert!(index < self.capacity);
        D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: self.cpu.ptr + (self.increment * index) as usize,
        }
    }
    pub fn gpu(&self, index: u32) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        assert!(index < self.capacity);
        D3D12_GPU_DESCRIPTOR_HANDLE {
            ptr: self.gpu.ptr + u64::from(self.increment * index),
        }
    }
}
pub(super) struct Batch {
    pub allocator: ID3D12CommandAllocator,
    pub list: ID3D12GraphicsCommandList,
    pub views: Heap,
    pub samplers: Heap,
    pub groups: HashMap<Vec<Sampler>, u32>,
    pub uploads: Arena,
    pub retired: Vec<ID3D12Resource>,
    pub fence: u64,
}
impl Batch {
    pub fn new(device: &ID3D12Device) -> Result<Self> {
        let allocator: ID3D12CommandAllocator =
            unsafe { device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT) }
                .map_err(error)?;
        let list: ID3D12GraphicsCommandList = unsafe {
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
        }
        .map_err(error)?;
        unsafe { list.Close() }.map_err(error)?;
        let views = Heap::new(device, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 65536, true)?;
        let samplers = Heap::new(device, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, 2048, true)?;
        Ok(Self {
            allocator,
            list,
            views,
            samplers,
            groups: HashMap::new(),
            uploads: Arena::default(),
            retired: Vec::new(),
            fence: 0,
        })
    }
    pub fn reset(&mut self) -> Result {
        self.views.next = 0;
        self.samplers.next = 0;
        self.groups.clear();
        self.uploads.reset();
        self.retired.clear();
        unsafe {
            self.allocator.Reset().map_err(error)?;
            self.list.Reset(&self.allocator, None).map_err(error)?;
        }
        self.bind_heaps();
        Ok(())
    }
    pub fn bind_heaps(&self) {
        unsafe {
            self.list.SetDescriptorHeaps(&[
                Some(self.views.raw.clone()),
                Some(self.samplers.raw.clone()),
            ]);
        }
    }
}
