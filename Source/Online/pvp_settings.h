#pragma once
#include <Online/pvp_rules.h>
#include <Internal/modloading.h>
#include <map>
namespace PvPRules {
using Option = ModInstance::LobbySetting;
using Options = std::map<std::string, int>;
const Option* Find(const std::string& key);
const std::vector<Option>& Fields(const std::string& mode);
void Invalidate();
int Index(const std::string& mode, const std::string& key, int value);
std::string Title(const std::string& mode);
std::vector<std::string> Variants(const std::string& mode);
int BuiltinCount(const std::string& mode);
bool IsCustom(const std::string& name);
bool Apply(const std::string& name);
Json::Value CaptureMatchOptions();
bool RestoreMatchOptions(const Json::Value& snapshot);
bool Save(const std::string& name);
bool SaveWithDescription(const std::string& name, const std::string& description);
std::string Description(const std::string& mode, const std::string& name);
bool Delete(const std::string& name);
bool DeleteModeVariant(const std::string& mode, const std::string& name);
bool DeleteMapVariant(const std::string& path);
std::string Selected();
std::string MapParent(const std::string& path);
std::string MapParentFile(const std::string& file);
std::string MapName(const std::string& path);
}  // namespace PvPRules
