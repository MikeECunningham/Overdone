// SPDX-License-Identifier: Apache-2.0
#pragma once

#include <Graphics/vboringcontainer.h>
#include <algorithm>
#include <cstdint>
#include <vector>

// The main depth pass and its color pass can draw the same ordered list.
// Keep only frame-ring offsets for that camera. Each pass still binds its
// own shader, material and vertex layout. Never retain mapped pointers.
struct InstanceUploads {
    struct Block {
        uintptr_t start;
        const void* model;
        int count;
        int streams;  // 5 attributes, 1 translation + UBO, or legacy UBO only
        GLuint buffers[5]{};
        GLintptr offsets[5]{};
        UniformRingBuffer uniform;
        std::vector<unsigned char> check;  // populated only under OGMP_CHECK_CULLING
    };
    uint64_t frame = ~uint64_t(0);
    std::vector<Block> blocks;

    void Begin(size_t groups) {
        blocks.clear();
        frame = FrameRing::Frame();
        blocks.reserve(groups);
    }

    // Programs can omit a group or reflect a smaller batch limit. Match
    // exact ranges in the shared list rather than matching draw numbers.
    const Block* Find(const Block& key) const {
        if (frame != FrameRing::Frame()) return nullptr;
        const auto it = std::lower_bound(blocks.begin(), blocks.end(), key.start,
                                         [](const Block& b, uintptr_t s) { return b.start < s; });
        if (it == blocks.end() || it->start != key.start || it->model != key.model ||
            it->streams != key.streams || it->count != key.count) return nullptr;
        return &*it;
    }
};
