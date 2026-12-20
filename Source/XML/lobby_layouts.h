// In-memory map layouts. The source XML and its baked navigation stay intact.
#pragma once
struct LevelInfo;
class SceneGraph;

namespace LobbyLayouts {
bool Available(int layout);
void Bare(LevelInfo& level);
void StripForPlay(LevelInfo& level);
void PlaceWeapons(SceneGraph& graph);
}  // namespace LobbyLayouts
