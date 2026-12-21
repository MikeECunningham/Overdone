#pragma once

#include <cstddef>
#include <cstdint>

namespace HeightmapSamples {
// Older maps sometimes store a single elevation in RGB, RGB+A or gray+A.
// Preserve full precision and ignore alpha. A colored map has no unambiguous
// height, so don't silently convert its luminance into collision geometry.
inline bool CompactGray(uint16_t* samples, size_t pixels, int channels) {
    if (channels < 1 || channels > 4) {
        return false;
    }
    if (channels == 1) {
        return true;
    }
    for (size_t i = 0; i < pixels; ++i) {
        const auto* pixel = samples + i * channels;
        if (channels >= 3 && (pixel[0] != pixel[1] || pixel[0] != pixel[2])) {
            return false;
        }
        samples[i] = pixel[0];
    }
    return true;
}
}  // namespace HeightmapSamples
