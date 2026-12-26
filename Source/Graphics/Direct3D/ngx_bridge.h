// SPDX-License-Identifier: Apache-2.0
#pragma once
#include <stdint.h>

// src/bridge.rs and src/ngx/mod.rs. The first three names refer to input
// color, depth and motion. The last names the full-resolution output.
// Call on the render thread with the same current context until shutdown.
struct InteropFrame {
    uint32_t textures[4], render[2], display[2];
    float jitter[2], motion[2];
    int32_t quality;
    uint32_t preset, reset;
    float frame_ms;
};
static_assert(sizeof(InteropFrame) == 64, "DLSS frame ABI");
extern "C" bool og_ngx_available(bool direct, const char* base, bool debug, const void* (*resolve)(const char*));
extern "C" bool og_ngx_draw(const InteropFrame* frame);
extern "C" void og_ngx_shutdown();
