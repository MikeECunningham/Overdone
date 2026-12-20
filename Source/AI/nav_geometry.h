// SPDX-License-Identifier: Apache-2.0
#pragma once

#include <algorithm>
#include <array>
#include <cmath>
#include <limits>
#include <unordered_map>
#include <vector>

namespace NavGeometry {

struct PositionHash {
    size_t operator()(const std::array<float, 3>& point) const {
        size_t h = 0;
        for (float v : point)
            h ^= std::hash<float>()(v) + 0x9e3779b9u + (h << 6) + (h >> 2);
        return h;
    }
};

// A single model may appear hundreds of times, so weld in model space.
// Walk in index order, never table order. Unreferenced vertices cannot
// become representatives and duplicate coordinates keep the lowest index.
inline std::vector<unsigned> Weld(const std::vector<float>& vertices,
                                  const std::vector<unsigned>& faces) {
    if (faces.empty() || faces.size() % 3 || vertices.size() % 3) return {};
    constexpr unsigned unused = std::numeric_limits<unsigned>::max();
    std::vector<unsigned> used(vertices.size() / 3, unused);
    for (unsigned i : faces) {
        if (i >= used.size()) return {};
        used[i] = i;
    }
    std::unordered_map<std::array<float, 3>, unsigned, PositionHash> first;
    first.reserve(std::min(used.size(), faces.size()));
    for (size_t i = 0; i < used.size(); ++i) {
        const auto* p = &vertices[i * 3];
        if (!std::isfinite(p[0]) || !std::isfinite(p[1]) || !std::isfinite(p[2])) return {};
        if (used[i] == unused) continue;
        const std::array<float, 3> xyz = {{p[0], p[1], p[2]}};
        used[i] = first.emplace(xyz, used[i]).first->second;
    }
    std::vector<unsigned> indices;
    indices.reserve(faces.size());
    for (unsigned i : faces) indices.push_back(used[i]);
    return indices;
}
}  // namespace NavGeometry
