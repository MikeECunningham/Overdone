// SPDX-License-Identifier: Apache-2.0
#pragma once

#include <string>
#include <functional>
class SceneGraph;

// Optional hints from level scripts, processed on the scene thread.
// Hints do not allocate object IDs, run controllers or alter spawn timing.
namespace ActorPreload {
void Request(SceneGraph* scene, const std::string& path, bool item = false);
void Level(SceneGraph* scene, const std::function<void()>& redraw);
void Pump(SceneGraph* scene);
void Clear(SceneGraph* scene);
}  // namespace ActorPreload
