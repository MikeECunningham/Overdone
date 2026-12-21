// SPDX-License-Identifier: Apache-2.0
// Select the device before creating the window. Vulkan and Direct3D
// consume the same engine command stream and resource names.
#pragma once

enum class RenderBackend {
    kGL,
    kVulkan,
    kD3D11 = 11,
    kD3D12 = 12,
};
extern RenderBackend g_render_backend;

inline bool UseVulkan() { return g_render_backend == RenderBackend::kVulkan; }
inline bool UseDirect3D() {
    return g_render_backend == RenderBackend::kD3D11 || g_render_backend == RenderBackend::kD3D12;
}
inline bool UseExplicitRenderer() { return g_render_backend != RenderBackend::kGL; }
inline const char* RendererName() {
    switch (g_render_backend) {
        case RenderBackend::kD3D11:
            return "d3d11";
        case RenderBackend::kD3D12:
            return "d3d12";
        case RenderBackend::kVulkan:
            return "vulkan";
        default:
            return "gl";
    }
}

namespace VkStub {

// A GL-style name, never 0, never repeated: the vk_gl.h twins' objects, and a fake
// one for an object GL would have made that has no Vulkan side yet (program, shader,
// framebuffer, vertex array, query), so the engine's "made yet?" checks hold
unsigned NewId();

}  // namespace VkStub
