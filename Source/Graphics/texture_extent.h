#pragma once

#include <algorithm>

// A placeholder normal map may have one texel or just one stored mip.
// Texture quality must leave a real base level on both axes.
inline int ReducedTextureExtent(int size, int quality_drop, unsigned int levels) {
    const int last = int(std::min(levels, 31u)) - 1;
    const int drop = std::max(0, std::min(quality_drop, last));
    return std::max(1, size >> drop);
}
