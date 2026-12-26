// SPDX-License-Identifier: Apache-2.0
// GPU test for the shared OpenGL DLSS bridge. See COMPILING.md.
// Uses the same GL loader and SDK library as the game. No game data needed.
#define SDL_MAIN_HANDLED
#include <SDL.h>
#include <glad/glad.h>
#include <Graphics/Direct3D/ngx_bridge.h>

#include <cmath>
#include <cstdio>

namespace {
bool driver_error = false;
const void* Load(const char* symbol) { return SDL_GL_GetProcAddress(symbol); }

void APIENTRY OnMessage(GLenum, GLenum type, GLuint, GLenum severity,
                        GLsizei, const GLchar* message, const void*) {
    if (severity == GL_DEBUG_SEVERITY_HIGH || type == GL_DEBUG_TYPE_ERROR) {
        driver_error = true;
        std::fprintf(stderr, "GL: %s\n", message);
    }
}

// Interleave draws with and without a CPU readback so the command ring
// wraps at least twice with GPU work in flight. A reset switches the
// color. Old history or an unpopulated output will fail the center sample.
bool Check(uint32_t w, uint32_t h, uint32_t out_w, uint32_t out_h, int quality) {
    InteropFrame f = {{}, {w, h}, {out_w, out_h}, {}, {-float(w), -float(h)},
                      quality, 0, 1, 16.7f};
    const GLenum formats[] = {GL_RGBA16F, GL_DEPTH_COMPONENT32F, GL_RG16F, GL_RGBA16F};
    glCreateTextures(GL_TEXTURE_2D, 4, f.textures);
    for (int i = 0; i < 4; ++i) {
        glTextureStorage2D(f.textures[i], 1, formats[i], i == 3 ? out_w : w, i == 3 ? out_h : h);
        glTextureParameteri(f.textures[i], GL_TEXTURE_MIN_FILTER, GL_NEAREST);
    }
    const float zero[4] = {};
    const float depth = 0.5f;
    glClearTexImage(f.textures[1], 0, GL_DEPTH_COMPONENT, GL_FLOAT, &depth);
    glClearTexImage(f.textures[2], 0, GL_RG, GL_FLOAT, zero);
    bool ok = true;
    for (int i = 0; i < 15 && ok; ++i) {
        f.reset = i == 0 || i == 8;
        f.jitter[0] = (i % 3 - 1) * 0.32f;
        f.jitter[1] = (i % 2 - 0.5f) * 0.8f;
        const float color[] = {i < 8 ? 0.25f : 0.85f, 0.45f, 0.65f, 1.0f};
        glClearTexImage(f.textures[0], 0, GL_RGBA, GL_FLOAT, color);
        glClearTexImage(f.textures[3], 0, GL_RGBA, GL_FLOAT, zero);
        ok = og_ngx_draw(&f);
        if (i == 0 || i == 7 || i == 8 || i == 14) {
            float result[4] = {};
            glGetTextureSubImage(f.textures[3], 0, out_w / 2, out_h / 2, 0, 1, 1, 1,
                                 GL_RGBA, GL_FLOAT, sizeof(result), result);
            for (int j = 0; j < 3; ++j) {
                ok &= std::isfinite(result[j]) && std::abs(result[j] - color[j]) <= 0.15f;
            }
            if (!ok) {
                std::fprintf(stderr, "%ux%u frame %d returned %.3f %.3f %.3f\n",
                             out_w, out_h, i, result[0], result[1], result[2]);
            }
        }
        ok &= glGetError() == GL_NO_ERROR && !driver_error;
    }
    glDeleteTextures(4, f.textures);
    return ok;
}
}  // namespace

int main(int argc, char** argv) {
    SDL_SetMainReady();
    if (argc != 2 || SDL_Init(SDL_INIT_VIDEO) != 0) {
        std::fprintf(stderr, "Run with a writable log directory and a working display. %s\n", SDL_GetError());
        return 2;
    }
    SDL_GL_SetAttribute(SDL_GL_CONTEXT_PROFILE_MASK, SDL_GL_CONTEXT_PROFILE_CORE);
    SDL_GL_SetAttribute(SDL_GL_CONTEXT_MAJOR_VERSION, 4);
    SDL_GL_SetAttribute(SDL_GL_CONTEXT_MINOR_VERSION, 6);
    SDL_GL_SetAttribute(SDL_GL_CONTEXT_FLAGS, SDL_GL_CONTEXT_DEBUG_FLAG);
    auto* win = SDL_CreateWindow("Upscaler test", 0, 0, 64, 64, SDL_WINDOW_OPENGL | SDL_WINDOW_HIDDEN);
    auto ctx = win ? SDL_GL_CreateContext(win) : nullptr;
    bool ok = false;
    if (ctx && gladLoadGLLoader(SDL_GL_GetProcAddress) && GLAD_GL_VERSION_4_5) {
        std::printf("GPU: %s\n", glGetString(GL_RENDERER));
        glEnable(GL_DEBUG_OUTPUT);
        glEnable(GL_DEBUG_OUTPUT_SYNCHRONOUS);
        glDebugMessageCallback(OnMessage, nullptr);
        ok = og_ngx_available(false, argv[1], true, Load)
             && Check(854, 480, 1280, 720, 2)
             && Check(1280, 720, 1280, 720, 5)
             && Check(960, 540, 1920, 1080, 0);
        og_ngx_shutdown();
        ok = ok && og_ngx_available(false, argv[1], false, Load)
                && Check(854, 480, 1280, 720, 2);
        og_ngx_shutdown();
    } else {
        std::fprintf(stderr, "Failed to load a modern OpenGL context. %s\n", SDL_GetError());
    }
    if (ctx) SDL_GL_DeleteContext(ctx);
    if (win) SDL_DestroyWindow(win);
    SDL_Quit();
    if (!ok || driver_error) return 1;
    std::puts("Passed OpenGL DLSS readbacks, size changes and history resets.");
    return 0;
}
