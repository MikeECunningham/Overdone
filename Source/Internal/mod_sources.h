// SPDX-License-Identifier: Apache-2.0
#pragma once

#include <Internal/modid.h>

#include <string>
#include <vector>

class ModInstance;

namespace ModSources {
// Discovery groups are local UI state. Never use their indices as mod IDs,
// mount priorities, or parts of a save / multiplayer contract.
constexpr int kLocal = 0;
constexpr int kWorkshop = 1;
constexpr int kFirstFolder = 2;

std::vector<std::string> Discover();
int Group(const ModInstance& mod);
int Count();
unsigned Revision();
std::string Path(int group);
std::string Label(int group);
std::string Change(int group, const std::string& folder);
ModSource Preference(const ModInstance& mod);

// Exposed separately so discovery can be tested without a running Steam client.
std::string LibraryPath(const std::string& line);
std::vector<std::string> WorkshopFolders(const std::vector<std::string>& data,
                                         const std::vector<std::string>& steam);
}  // namespace ModSources
