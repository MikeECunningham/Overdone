// SPDX-License-Identifier: Apache-2.0
#pragma once

#include <Internal/filesystem.h>
#include <Internal/modloading.h>

#include <string>
#include <vector>

// Report installed providers without mounting them. Choosing between packs
// that replace the same scripts or require a restart belongs to the player.
inline std::string MissingMapAssetMessage(const std::string& kind, const std::string& path, bool image = false) {
    std::string message = "Missing " + kind + " " + path + ".";
    std::vector<std::string> providers;
    if (path.rfind("Data/", 0) == 0 && path.find("..") == std::string::npos && path.find_first_of("\\:") == std::string::npos) {
        for (const auto* mod : ModLoading::Instance().GetMods()) {
            if (mod->IsActive() || mod->path.empty()) continue;
            const auto file = AssemblePath(mod->path, path);
            if (CheckFileAccess(file.c_str()) ||
                (image && (CheckFileAccess((file + "_converted.dds").c_str()) || CheckFileAccess((file + "_converted.crn").c_str())))) {
                providers.push_back(mod->name.str());
            }
        }
    }
    if (providers.empty()) {
        message += " Check the map's required mods.";
    } else {
        message += " Installed mods containing this file include ";
        for (size_t i = 0; i < providers.size(); ++i) {
            if (i) message += ", ";
            message += providers[i];
        }
        message += ". Check which version the map needs.";
    }
    return message;
}
