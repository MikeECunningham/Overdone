// Shared competitive rules and runtime traits. Apache-2.0.
#pragma once
#include <string>
class SceneGraph;
namespace Json {
class Value;
}
namespace PvPRules {
bool IsMode(const std::string& mode);
bool Active();
int Rule(const std::string& key);
int Trait(int actor, const std::string& key);
std::string Weapon(int index);
void SetRoles(int actor, const std::string& roles);
void Respawn(int actor);
void Powerup(int actor, const std::string& type);
void Reset();
void Forget(int actor);
Json::Value SaveTimers();
bool ValidTimers(const Json::Value& data);
void RestoreTimers(const Json::Value& data);
void Update(SceneGraph* graph);
void Receive(const Json::Value& value);
void Betrayal(int actor);
}  // namespace PvPRules
