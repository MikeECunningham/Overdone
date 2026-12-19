// Per-observer combat awareness. Apache-2.0.
#pragma once

class SceneGraph;
namespace Json { class Value; }

namespace PlayerSight {
void Reset();
void Forget(int actor);
void Update(SceneGraph* graph);
void Receive(const Json::Value& rows);
void ReceiveHealing(const Json::Value& message);
void Equipment(SceneGraph* graph);
void Draw();

// Script-facing IDs are local movement object IDs, including split-screen avatars.
// Direct is the current camera/occlusion test. Competitive bots use their
// facing and can also report sightings from the AI's peripheral vision.
bool Direct(int viewer, int target);
void ObserveBotTarget(int viewer, int target);
// Recent sight, including permitted teammate reports. On clients, query this
// for local viewers. Reverse entries are only supplied for grab prediction.
bool HasSeen(int viewer, int target);
// Attacker-specific grab eligibility. Leaves the general AI IsUnaware() intact.
bool UnawareOf(int victim, int attacker);
}
