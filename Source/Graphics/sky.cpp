//-----------------------------------------------------------------------------
//           Name: sky.cpp
//      Developer: Wolfire Games LLC
//    Description:
//        License: Read below
//-----------------------------------------------------------------------------
//
//
//   Copyright 2022 Wolfire Games LLC
//
//   Licensed under the Apache License, Version 2.0 (the "License");
//   you may not use this file except in compliance with the License.
//   You may obtain a copy of the License at
//
//       http://www.apache.org/licenses/LICENSE-2.0
//
//   Unless required by applicable law or agreed to in writing, software
//   distributed under the License is distributed on an "AS IS" BASIS,
//   WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
//   See the License for the specific language governing permissions and
//   limitations under the License.
//
//-----------------------------------------------------------------------------
#include "sky.h"

#include <Graphics/reversez.h>
#include <Graphics/render_backend.h>
#include <Graphics/Vulkan/vk_backend.h>
#include <Graphics/camera.h>
#include <Graphics/graphics.h>
#include <Graphics/shaders.h>
#include <Graphics/textures.h>
#include <Graphics/cubemap.h>

#include <Internal/common.h>
#include <Internal/timer.h>
#include <Internal/datemodified.h>
#include <Internal/filesystem.h>
#include <Internal/profiler.h>

#include <Timing/timingevent.h>
#include <Timing/intel_gl_perf.h>

#include <Main/scenegraph.h>
#include <Images/image_export.hpp>
#include <Math/vec3math.h>
#include <Wrappers/glm.h>
#include <Main/engine.h>
#include <Game/level.h>
#include <Internal/config.h>
#include <Compat/compat.h>

#include <cmath>

extern Timer game_timer;
extern char* global_shader_suffix;
extern bool g_simple_shadows;
extern bool g_level_shadows;
extern bool g_debug_runtime_disable_sky_draw;

namespace {
const int kSkyBoxRes = 512;      /// Resolution of each skybox face
const int kDiffuseBoxRes = 128;  /// Resolution of blurred skybox faces

struct CubemapPixelCoord {
    int x, y, face;
};

CubemapPixelCoord PixelCoordFromByte(int index, int tex_width, int bytes_per_face) {
    CubemapPixelCoord cpc;
    cpc.face = index / bytes_per_face;
    cpc.y = (index - (cpc.face * bytes_per_face)) / (tex_width * 4);
    cpc.x = (index - (cpc.face * bytes_per_face) - (cpc.y * tex_width * 4)) / 4;
    return cpc;
}

int ByteFromPixelCoord(const CubemapPixelCoord& cpc, int tex_width, int bytes_per_face) {
    return cpc.face * bytes_per_face + cpc.y * tex_width * 4 + cpc.x * 4;
}

void GetMipmapLevel(std::vector<GLubyte>& pixels, int target) {
    PROFILER_GPU_ZONE(g_profiler_ctx, "GetMipmapLevel");
    int mipmap_width = (int)sqrt(pixels.size() / 4 / 6);
    int mipmap_level = 0;
    std::vector<GLubyte> last_mipmap = pixels;
    while (mipmap_width > 1 && mipmap_level < target) {
        int last_mipmap_width = mipmap_width;
        mipmap_width /= 2;
        ++mipmap_level;
        std::vector<GLubyte> new_pixels(mipmap_width * mipmap_width * 4 * 6);

        int dst_index = 0;
        int src_index = 0;
        for (int face = 0; face < 6; ++face) {
            for (int y = 0; y < mipmap_width; ++y) {
                for (int x = 0; x < mipmap_width; ++x) {
                    int temp_index = src_index;
                    vec3 accum = vec3(last_mipmap[temp_index + 0], last_mipmap[temp_index + 1], last_mipmap[temp_index + 2]);
                    temp_index += 4;
                    accum += vec3(last_mipmap[temp_index + 0], last_mipmap[temp_index + 1], last_mipmap[temp_index + 2]);
                    temp_index = src_index + last_mipmap_width * 4;
                    accum += vec3(last_mipmap[temp_index + 0], last_mipmap[temp_index + 1], last_mipmap[temp_index + 2]);
                    temp_index += 4;

                    accum /= 4.0f;
                    new_pixels[dst_index + 0] = (GLubyte)accum[0];
                    new_pixels[dst_index + 1] = (GLubyte)accum[1];
                    new_pixels[dst_index + 2] = (GLubyte)accum[2];
                    new_pixels[dst_index + 3] = 255;

                    dst_index += 4;
                    src_index += 8;
                }
                src_index += last_mipmap_width * 4;
            }
        }
        last_mipmap = new_pixels;
    }
    pixels = last_mipmap;
}

void ProcessCubeMap(TextureRef src_ref, TextureRef ref) {
    Graphics* graphics = Graphics::Instance();
    PROFILER_GPU_ZONE(g_profiler_ctx, "Sky::ProcessCubeMap");
    // Read source cube map
    int tex_width = Textures::Instance()->getWidth(src_ref);
    // Find out how much source has to be scaled down to match target
    int mip = 0;
    while (tex_width > kDiffuseBoxRes) {
        ++mip;
        tex_width /= 2;
    }
    graphics->PushRenderTarget();
    for (int i = 0; i < 6; ++i) {
        // (Overgrowth Online stage 5.0: face i of the source's mip into face i of the
        // target's level 0, through BlitRenderTarget)
        RenderTarget src_face = RenderTarget().Color(src_ref, mip, i);
        RenderTarget dst_face = RenderTarget().Color(ref, 0, i);
        graphics->BindRenderTarget(dst_face);

        // LOGE << "Process cubemap blit from " << Textures::Instance()->returnTexture(src_ref) << " to " <<  Textures::Instance()->returnTexture(ref) << std::endl;
        // LOGE << "CUrrent viewport " << graphics->viewport_dim[0] << ", " << graphics->viewport_dim[1] << ", "<< graphics->viewport_dim[2] << ", "<< graphics->viewport_dim[3] << std::endl;

        // (Overgrowth Online stage 5.0: the face has no depth attachment, so this is the
        // colour-only clear the colour+depth one was)
        graphics->SetClearColor(vec4(1.0f, 0.0f, 1.0f, 1.0f));
        graphics->ClearColorOnly();

        // Intel actually cares about the scissor test flag in the blit, so we have to disable it.
        Graphics::Instance()->setScissorTest(false);
        // We set these incase someone in the future decides blit should care about these too.
        // (Overgrowth Online stage 5.0: through setViewport, so viewport_dim follows; its
        // scissor rect is the viewport, the test off just above)
        graphics->SetViewportOnly(0, 0, kDiffuseBoxRes, kDiffuseBoxRes);
        Graphics::Instance()->setDepthTest(false);  // (through the cache: a direct call left it wrong)

        CHECK_FBO_ERROR();
        CHECK_GL_ERROR();
        PixelRect face_rect(0, 0, kDiffuseBoxRes, kDiffuseBoxRes);
        graphics->BlitRenderTarget(src_face, 0, face_rect, dst_face, 0, face_rect);
    }
    graphics->PopRenderTarget();
    CubemapMipChain(ref, Cubemap::SPHERE, NULL);
    if (Graphics::Instance()->vendor == _intel) {
        CubemapMipChain(ref, Cubemap::SPHERE, NULL);  // This has to be called twice on the brix for some reason
    }
}
}  // namespace

static glm::mat4 CubeFaceTransform(int i) {
    glm::mat4 mat(1.0f);
    switch (i) {
        case 0:
            mat = glm::rotate(mat, -90.0f, glm::vec3(0.0f, 1.0f, 0.0f));
            mat = glm::rotate(mat, 180.0f, glm::vec3(0.0f, 0.0f, 1.0f));
            break;
        case 1:
            mat = glm::rotate(mat, 90.0f, glm::vec3(0.0f, 1.0f, 0.0f));
            mat = glm::rotate(mat, 180.0f, glm::vec3(0.0f, 0.0f, 1.0f));
            break;
        case 2:
            mat = glm::rotate(mat, -90.0f, glm::vec3(1.0f, 0.0f, 0.0f));
            break;
        case 3:
            mat = glm::rotate(mat, 90.0f, glm::vec3(1.0f, 0.0f, 0.0f));
            break;
        case 4:
            mat = glm::rotate(mat, -180.0f, glm::vec3(0.0f, 1.0f, 0.0f));
            mat = glm::rotate(mat, 180.0f, glm::vec3(0.0f, 0.0f, 1.0f));
            break;
        case 5:
            mat = glm::rotate(mat, 180.0f, glm::vec3(0.0f, 0.0f, 1.0f));
            break;
    }
    return mat;
}

// Daylight is baked into the reflection cubemap, once per sky rebuild.
static bool Natural() {
    SceneGraph* scenegraph = Engine::Instance()->GetSceneGraph();
    if (scenegraph == NULL || scenegraph->level == NULL || !config["custom_level_shaders"].toNumber<bool>()) {
        return false;
    }
    const ScriptParams& params = scenegraph->level->script_params();
    return params.HasParam("Custom Shader") && params.GetStringVal("Custom Shader").find("#NATURAL") != std::string::npos;
}

static void RenderNaturalFace(Sky& sky, const float* proj_view, int size) {
    Shaders* shaders = Shaders::Instance();
    Graphics* graphics = Graphics::Instance();
    if (!sky.sky_box_model.VBO_vertices.valid()) {
        sky.sky_box_model.createVBO();
    }
    const int shader_id = shaders->returnProgram("natural_sky");
    shaders->setProgram(shader_id);
    shaders->SetUniformMat4("mvp_mat", proj_view);
    shaders->SetUniformVec3("sun_dir", Engine::Instance()->GetSceneGraph()->primary_light.pos);
    unsigned sum = 0;
    for (char c : sky.level_name) {
        sum = sum * 31 + (unsigned char)c;
    }
    shaders->SetUniformFloat("sky_seed", (sum % 997) * 0.1f);
    static VertexLayout layout;
    if (layout.Count() == 0) {
        layout.Add("vert_coord", 0, 3);
    }
    VBOContainer* vbos[1] = {&sky.sky_box_model.VBO_vertices};
    graphics->BeginVertexLayout(layout, shader_id, vbos, sky.sky_box_model.VBO_faces.id());
    const auto draw = [&]() {
        graphics->DrawElements(GL_TRIANGLES, sky.sky_box_model.faces.size(), GL_UNSIGNED_INT, 0);
    };
    if (UseDirect3D()) {
        // The atmosphere shader marches up to 72 steps per pixel with
        // nested lighting samples. Six 2048-square faces in one GPU job
        // can outrun the Windows watchdog. Keep the same projection, UVs
        // and samples, but give each strip its own submission boundary.
        const int rows = max(1, (128 * 1024) / max(1, size));
        graphics->setScissorTest(true);
        for (int y = 0; y < size; y += rows) {
            graphics->SetScissorRect(0, y, size, min(rows, size - y));
            draw();
            VkBackend::Flush();
        }
        graphics->SetScissorRect(0, 0, size, size);
        graphics->setScissorTest(false);
    } else {
        draw();
    }
    graphics->EndVertexLayout();
    graphics->ResetVertexAttribArrays();
}

void Sky::RenderCubeMap(int flags, const TextureRef* land_texture_ref) {
    PROFILER_GPU_ZONE(g_profiler_ctx, "Sky::RenderCubeMap");
    Graphics* graphics = Graphics::Instance();
    Textures* textures = Textures::Instance();
    Shaders* shaders = Shaders::Instance();
    if (!sky_dome_model.VBO_vertices.valid()) {
        sky_dome_model.createVBO();
    }
    if (!sky_land_model.VBO_vertices.valid()) {
        sky_land_model.createVBO();
    }
    if (!horizon_model.VBO_vertices.valid()) {
        horizon_model.createVBO();
    }
    // Set viewport to cube map size
    CHECK_GL_ERROR();
    int size = textures->getWidth(cube_map_texture_ref);
    graphics->PushViewport();
    CHECK_GL_ERROR();
    graphics->setViewport(0, 0, size, size);
    // Set 90 degree projection matrix
    glm::mat4 proj_mat = ReverseZ(glm::perspective(90.0f, 1.0f, 0.01f, 100.0f));
    CHECK_GL_ERROR();
    graphics->PushRenderTarget();
    CHECK_GL_ERROR();
    // Overgrowth Online (GL 4.6 stage 2.4): the sky models' layout (dome, land,
    // horizon: position 3, tex coord 2, each in its own buffer)
    static VertexLayout layout;
    if (layout.Count() == 0) {
        layout.Add("vert_coord", 0, 3);
        layout.Add("tex_coord", 1, 2);
    }
    const bool natural = Natural();
    for (int i = 0; i < 6; i++) {
        // Rotate view to correct orientation for cube map face
        CHECK_GL_ERROR();
        glm::mat4 view_mat = CubeFaceTransform(i);
        CHECK_GL_ERROR();
        // Render into cube map face i (Overgrowth Online stage 5.0: through BindRenderTarget)
        graphics->BindRenderTarget(RenderTarget().Color(cube_map_texture_ref, 0, i));
        // Set up shader
        int shader_id = shaders->returnProgram(simple_tex_3d_flipped);
        CHECK_GL_ERROR();
        shaders->setProgram(shader_id);
        CHECK_GL_ERROR();
        shaders->SetUniformVec4("color", vec4(1.0f));
        graphics->BindArrayVBO(0);
        CHECK_GL_ERROR();

        GLState temp_gl_state;
        temp_gl_state.blend = false;
        temp_gl_state.cull_face = false;
        temp_gl_state.depth_test = false;
        temp_gl_state.depth_write = false;
        graphics->setGLState(temp_gl_state);
        CHECK_GL_ERROR();

        // Clear framebuffer and draw skydome (if valid texture)
        if (natural) {
            // The land pass overlays the same face baked in the first
            // pass. ProcessCubeMap only reads that face's mip chain.
            if (!(flags & DRAW_LAND)) {
                PROFILER_GPU_ZONE(g_profiler_ctx, "Draw natural sky");
                const glm::mat4 proj_view = proj_mat * view_mat;
                RenderNaturalFace(*this, (const float*)&proj_view, size);
            }
        } else if (sky_texture_ref.valid()) {
            PROFILER_GPU_ZONE(g_profiler_ctx, "Draw skydome");
            CHECK_GL_ERROR();
            graphics->SetClearColor(vec4(0.0f, 0.0f, 0.0f, 1.0f));
            graphics->ClearColorOnly();  // (Overgrowth Online stage 5.0: the face has no depth)
            CHECK_GL_ERROR();

            glm::mat4 model_mat(1.0f);
            model_mat = glm::rotate(model_mat, 180.0f + sky_rotation, glm::vec3(0.0f, 1.0f, 0.0f));
            model_mat = glm::scale(model_mat, glm::vec3(-1.0f, 1.0f, -1.0f));
            glm::mat4 mvp_mat = proj_mat * view_mat * model_mat;
            shaders->SetUniformMat4("mvp_mat", (const GLfloat*)&mvp_mat);
            Textures::Instance()->bindTexture(sky_texture_ref);
            CHECK_GL_ERROR();

            VBOContainer* vbos[2] = {&sky_dome_model.VBO_vertices, &sky_dome_model.VBO_tex_coords};
            graphics->BeginVertexLayout(layout, shader_id, vbos, sky_dome_model.VBO_faces.id());
            graphics->DrawElements(GL_TRIANGLES, sky_dome_model.faces.size(), GL_UNSIGNED_INT, 0);
            graphics->EndVertexLayout();
            graphics->ResetVertexAttribArrays();
            CHECK_GL_ERROR();
        } else {
            graphics->SetClearColor(vec4(0.15f, 0.15f, 0.15f, 1.0f));
            graphics->ClearColorOnly();
        }
        CHECK_GL_ERROR();

        if (flags & DRAW_LAND) {
            PROFILER_GPU_ZONE(g_profiler_ctx, "Draw land");
            CHECK_GL_ERROR();
            {  // Draw terrain plane
                glm::mat4 model_mat(1.0f);
                model_mat = glm::translate(model_mat, glm::vec3(0.0f, -0.2f, 0.0f));
                glm::mat4 mvp_mat = proj_mat * view_mat * model_mat;
                shaders->SetUniformMat4("mvp_mat", (const GLfloat*)&mvp_mat);
                if (land_texture_ref && land_texture_ref->valid()) {
                    Textures::Instance()->bindTexture(*land_texture_ref);
                } else {
                    shaders->SetUniformVec4("color", vec4(vec3(0.5f), 1.0f));
                    Textures::Instance()->bindBlankTexture();
                }
                VBOContainer* vbos[2] = {&sky_land_model.VBO_vertices, &sky_land_model.VBO_tex_coords};
                graphics->BeginVertexLayout(layout, shader_id, vbos, sky_land_model.VBO_faces.id());
                graphics->DrawElements(GL_TRIANGLES, sky_land_model.faces.size(), GL_UNSIGNED_INT, 0);
                graphics->EndVertexLayout();
                graphics->ResetVertexAttribArrays();
            }
            CHECK_GL_ERROR();

            if ((flags & DRAW_HORIZON) != 0 && !natural) {
                PROFILER_GPU_ZONE(g_profiler_ctx, "Draw horizon");
                // Draw fog band
                glm::mat4 model_mat(1.0f);
                model_mat = glm::translate(model_mat, glm::vec3(0.0f, -0.017f, 0.0f));
                model_mat = glm::scale(model_mat, glm::vec3(1.0f, 0.3f, 1.0f));
                graphics->setBlend(true);

                int shader_id = shaders->returnProgram(fog);
                shaders->setProgram(shader_id);
                shaders->SetUniformVec4("color", vec4(1.0f));

                glm::mat4 mvp_mat = proj_mat * view_mat * model_mat;
                shaders->SetUniformMat4("mvp_mat", (const GLfloat*)&mvp_mat);
                shaders->SetUniformMat4("model_mat", (const GLfloat*)&model_mat);
                Textures::Instance()->bindTexture(horizon_texture_ref);
                Textures::Instance()->bindTexture(spec_cube_map_texture_ref, 3);

                VBOContainer* vbos[2] = {&horizon_model.VBO_vertices, &horizon_model.VBO_tex_coords};
                graphics->BeginVertexLayout(layout, shader_id, vbos, horizon_model.VBO_faces.id());
                graphics->DrawElements(GL_TRIANGLES, horizon_model.faces.size(), GL_UNSIGNED_INT, 0);
                graphics->EndVertexLayout();
                graphics->ResetVertexAttribArrays();
                CHECK_GL_ERROR();
            }
            CHECK_GL_ERROR();
        }
    }
    // Restore old state
    graphics->PopRenderTarget();
    graphics->PopViewport();
    Textures::Instance()->bindTexture(cube_map_texture_ref);
    {
        PROFILER_ZONE(g_profiler_ctx, "glGenerateMipmap");
        Textures::Instance()->GenerateMipmap(cube_map_texture_ref);  // (DSA: binding doesn't set the active unit)
    }
}

static GLState GetSkyGLState() {
    GLState gl_state;
    gl_state.depth_test = true;
    gl_state.cull_face = false;
    gl_state.depth_write = false;
    gl_state.blend = false;
    return gl_state;
}

void Sky::Draw(SceneGraph* scenegraph) {
    if (g_debug_runtime_disable_sky_draw) {
        return;
    }

    if (load_resources_queued) {
        return;
    }
    Graphics* graphics = Graphics::Instance();
    Shaders* shaders = Shaders::Instance();
    Textures* textures = Textures::Instance();
    Camera* cam = ActiveCameras::Get();
    graphics->setGLState(GetSkyGLState());
    mat4 view_mat = cam->GetViewMatrix();
    mat4 proj_mat = cam->GetProjMatrix();
    mat4 projection_view_mat = proj_mat * view_mat;

    const int kShaderStrSize = 1024;
    char buf[2][kShaderStrSize];
    char* shader_str[2] = {buf[0], buf[1]};
    FormatString(shader_str[0], kShaderStrSize, "envobject #SKY %s", global_shader_suffix);
    if (displaying_YCOCG_sky) {
        // YCOCG_SRGB is ignored when preloading beacuse the use-case is unclear.
        // Perhaps it can be set once? Notice global_shader_suffix should be last for preloading
        FormatString(shader_str[1], kShaderStrSize, "%s #YCOCG_SRGB", shader_str[0]);
        std::swap(shader_str[0], shader_str[1]);
    }
    int the_shader = shaders->returnProgram(shader_str[0]);

    shaders->setProgram(the_shader);
    shaders->SetUniformFloat("time", game_timer.GetRenderTime());
    shaders->SetUniformFloat("fog_amount", scenegraph->fog_amount);
    shaders->SetUniformFloat("haze_mult", scenegraph->haze_mult);
    shaders->SetUniformVec3("ws_light", scenegraph->primary_light.pos);
    shaders->SetUniformVec4("primary_light_color", vec4(scenegraph->primary_light.color, scenegraph->primary_light.intensity));
    shaders->SetUniformVec3("tint", sky_tint);
    shaders->SetUniformMat4("projection_view_mat", projection_view_mat);
    shaders->SetUniformVec3("cam_pos", ActiveCameras::Get()->GetPos());
    textures->bindTexture(cube_map_texture_ref);
    textures->bindTexture(original_spec_cube_map_texture_ref, 1);
    textures->bindTexture(spec_cube_map_texture_ref, 2);

    {  // Bind shadow matrices to shader
        std::vector<mat4> shadow_matrix;
        shadow_matrix.resize(4);
        for (int i = 0; i < 4; ++i) {
            shadow_matrix[i] = cam->biasMatrix * graphics->cascade_shadow_mat[i];
        }
        std::vector<mat4> temp_shadow_matrix = shadow_matrix;
        if (g_simple_shadows || !g_level_shadows) {
            temp_shadow_matrix[3] = cam->biasMatrix * graphics->simple_shadow_mat;
        }
        shaders->SetUniformMat4Array("shadow_matrix", temp_shadow_matrix);
    }

    if (g_simple_shadows || !g_level_shadows) {
        Textures::Instance()->bindTexture(graphics->static_shadow_depth_ref, TEX_SHADOW);
    } else {
        Textures::Instance()->bindTexture(graphics->cascade_shadow_depth_ref, TEX_SHADOW);
    }

    DrawModelVerts(sky_box_model, "vertex_attrib", shaders, graphics, the_shader);
}

void Sky::Dispose() {
    cube_map_texture_ref.clear();
    spec_cube_map_texture_ref.clear();
    original_spec_cube_map_texture_ref.clear();
    Textures::Instance()->DeleteUnusedTextures();
    sky_dome_model.Dispose();
    sky_land_model.Dispose();
    sky_box_model.Dispose();
    horizon_model.Dispose();
}

void Sky::Reload() {
    char abs_path[kPathSize];
    FindImagePath(dome_texture_name.c_str(), abs_path, kPathSize, kDataPaths | kModPaths);
    int64_t check_modified = GetDateModifiedInt64(abs_path);
    if (check_modified != -1 && check_modified > modified) {
        live_updated = true;
        QueueLoadResources();
    }
}

void Sky::LightingChanged(bool terrain_exists) {
    if (modified != -1) {
        live_updated = true;
        cached = false;
        lighting_changed = true;
        QueueLoadResources();
        BakeFirstPass();
        if (!terrain_exists) {
            BakeSecondPass(NULL);
        }
    }
}

void Sky::QueueLoadResources() {
    load_resources_queued = true;
}

void Sky::LoadResources() {
    Dispose();
    PROFILER_GPU_ZONE(g_profiler_ctx, "Sky::LoadResources");
    // Scale down skybox if using low-res textures
    int sky_box_res = kSkyBoxRes / Graphics::Instance()->config_.texture_reduction_factor();
    sky_box_res = max(kDiffuseBoxRes, sky_box_res);
    if (Natural()) {
        sky_box_res *= 4;
    }

    // Check if the dds cache files are missing
    // bool missing_a_cubemap = false;
    char abs_path[kPathSize];
    FindImagePath(dome_texture_name.c_str(), abs_path, kPathSize, kDataPaths | kModPaths);
    int64_t src_modified = GetDateModifiedInt64(abs_path);
    int64_t cache_modified = src_modified;
    int64_t curr_modified;
    std::string path[2];
    for (int i = 0; i < 2; i++) {
        switch (i) {
            case 0:
                path[i] = dome_texture_name + "_" + level_name + "_cube.dds";
                break;
            case 1:
                path[i] = dome_texture_name + "_" + level_name + "_cube_blur.dds";
                break;
        }

        // Pick most recently modified cubemap from install dir or user write dir
        FindFilePath(path[i].c_str(), abs_path, kPathSize, kDataPaths | kModPaths, false);
        curr_modified = GetDateModifiedInt64(abs_path);
        FindFilePath(path[i].c_str(), abs_path, kPathSize, kWriteDir | kModWriteDirs, false);
        int64_t write_modified = GetDateModifiedInt64(abs_path);
        if (curr_modified == -1 || write_modified > curr_modified) {
            curr_modified = write_modified;
        }
        cache_modified = min(cache_modified, curr_modified);
        if (curr_modified == -1) {
            // missing_a_cubemap = true;
        }
    }

    // If source texture not found, or cubemap is up to date, then load the cubemap
    /*if(!missing_a_cubemap && (src_modified == -1 || (src_modified <= cache_modified && !lighting_changed))) {
        modified = cache_modified;
        cube_map_texture_ref = Textures::Instance()->returnTextureAssetRef(path[0].c_str());
        spec_cube_map_texture_ref = Textures::Instance()->returnTextureAssetRef(path[1].c_str(), PX_SRGB);
        cached = true;
        displaying_YCOCG_sky = true;
    } else {*/
    modified = src_modified;
    cached = false;
    //}

    sky_box_model.LoadObj("Data/Models/skybox.obj");

    // Allocate resources for skybox creation and blurring
    if (!cached) {
        if (sky_dome_model.vertices.empty()) {
            sky_dome_model.LoadObj("Data/Models/skydome.obj");
            sky_land_model.LoadObj("Data/Models/skyland.obj");
            horizon_model.LoadObj("Data/Models/horizonband.obj");
        }

        Textures::Instance()->setWrap(GL_REPEAT, GL_CLAMP_TO_EDGE);
        Textures::Instance()->setFilters(GL_LINEAR, GL_LINEAR);
        sky_texture_ref = Engine::Instance()->GetAssetManager()->LoadSync<TextureAsset>(dome_texture_name.c_str(), PX_NOCONVERT | PX_SRGB | PX_NOMIPMAP | PX_NOREDUCE, 0x0);

        horizon_texture_ref = Engine::Instance()->GetAssetManager()->LoadSync<TextureAsset>("Data/Textures/skies/horizonband_nocompress.tga", PX_SRGB, 0x0);
        Textures::Instance()->setWrap(GL_REPEAT);
        Textures::Instance()->setFilters(GL_LINEAR_MIPMAP_LINEAR, GL_LINEAR);

        cube_map_texture_ref = Textures::Instance()->makeCubemapTexture(sky_box_res, sky_box_res, GL_RGBA16F, GL_RGBA, Textures::MIPMAPS);
        Textures::Instance()->SetTextureName(cube_map_texture_ref, "Sky Cubemap");
        spec_cube_map_texture_ref = Textures::Instance()->makeCubemapTexture(kDiffuseBoxRes, kDiffuseBoxRes, GL_RGBA, GL_RGBA, Textures::MIPMAPS);
        Textures::Instance()->SetTextureName(spec_cube_map_texture_ref, "Sky Spec Cubemap");
        original_spec_cube_map_texture_ref = spec_cube_map_texture_ref;
    }
}

void Sky::BakeFirstPass() {
    if (load_resources_queued) {
        LoadResources();
        load_resources_queued = false;
    }
    if (Natural()) {
        // The sky and sun must share the same exposure. The lighting code
        // also uses intensity to dim the sky, so put the energy in colour.
        auto& sun = Engine::Instance()->GetSceneGraph()->primary_light;
        sun.color = vec3(1.0f, 0.93f, 0.80f) * 2.3f;
        sun.intensity = 1.0f;
    }
    if (!cached) {
        displaying_YCOCG_sky = false;
        RenderCubeMap(0, NULL);
        ProcessCubeMap(cube_map_texture_ref, spec_cube_map_texture_ref);
    }
}

void Sky::BakeSecondPass(const TextureRef* _land_texture_ref) {
    if (!cached) {
        RenderCubeMap(DRAW_LAND, _land_texture_ref);
        ProcessCubeMap(cube_map_texture_ref, spec_cube_map_texture_ref);
        if (!Natural()) {
            RenderCubeMap(DRAW_LAND | DRAW_HORIZON, _land_texture_ref);
            ProcessCubeMap(cube_map_texture_ref, spec_cube_map_texture_ref);
        }

        if (!lighting_changed) {
            horizon_texture_ref.clear();
            sky_texture_ref.clear();

            sky_dome_model.Dispose();
            sky_land_model.Dispose();
            horizon_model.Dispose();
        }

        displaying_YCOCG_sky = false;

        Textures::Instance()->DeleteUnusedTextures();

        lighting_changed = false;
    }
    live_updated = false;
    // Textures::Instance()->TextureToVRAM(cube_map_texture_ref);
}

Sky::Sky() : lighting_changed(false),
             sky_rotation(0.0f),
             live_updated(false),
             sky_tint(1.0f),
             sky_base_tint(1.0f),
             modified(-1),
             simple_tex_3d_flipped("simple_tex_3d #FLIPPED"),
             fog("fog"),
             shader("envobject #SKY") {}

void Sky::GetShaderNames(std::map<std::string, int>& shader_names) {
    shader_names[simple_tex_3d_flipped] = 0;
    shader_names[fog] = 0;
    shader_names[shader] = SceneGraph::kFullDraw;
}

void Sky::ResetSpecularCubeMapTexture() {
    spec_cube_map_texture_ref = original_spec_cube_map_texture_ref;
}

void Sky::SetSpecularCubeMapTexture(TextureRef new_spec_cube_map_texture_ref) {
    spec_cube_map_texture_ref = new_spec_cube_map_texture_ref;
}

TextureRef Sky::GetSpecularCubeMapTexture() {
    return spec_cube_map_texture_ref;
}
