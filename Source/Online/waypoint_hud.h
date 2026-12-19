// Local, per-view objective markers. Apache-2.0.
#pragma once

class ASContext;
class MovementObject;
struct PlayerState;
namespace Json {
class Value;
}

namespace WaypointHUD {
void Attach(ASContext* context);
void BeginFrame();
bool Tracks(int screen, int player_id);
void DrawRosterTag(int screen, const PlayerState& seat, MovementObject& actor, bool tracked);
Json::Value Inspect();
}  // namespace WaypointHUD
