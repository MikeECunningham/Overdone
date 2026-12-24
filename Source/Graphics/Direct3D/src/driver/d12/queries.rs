// SPDX-License-Identifier: Apache-2.0
//! Sample counts for actors and lens flares. A logical query may span
//! command lists. Each list owns its hardware slots until its queue fence.
use super::*;
use std::collections::VecDeque;
const COUNT: u32 = 4096;

struct Part {
    name: u32,
    generation: u64,
    slot: u32,
    fence: u64,
}
struct Value {
    generation: u64,
    samples: u64,
    pending: u32,
}

pub(super) struct Queries {
    heap: ID3D12QueryHeap,
    results: ID3D12Resource,
    free: VecDeque<u32>,
    live: HashMap<u32, Value>,
    next: u64,
    recording: Option<Part>,
    pending: VecDeque<Part>,
}
impl Queries {
    pub fn new(device: &ID3D12Device) -> Result<Self> {
        let mut heap = None;
        let desc = D3D12_QUERY_HEAP_DESC {
            Type: D3D12_QUERY_HEAP_TYPE_OCCLUSION,
            Count: COUNT,
            NodeMask: 0,
        };
        unsafe { device.CreateQueryHeap(&desc, &mut heap) }.map_err(error)?;
        Ok(Self {
            heap: heap.ok_or("no occlusion query heap")?,
            results: bytes(device, D3D12_HEAP_TYPE_READBACK, u64::from(COUNT) * 8)?,
            free: (0..COUNT).collect(),
            live: HashMap::new(),
            next: 0,
            recording: None,
            pending: VecDeque::new(),
        })
    }
    fn collect(&mut self, done: u64) -> Result {
        if self.pending.front().is_none_or(|p| p.fence > done) {
            return Ok(());
        }
        let mut data = ptr::null_mut();
        // Each slot is an aligned u64. Read only the completed prefix of
        // queue submissions, leaving later slots in use by the GPU.
        unsafe { self.results.Map(0, None, Some(&mut data)) }.map_err(error)?;
        if data.is_null() {
            return Err("empty occlusion result mapping".into());
        }
        while let Some(part) = self.pending.pop_front_if(|p| p.fence <= done) {
            if let Some(value) = self
                .live
                .get_mut(&part.name)
                .filter(|v| v.generation == part.generation)
            {
                let samples = unsafe { data.cast::<u64>().add(part.slot as usize).read() };
                value.samples = value.samples.saturating_add(samples);
                value.pending -= 1;
            }
            self.free.push_back(part.slot);
        }
        unsafe { self.results.Unmap(0, Some(&D3D12_RANGE::default())) }
        Ok(())
    }
    pub fn resume(&mut self, list: &ID3D12GraphicsCommandList, name: u32) {
        let Some(value) = self.live.get_mut(&name) else {
            return;
        };
        let Some(slot) = self.free.pop_front() else {
            // Conservatively show the actor if this frame exhausted the heap.
            value.samples = VISIBLE;
            return;
        };
        unsafe { list.BeginQuery(&self.heap, D3D12_QUERY_TYPE_OCCLUSION, slot) }
        self.recording = Some(Part {
            name,
            generation: value.generation,
            slot,
            fence: 0,
        });
        value.pending += 1;
    }
    fn end(&mut self, list: &ID3D12GraphicsCommandList, fence: u64) -> Option<u32> {
        let mut part = self.recording.take()?;
        unsafe { list.EndQuery(&self.heap, D3D12_QUERY_TYPE_OCCLUSION, part.slot) };
        let name = part.name;
        part.fence = fence;
        self.pending.push_back(part);
        Some(name)
    }

    // A resolve immediately after each character can drain the depth pass
    // between draws. Resolve just before Close, grouping adjacent slots.
    pub fn finish(&mut self, list: &ID3D12GraphicsCommandList, fence: u64) -> Option<u32> {
        let resume = self.end(list, fence);
        let mut slots = self
            .pending
            .iter()
            .rev()
            .take_while(|p| p.fence == fence)
            .map(|p| p.slot)
            .peekable();
        while let Some(last) = slots.next() {
            let mut first = last;
            while slots.next_if(|slot| *slot + 1 == first).is_some() {
                first -= 1;
            }
            unsafe {
                list.ResolveQueryData(
                    &self.heap,
                    D3D12_QUERY_TYPE_OCCLUSION,
                    first,
                    last - first + 1,
                    &self.results,
                    u64::from(first) * 8,
                );
            }
        }
        resume
    }
    pub fn command(
        &mut self,
        op: Query,
        list: &ID3D12GraphicsCommandList,
        fence: u64,
        done: u64,
    ) -> Result<Option<u64>> {
        if done == u64::MAX {
            return Err("occlusion query device removed".into());
        }
        self.collect(done)?;
        match op {
            Query::Begin(name) => {
                self.end(list, fence);
                self.next = self.next.wrapping_add(1);
                self.live.insert(
                    name,
                    Value {
                        generation: self.next,
                        samples: 0,
                        pending: 0,
                    },
                );
                self.resume(list, name);
            }
            Query::End => {
                self.end(list, fence);
            }
            Query::Delete(name) => {
                if self.recording.as_ref().is_some_and(|p| p.name == name) {
                    self.end(list, fence);
                }
                self.live.remove(&name);
            }
            Query::Poll(name) => {
                let Some(v) = self.live.get(&name) else {
                    return Ok(Some(VISIBLE));
                };
                return Ok((v.pending == 0).then_some(v.samples));
            }
        }
        Ok(None)
    }
}
