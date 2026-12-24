// SPDX-License-Identifier: Apache-2.0
//! Direct-queue timestamps for the optional frame profiler. Resolve one
//! contiguous range per submission, then read it only after the existing
//! frame fence completes. No queries or readback resources in regular play.
use super::*;

const PER_LIST: usize = 8192;

struct Reading {
    fence: u64,
    ns: Option<u64>,
}

#[derive(Default)]
struct Page {
    names: Vec<u32>,
    fence: u64,
}

pub(super) struct Timestamps {
    heap: ID3D12QueryHeap,
    readback: ID3D12Resource,
    frequency: u64,
    pages: [Page; IN_FLIGHT],
    values: HashMap<u32, Reading>,
}

impl Timestamps {
    pub fn new(device: &ID3D12Device, frequency: u64) -> Result<Self> {
        if frequency == 0 {
            return Err("Direct queue has no timestamp clock".into());
        }
        let mut heap = None;
        let desc = D3D12_QUERY_HEAP_DESC {
            Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP,
            Count: (PER_LIST * IN_FLIGHT) as u32,
            NodeMask: 0,
        };
        unsafe { device.CreateQueryHeap(&desc, &mut heap) }.map_err(error)?;
        Ok(Self {
            heap: heap.ok_or("no timestamp query heap")?,
            readback: bytes(device, D3D12_HEAP_TYPE_READBACK, u64::from(desc.Count) * 8)?,
            frequency,
            pages: Default::default(),
            values: HashMap::new(),
        })
    }

    pub fn write(&mut self, list: &ID3D12GraphicsCommandList, batch: usize, fence: u64, name: u32) {
        let page = &mut self.pages[batch];
        if page.names.len() == PER_LIST {
            // Ignore excess samples without stalling or splitting the frame.
            self.values.insert(name, Reading { fence, ns: Some(0) });
            return;
        }
        let slot = batch * PER_LIST + page.names.len();
        unsafe { list.EndQuery(&self.heap, D3D12_QUERY_TYPE_TIMESTAMP, slot as u32) };
        page.fence = fence;
        page.names.push(name);
        self.values.insert(name, Reading { fence, ns: None });
    }

    pub fn resolve(&self, list: &ID3D12GraphicsCommandList, batch: usize) {
        let count = self.pages[batch].names.len();
        if count != 0 {
            let start = batch * PER_LIST;
            // Each EndQuery in this range is earlier on this same command list.
            unsafe {
                list.ResolveQueryData(
                    &self.heap,
                    D3D12_QUERY_TYPE_TIMESTAMP,
                    start as u32,
                    count as u32,
                    &self.readback,
                    (start * 8) as u64,
                );
            }
        }
    }

    pub fn collect(&mut self, done: u64) -> Result {
        for (index, page) in self.pages.iter_mut().enumerate() {
            if page.names.is_empty() || page.fence > done {
                continue;
            }
            let start = index * PER_LIST;
            let range = D3D12_RANGE {
                Begin: start * 8,
                End: (start + page.names.len()) * 8,
            };
            let mut data = ptr::null_mut();
            // A completed page is not recorded into again until collected.
            // Map returns the resource base, regardless of the requested range.
            unsafe { self.readback.Map(0, Some(&range), Some(&mut data)) }.map_err(error)?;
            if data.is_null() {
                return Err("empty timestamp result mapping".into());
            }
            for (i, name) in page.names.drain(..).enumerate() {
                // A busy frame may have been skipped by the profiler. Avoid
                // overwriting a newer recording that reused its query name.
                if let Some(value) = self.values.get_mut(&name).filter(|v| v.fence == page.fence) {
                    let ticks = unsafe { data.cast::<u64>().add(start + i).read() };
                    value.ns = Some(
                        (u128::from(ticks) * 1_000_000_000 / u128::from(self.frequency)) as u64,
                    );
                }
            }
            unsafe { self.readback.Unmap(0, Some(&D3D12_RANGE::default())) };
        }
        Ok(())
    }

    pub fn delete(&mut self, name: u32) -> bool {
        self.values.remove(&name).is_some()
    }

    pub fn poll(&mut self, name: u32, done: u64) -> Result<Option<Option<u64>>> {
        let Some(value) = self.values.get(&name) else {
            return Ok(None); // occlusion query
        };
        if value.fence > done {
            return Ok(Some(None));
        }
        if value.ns.is_none() {
            self.collect(done)?;
        }
        Ok(Some(self.values[&name].ns))
    }
}
