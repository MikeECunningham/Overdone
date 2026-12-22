// SPDX-License-Identifier: Apache-2.0
#pragma once
#include <string>

class Model;

namespace Generated {
bool IsLevel(const std::string& path);
bool IsLevel(const char* path);
bool IsTerrain(const std::string& path);
bool IsAsset(const char* path);
bool Resolve(std::string& path, int players = 0, int teams = 0);
bool Ground(const std::string& heightmap, Model& model);
}  // namespace Generated
