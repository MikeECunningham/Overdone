// SPDX-License-Identifier: Apache-2.0
// Render-thread ABI shared with Lichenthrope. See src/driver/api.rs.
// Images, samplers and buffers use engine-generated 32-bit names. Calls
// borrow their inputs for the call only, except for mapped CPU buffers.
#pragma once
#include <Graphics/render_backend.h>

#ifdef _WIN32
#include <cstddef>
#include <cstdint>

namespace Direct3D {
enum class PresentResult : uint32_t { Stop, Presented, Recreate };
struct Attachment {
    uint32_t texture;
    int32_t mip, layer;
};
struct Target {
    Attachment colors[8];
    uint32_t count;
    Attachment depth;
};
struct Attribute {
    uint32_t location, binding, size, kind, normalized, offset;
};
struct Stream {
    uint32_t buffer, offset, stride, divisor;
};
struct Input {
    Attribute attrs[32];
    uint32_t len;
    Stream streams[16];
    uint32_t indices;
};
struct Style {
    uint32_t blend, src, dst, src_alpha, dst_alpha;
    uint32_t test, write, func, cull, bias, coverage, mask, wire;
};
struct State {
    Style style;
    int32_t viewport[4], scissor[4];
    uint32_t clip;
};
struct Command {
    uint32_t program, topology, first, count, index_type, offset, instances;
};
struct TextureUnit {
    uint32_t texture, sampler;
};
static_assert(sizeof(Target) == 112 && sizeof(State) == 88 && sizeof(Input) == 1032 &&
                  sizeof(Command) == 28 && sizeof(TextureUnit) == 8,
              "Direct3D command ABI mismatch");

extern "C" {
bool dx_start(uint32_t version, void* hwnd, uint32_t vsync, const char* cache, size_t len,
              void (*log)(const char* text, size_t length), void (*pump_events)());
void dx_shutdown();
bool dx_retrying();
void dx_finish_recovery();
uint32_t dx_vendor();
size_t dx_name(char* output, size_t size);
void dx_vsync(uint32_t);
void dx_wait();
uint64_t dx_frames();
uint64_t dx_stat(uint32_t key);
uint32_t dx_errors();
uint32_t dx_timestamp_bits();
void dx_timestamp(uint32_t);
void dx_query_delete(uint32_t);
void dx_query_begin(uint32_t);
void dx_query_end();
bool dx_query_ready(uint32_t);
uint64_t dx_query_result(uint32_t);
int32_t dx_limit(uint32_t key);
void dx_texture(uint32_t id, uint32_t kind);
void dx_texture_delete(uint32_t);
bool dx_is_texture(uint32_t);
void dx_storage(uint32_t id, uint32_t levels, uint32_t format, uint32_t w, uint32_t h, uint32_t d, uint32_t samples, bool writable);
void dx_view(uint32_t id, uint32_t kind, uint32_t orig, uint32_t format, uint32_t mip, uint32_t levels, uint32_t layer, uint32_t layers);
void dx_texture_buffer(uint32_t id, uint32_t format, uint32_t buffer);
uint32_t dx_level(uint32_t id, uint32_t mip, uint32_t key);
bool dx_upload(uint32_t id, uint32_t mip, uint32_t x, uint32_t y, uint32_t z,
               uint32_t w, uint32_t h, uint32_t d, const void* data, size_t bytes);
bool dx_read(uint32_t id, uint32_t mip, uint32_t x, uint32_t y, uint32_t z,
             uint32_t w, uint32_t h, uint32_t d, void* data, size_t bytes);
void dx_mips(uint32_t id);
void dx_create_buffer(uint32_t id);
void dx_buffer_delete(uint32_t id);
bool dx_is_buffer(uint32_t id);
void dx_buffer(uint32_t id, size_t length, const void* data);
void* dx_map(uint32_t id, size_t start, size_t length, uint32_t persistent);
void dx_written(uint32_t id, size_t start, size_t length);
void dx_subdata(uint32_t id, size_t start, size_t length, const void* src);
void dx_get_buffer(uint32_t id, size_t start, size_t length, void* dst);
void dx_sampler(uint32_t id);
void dx_sampler_delete(uint32_t id);
void dx_param(uint32_t id, uint32_t key, float value);
bool dx_program(uint32_t id, const uint32_t* vs, size_t vs_words, const uint32_t* ps, size_t ps_words);
void dx_program_delete(uint32_t id);
void dx_input(const Input* input);
void dx_uniform(uint32_t binding, uint32_t buffer, size_t start, size_t size);
void dx_draw(const Target*, const State*, const Command*, const TextureUnit units[64]);
void dx_clear(const Target*, uint32_t color, uint32_t depth, const float rgba[4], uint32_t clip, const int32_t rect[4]);
void dx_blit(const Attachment* source, const int32_t from[4], const Attachment* destination, const int32_t to[4], uint32_t depth, uint32_t linear);
PresentResult dx_present(uint32_t image, uint32_t depth);
}
}  // namespace Direct3D
#endif
