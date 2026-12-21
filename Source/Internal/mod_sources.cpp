// SPDX-License-Identifier: Apache-2.0
#include <Internal/mod_sources.h>

#include <Compat/compat.h>
#include <Compat/fileio.h>
#include <Internal/config.h>
#include <Internal/filesystem.h>
#include <Internal/modloading.h>
#if ENABLE_STEAMWORKS
#include <Steam/steamworks.h>
#endif

#include <tinyxml.h>
#include <utf8/utf8.h>

#include <algorithm>
#include <cctype>
#include <cstdlib>
#include <fstream>
#include <map>
#include <set>
#include <utility>
#include <vector>

namespace ModSources {
namespace {
struct Folder {
    std::string key;
    std::string path;
};

struct Catalog {
    std::vector<Folder> sources;
    std::vector<std::string> workshop;
    std::map<std::string, int> groups;
};

Catalog catalog;
unsigned revision = 0;

bool Digits(const std::string& s) {
    return !s.empty() && s.find_first_not_of("0123456789") == std::string::npos;
}

std::string Clean(std::string path) {
    const size_t first = path.find_first_not_of(" \t");
    if (first == std::string::npos) return {};
    path = path.substr(first, path.find_last_not_of(" \t") - first + 1);
    if (path.size() > 1 && path.front() == '"' && path.back() == '"') path = path.substr(1, path.size() - 2);
    std::replace(path.begin(), path.end(), '\\', '/');
    if (path.size() > kPathSize - 32 || path.find_first_of("\r\n") != std::string::npos ||
        path.find('\0') != std::string::npos || path.compare(0, 2, "//") == 0 ||
        !utf8::is_valid(path.begin(), path.end())) return {};
    while (path.size() > 1 && path.back() == '/' && path[path.size() - 2] != ':') path.pop_back();
    return SanitizePath(path);
}

bool Absolute(const std::string& path) {
#ifdef _WIN32
    return path.size() >= 3 && path[1] == ':' && path[2] == '/' &&
           ((path[0] >= 'A' && path[0] <= 'Z') || (path[0] >= 'a' && path[0] <= 'z'));
#else
    return !path.empty() && path.front() == '/';
#endif
}

std::string Leaf(const std::string& path) {
    return path.substr(path.find_last_of("/\\") + 1);
}

std::string Parent(const std::string& path) {
    const size_t slash = path.find_last_of("/\\");
    return slash == std::string::npos ? std::string() : path.substr(0, slash);
}

bool Directory(const std::string& path) {
    return !path.empty() && CheckFileAccess(path.c_str()) && !isFile(path.c_str());
}

std::string DirectoryKey(const std::string& path) {
    auto key = SanitizePath(GetAbsPath(path.c_str()));
#ifdef _WIN32
    std::transform(key.begin(), key.end(), key.begin(), [](unsigned char c) { return std::tolower(c); });
#endif
    return key.empty() ? path : key;
}

std::vector<std::string> SteamRoots() {
#ifdef _WIN32
    return SteamClientRoots();
#else
    const char* home = std::getenv("HOME");
    if (!home) return {};
    std::vector<std::string> roots;
    if (const char* data = std::getenv("XDG_DATA_HOME")) roots.push_back(AssemblePath(data, "Steam"));
    for (const auto* suffix : {".local/share/Steam", ".steam/steam", ".steam/root",
                               ".var/app/com.valvesoftware.Steam/.local/share/Steam", "Library/Application Support/Steam"}) {
        roots.push_back(AssemblePath(home, suffix));
    }
    return roots;
#endif
}

std::vector<Folder> ExtraFolders() {
    std::vector<Folder> result;
    for (const auto& row : config.map_) {
        const auto& key = row.first;
        if (key.compare(0, 8, "mod_path") != 0 || !Digits(key.substr(8))) continue;
        auto path = Clean(config[key].str());
        if (!path.empty()) result.push_back({key, path});
    }
    // Gaps are fine, including after removing a folder. Do not sort 10 before 2.
    std::sort(result.begin(), result.end(), [](const Folder& a, const Folder& b) {
        return a.key.size() == b.key.size() ? a.key < b.key : a.key.size() < b.key.size();
    });
    return result;
}

std::string ManifestID(const std::string& manifest) {
    TiXmlDocument document(manifest.c_str());
    if (!document.LoadFile()) return {};
    const auto* id = TiXmlHandle(&document).FirstChildElement().FirstChild("Id").Element();
    return id && id->GetText() ? id->GetText() : "";
}
}  // namespace

std::string LibraryPath(const std::string& line) {
    const size_t first = line.find_first_not_of(" \t");
    if (first == std::string::npos || line[first] != '"') return {};
    const size_t end = line.find('"', first + 1);
    if (end == std::string::npos) return {};
    const std::string key = line.substr(first + 1, end - first - 1);
    if (key != "path" && !Digits(key)) return {};
    const size_t start = line.find_first_not_of(" \t", end + 1);
    if (start == std::string::npos || line[start] != '"') return {};
    const size_t last = line.find('"', start + 1);
    if (last == std::string::npos) return {};
    auto path = Clean(line.substr(start + 1, last - start - 1));
    return Absolute(path) ? path : std::string();
}

std::vector<std::string> WorkshopFolders(const std::vector<std::string>& data,
                                         const std::vector<std::string>& steam) {
    std::vector<std::string> folders;
    std::set<std::string> seen;
    auto consider = [&](const std::string& apps) {
        const auto path = AssemblePath(apps, "workshop/content/25000");
        if (Directory(path) && seen.insert(DirectoryKey(path)).second) {
            folders.push_back(path);
        }
    };
    // An explicit --game-data library also works with Steam closed or absent.
    for (const auto& root : data) {
        auto apps = Parent(Parent(Clean(root)));
        auto leaf = Leaf(apps);
        std::transform(leaf.begin(), leaf.end(), leaf.begin(), [](unsigned char c) { return std::tolower(c); });
        if (leaf == "steamapps") consider(apps);
    }
    for (const auto& root : steam) {
        const auto apps = AssemblePath(Clean(root), "steamapps");
        if (!Directory(apps)) continue;
        consider(apps);
        std::ifstream file;
        my_ifstream_open(file, AssemblePath(apps, "libraryfolders.vdf"));
        std::string line;
        while (std::getline(file, line)) {
            const auto library = LibraryPath(line);
            if (!library.empty()) consider(AssemblePath(library, "steamapps"));
        }
    }
    return folders;
}

std::vector<std::string> Discover() {
    Catalog next;
    std::vector<std::string> paths;
    std::set<std::string> installed;
    auto scan = [&](const std::string& root, int group, bool checkout = false) {
        if (!Directory(root)) return;
        std::vector<std::string> children;
        if (group >= kFirstFolder && CheckFileAccess(AssemblePath(root, "mod.xml").c_str())) {
            children.push_back(root);
        } else {
            getSubdirectories(root.c_str(), children);
            std::sort(children.begin(), children.end());
        }
        for (const auto& path : children) {
            if (group == kWorkshop && !Digits(Leaf(path))) continue;
            const std::string manifest = AssemblePath(path, "mod.xml");
            if (manifest.size() >= kPathSize || !CheckFileAccess(manifest.c_str())) continue;
            const auto id = ManifestID(manifest);
            if (checkout && id.empty()) continue;
            // A symlink, a development checkout and an installed copy must
            // never register or mount the same mod twice. Retain invalid
            // manifests without IDs so their errors are visible in the UI.
            if (!id.empty() && !installed.insert(id).second) continue;
            if (next.groups.emplace(path, group).second) paths.push_back(path);
        }
    };
    std::vector<std::string> roots;
    for (int i = 0; i < vanilla_data_paths.num_paths; ++i) {
        roots.emplace_back(vanilla_data_paths.paths[i]);
        scan(caseCorrect(AssemblePath(roots.back(), "Data/Mods")), kLocal);
    }
    const std::string local = AssemblePath(write_path, "Data/Mods");
    next.sources.push_back({{}, local});
    scan(caseCorrect(local), kLocal);
    for (const auto& root : roots) scan(AssemblePath(root, "mod"), kLocal, true);

    next.workshop = WorkshopFolders(roots, SteamRoots());
    next.sources.push_back({{}, {}});
    bool scan_workshop = !config.HasKey("steam_workshop_mods") || config["steam_workshop_mods"].toBool();
#if ENABLE_STEAMWORKS
    // Native UGC callbacks create their own ModInstances for subscriptions.
    if (Steamworks::Instance()->GetUGC()) scan_workshop = false;
#endif
    if (scan_workshop) {
        for (const auto& path : next.workshop) scan(path, kWorkshop);
    }
    for (const auto& folder : ExtraFolders()) {
        scan(folder.path, static_cast<int>(next.sources.size()));
        next.sources.push_back(folder);
    }
    catalog = std::move(next);
    ++revision;
    return paths;
}

int Group(const ModInstance& mod) {
    if (mod.modsource == ModSourceSteamworks) return kWorkshop;
    const auto it = catalog.groups.find(mod.path);
    return it == catalog.groups.end() ? kLocal : it->second;
}

ModSource Preference(const ModInstance& mod) {
    // Workshop folders use the disk loader, without pretending an SDK UGC
    // object exists. Keep their enable choices in the Workshop namespace.
    return Group(mod) == kWorkshop ? ModSourceSteamworks : mod.modsource;
}

int Count() {
    return static_cast<int>(catalog.sources.size());
}

unsigned Revision() {
    return revision;
}

std::string Path(int group) {
    if (group == kWorkshop) {
        std::string paths;
        for (const auto& path : catalog.workshop) {
            if (!paths.empty()) paths.push_back('\n');
            paths += path;
        }
        return paths;
    }
    return group >= 0 && group < Count() ? catalog.sources[group].path : "";
}

std::string Label(int group) {
    if (group == kLocal) return "Local Mods";
    if (group == kWorkshop) return "Steam Workshop";
    const auto path = Path(group);
    const auto name = Leaf(path);
    return std::to_string(group - kFirstFolder + 1) + ". " + (name.empty() ? path : name);
}

std::string Change(int group, const std::string& folder) {
    if (group == -1) {
        const auto path = Clean(folder);
        if (!Absolute(path)) return "Enter the full path to a local folder.";
        if (!Directory(path)) return "This folder could not be opened.";
        const auto key = DirectoryKey(path);
        for (const auto& source : catalog.sources) {
            if (source.path == path || (Directory(source.path) && key == DirectoryKey(source.path))) return "This folder is already listed.";
        }
        for (const auto& root : catalog.workshop) {
            if (key == DirectoryKey(root)) return "This folder is already listed.";
        }
        unsigned slot = 0;
        while (config.HasKey(("mod_path" + std::to_string(slot)).c_str())) ++slot;
        config.GetRef("mod_path" + std::to_string(slot)) = path;
    } else if (group >= kFirstFolder && group < Count() && folder.empty()) {
        config.RemoveConfig(catalog.sources[group].key);
        config.has_changed_since_save = true;
    } else {
        return "Choose a custom folder to remove.";
    }
    return {};
}
}  // namespace ModSources
