// SPDX-License-Identifier: Apache-2.0
// Submission counts after frustum culling and device batch limits. Set
// OGMP_TRACE_BATCHES=N to sample one frame in N across all local views.
#pragma once

#include <cstdint>

namespace MeshBatches {
enum Pass { Opaque,
            Alpha,
            Depth,
            Detail,
            DetailDepth,
            Body,
            Fur,
            Item,
            Count };
struct Counts {
    uint64_t groups = 0, draws = 0, instances = 0, singles = 0, largest = 0, indices = 0;
};
extern thread_local bool active;
extern thread_local uint64_t reused, packed;
extern thread_local Counts counts[Count];
void BeginFrame();

inline void Submit(Pass pass, bool first, uint64_t n, uint64_t indices) {
    if (!active || !n) return;
    auto& c = counts[pass];
    c.groups += first;
    ++c.draws;
    c.instances += n;
    c.singles += (n == 1);
    if (n > c.largest) c.largest = n;
    c.indices += indices * n;
}
}  // namespace MeshBatches
