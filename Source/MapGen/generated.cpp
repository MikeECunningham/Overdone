// SPDX-License-Identifier: Apache-2.0
#include <MapGen/generated.h>
#include <Graphics/model.h>
#include <Internal/filesystem.h>
#include <Internal/modid.h>
#include <Logging/logdata.h>

#include <algorithm>
#include <cstdint>
#include <cstring>

extern "C" bool og_generate_level(const char*, const char*, const char*, uint8_t, uint8_t, char*, size_t);
extern "C" bool og_read_ground(const char*, void*, bool (*)(void*, const float*, size_t, const uint32_t*, size_t));

namespace Generated {
static constexpr char kLevels[] = "Data/Levels/_gen/";
static constexpr char kTextures[] = "Data/Textures/Terrain/_gen/";

bool IsLevel(const std::string& path) {
    return path.compare(0, sizeof(kLevels) - 1, kLevels) == 0;
}
bool IsLevel(const char* path) {
    return path && std::strncmp(path, kLevels, sizeof(kLevels) - 1) == 0;
}
bool IsTerrain(const std::string& path) {
    return path.compare(0, sizeof(kTextures) - 1, kTextures) == 0;
}
bool IsAsset(const char* path) {
    if (!path || path[0] != 'D' || !strstr(path, "/_gen/")) return false;
    const std::string name(path);
    if (name.find("..") != std::string::npos || name.find_first_of(":\\") != std::string::npos) return false;
    return name.find(kLevels) == 0 || name.find(kTextures) == 0 ||
           name.find("Data/Objects/_gen/") == 0 || name.find("Data/Models/_gen/") == 0;
}

bool Resolve(std::string& path, int players, int teams) {
    // Loading a build variant may need the parent terrain before loading
    // any of the generated models. Do not try to generate derived caches.
    const bool card = path.find("@generate:") == 0;
    if (!card && !(IsLevel(path) && path.size() >= 4 && path.compare(path.size() - 4, 4, ".xml") == 0) &&
        !(IsTerrain(path) && path.size() >= 7 && path.compare(path.size() - 7, 7, "_hm.png") == 0)) return true;
    const std::string prefab("Data/Objects/Plants/Trees/prefabs/elm_small.xml");
    const auto source = FindFilePath(prefab, kDataPaths, false);
    if (!source.isValid()) {
        LOGE << "Could not find the installed tree prefabs" << std::endl;
        return false;
    }
    const auto filename = source.GetFullPathStr();
    const auto game = filename.substr(0, filename.size() - prefab.size());
    char answer[1024] = {};
    if (!og_generate_level(game.c_str(), GetWritePath(CoreGameModID).c_str(), path.c_str(),
                           static_cast<uint8_t>(std::max(0, std::min(players, 8))), static_cast<uint8_t>(std::max(0, std::min(teams, 5))), answer, sizeof(answer))) {
        LOGE << "Cannot generate " << path << ": " << answer << std::endl;
        return false;
    }
    if (card) {
        path = answer;
        LOGI << "Generated " << path << std::endl;
    }
    return true;
}

static bool SetGround(void* out, const float* xyz, size_t count, const uint32_t* indices, size_t length) noexcept {
    auto& model = *static_cast<Model*>(out);
    model.Dispose();
    model.vertices.assign(xyz, xyz + count);
    model.faces.assign(indices, indices + length);
    model.precollapse_num_vertices = static_cast<int>(count / 3);
    model.calcFaceNormals();
    return true;
}

bool Ground(const std::string& heightmap, Model& model) {
    const auto path = FindFilePath(heightmap + ".ground", kWriteDir, false);
    return path.isValid() && og_read_ground(path.GetFullPath(), &model, SetGround);
}
}  // namespace Generated
