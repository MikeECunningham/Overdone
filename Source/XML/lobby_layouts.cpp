// Lobby map layouts are derived before scripts start, on every peer. Apache-2.0.
#include <XML/lobby_layouts.h>
#include <AI/navmesh.h>
#include <Asset/Asset/item.h>
#include <Main/engine.h>
#include <Editors/map_editor.h>
#include <Game/levelinfo.h>
#include <Internal/modloading.h>
#include <Internal/filesystem.h>
#include <Internal/levelxml.h>
#include <Main/scenegraph.h>
#include <Objects/movementobject.h>
#include <Online/competitive_spawn.h>
#include <Online/weapon_categories.h>
#include <Physics/bulletworld.h>
#include <Scripting/scriptparams.h>
#include <algorithm>
#include <set>

namespace LobbyLayouts {
namespace {
int Type(const EntityDescription& desc) {
    int type = -1;
    if (const auto* field = desc.GetField(EDF_ENTITY_TYPE)) field->ReadInt(&type);
    return type;
}

bool Strip(const EntityDescription& desc) {
    const int type = Type(desc);
    if (type != _item_object && type != _hotspot_object) return false;
    std::string path;
    if (const auto* field = desc.GetField(EDF_FILE_PATH)) field->ReadString(&path);
    if (type == _item_object) {
        // Modded weapons can live outside the catalog. Preserve collectables
        // and scenery items even when they live alongside weapons.
        if (WeaponCategories::ForItem(path)) return true;
        auto asset = Engine::Instance()->GetAssetManager()->LoadSync<Item>(path);
        return asset.valid() && asset->GetItemType() == _weapon;
    }
    std::string file = path.substr(path.find_last_of("/\\") + 1);
    ScriptParamMap params;
    if (const auto* field = desc.GetField(EDF_SCRIPT_PARAMS)) ReadScriptParametersFromRAM(params, field->data);
    return params.count("Level to load") || file == "portal.xml" || file == "portal_manager.xml" ||
           file == "loadlevel.xml" || file == "loadlevel_f.xml" || file == "levelwin.xml" || file == "teleport.xml";
}

void Filter(EntityDescriptionList& list, std::set<int>& removed) {
    list.erase(std::remove_if(list.begin(), list.end(), [&](EntityDescription& desc) {
                   bool group = !desc.children.empty();
                   if (group) Filter(desc.children, removed);
                   if (!Strip(desc) && !(group && desc.children.empty() && (Type(desc) == _group || Type(desc) == _prefab))) return false;
                   int id = -1;
                   if (auto* f = desc.GetField(EDF_ID)) f->ReadInt(&id);
                   if (id >= 0) removed.insert(id);
                   return true;
               }),
               list.end());
}

// Disconnect *before* the allocator can reuse any of the removed IDs. Otherwise
// the first new pickup may silently become an authored character's hip item.
void Disconnect(EntityDescriptionList& list, const std::set<int>& removed) {
    for (auto& desc : list) {
        for (auto type : {EDF_CONNECTIONS, EDF_CONNECTIONS_FROM, EDF_HOTSPOT_CONNECTED_TO, EDF_HOTSPOT_CONNECTED_FROM}) {
            if (auto* field = desc.GetField(type)) {
                std::vector<int> links;
                field->ReadIntVec(&links);
                links.erase(std::remove_if(links.begin(), links.end(), [&](int id) { return removed.count(id); }), links.end());
                field->data.clear();
                field->WriteIntVec(links);
            }
        }
        if (auto* field = desc.GetField(EDF_ITEM_CONNECTIONS)) {
            std::vector<ItemConnectionData> items;
            field->ReadItemConnectionDataVec(&items);
            items.erase(std::remove_if(items.begin(), items.end(), [&](const ItemConnectionData& item) { return removed.count(item.id); }), items.end());
            field->data.clear();
            field->WriteItemConnectionDataVec(items);
        }
        Disconnect(desc.children, removed);
    }
}

vec3 Entry(SceneGraph& graph) {
    for (auto* object : graph.movement_objects_) {
        if (static_cast<MovementObject*>(object)->is_player) return object->GetTranslation();
    }
    for (auto type : {_spawn_point, _movement_object, _camera_type}) {
        auto objects = graph.GetObjectsOfType(type);
        if (!objects.empty()) return objects.front()->GetTranslation();
    }
    return vec3(0.f);
}

std::vector<vec3> PickupSites(SceneGraph& graph) {
    // Probe distinct shelves across the playable part of the level. Prefer
    // the connected navigation surface and avoid cliffs and cramped ledges.
    const vec3 entry = Entry(graph);
    vec3 mid, extent;
    const auto edge = CompetitiveSpawn::Perimeter(&graph, entry, mid, extent);
    std::vector<vec3> sites;
    const vec3 up(0, 1, 0);
    auto* world = graph.bullet_world_;
    auto sample = [&](const vec3& p, float height) {
        vec3 hit, normal;
        if (!world->CheckRayCollision(p + up * height, p - up * height, &hit, &normal) || normal.y() < .89f) return;
        for (vec3 offset : {vec3(.48f, 0, 0), vec3(-.48f, 0, 0), vec3(0, 0, .48f), vec3(0, 0, -.48f)}) {
            vec3 shelf;
            if (!world->CheckRayCollision(hit + offset + up * 1.6f, hit + offset - up * .38f, &shelf) ||
                std::abs(shelf.y() - hit.y()) > .3f) return;
        }
        if (!edge.empty()) {
            auto point = graph.GetNavMesh()->GetNavPoint(hit);
            if (!point.IsSuccess() || distance_squared(point.GetPoint(), hit) > 1.f) return;
        }
        sites.push_back(hit);
    };
    if (!edge.empty()) {
        for (const auto& p : edge) {
            sample(p, 2.f);
            for (float fraction : {.25f, .5f, .8f})
                sample(mid + (p - mid) * fraction, extent.y() + 6.f);
        }
    }
    if (sites.size() < 15) {
        // Small maps and custom builds without baked navigation.
        for (int i = 0; i < 20; ++i) {
            float angle = i * 6.2831853f / 20;
            vec3 axis(std::cos(angle), 0, std::sin(angle));
            for (float radius : {2.f, 4.f, 9.f, 17.f, 32.f, 50.f})
                sample(entry + axis * radius, 10.f + radius * .5f);
        }
    }

    // The best item gets the highest viable perch. Put the other four
    // near different approaches, working inward from the edge of the map.
    auto* nav = graph.GetNavMesh();
    NavPoint start;
    if (nav && !edge.empty()) start = nav->GetNavPoint(entry);
    std::vector<vec3> chosen;
    for (int i = 0; i < 5; ++i) {
        std::vector<std::pair<float, size_t>> ranked;
        for (size_t j = 0; j < sites.size(); ++j) {
            const vec3& p = sites[j];
            float gap = 1e6f;
            for (const auto& other : chosen)
                gap = std::min(gap, CompetitiveSpawn::HorizontalDistance(p, other));
            if (gap < 2.f || CompetitiveSpawn::HorizontalDistance(p, entry) < 1.5f) continue;
            const float radius = CompetitiveSpawn::HorizontalDistance(mid, p);
            float score = i ? gap - .65f * radius : p.y() + .01f * radius;
            ranked.emplace_back(-score, j);
        }
        std::sort(ranked.begin(), ranked.end());
        // Projecting down can hit an isolated roof above the connected
        // region. Only path-test the finalists, and reject partial routes.
        for (const auto& candidate : ranked) {
            const auto& p = sites[candidate.second];
            if (start.IsSuccess()) {
                const auto route = nav->FindPath(start.GetPoint(), p, 0xffff, 0);
                if (!route.success || route.waypoints.empty() || distance_squared(route.waypoints.back(), p) > 4.f)
                    continue;
            }
            chosen.push_back(p);
            break;
        }
        if (chosen.size() <= size_t(i)) break;
    }
    return chosen;
}
}  // namespace

// Original and terrain-only are engine tools. A session provider opts
// into the two stable network layout IDs and supplies the pickup policy.
bool Available(int layout) {
    if (layout == 0 || layout == 1) return true;
    const auto* rules = ModLoading::Instance().GetSessionFeature("deathmatch");
    if (!rules || rules->Rule("map_clean") != 1) return false;
    return layout == 2 || (layout == 3 && rules->Rule("map_weapon_sites") >= 1);
}

void Bare(LevelInfo& level) {
    // Keep the actual heightmap, terrain materials, lighting and sky. A mesh-
    // only map has no terrain, so use the editor's standard empty floor.
    if (level.terrain_info_.colormap.empty()) {
        const Path file = FindFilePath("Data/Levels/nothing.xml", kAnyPath, false);
        LevelInfo empty;
        if (file.isValid()) ParseLevelXML(file.GetFullPath(), empty);
        level.desc_list_.swap(empty.desc_list_);
    } else {
        auto& list = level.desc_list_;
        list.erase(std::remove_if(list.begin(), list.end(), [](const EntityDescription& desc) {
                       return Type(desc) != _camera_type;
                   }),
                   list.end());
    }
    level.script_.clear();
    level.script_paths_.clear();
    level.npc_script_.clear();
    level.pc_script_.clear();
    level.spm_.clear();
    level.ambient_sounds_.clear();
    level.recently_created_items_.clear();
    level.out_of_date_info_.nav_mesh = true;
}

void StripForPlay(LevelInfo& level) {
    std::set<int> removed;
    Filter(level.desc_list_, removed);
    if (!removed.empty()) Disconnect(level.desc_list_, removed);
}

void PlaceWeapons(SceneGraph& graph) {
    // No random state, machine-specific paths or runtime item replication.
    // Stable map items participate in Build saves and normal weapon settings.
    const auto positions = PickupSites(graph);
    unsigned seed = 2166136261u;
    for (unsigned char c : graph.level_name_) seed = (seed ^ c) * 16777619u;
    const auto* rules = ModLoading::Instance().GetSessionFeature("deathmatch");
    if (!rules) return;
    using Pool = std::vector<std::pair<double, std::string>>;
    auto pool = [&](const std::string& prefix) {
        Pool items;
        for (const auto& rule : rules->rules) {
            if (rule.second > 0 && rule.first.compare(0, prefix.size(), prefix) == 0 && rule.first.size() > prefix.size())
                items.emplace_back(rule.second, rule.first.substr(prefix.size()));
        }
        std::sort(items.begin(), items.end());
        return items;
    };
    const auto high = pool("map_high_"), middle = pool("map_middle_"), common = pool("map_common_");
    const size_t limit = std::min(positions.size(), size_t(rules->Rule("map_weapon_sites")));
    for (size_t i = 0; i < limit; ++i) {
        const auto& items = i == 0 ? high : i == 1 ? middle : common;
        if (items.empty()) continue;
        const size_t index = i < 2 ? seed : i + (seed >> 8);
        const auto* category = WeaponCategories::Find(items[index % items.size()].second);
        if (!category || category->skins.empty()) continue;
        EntityDescription item;
        item.AddEntityType(EDF_ENTITY_TYPE, _item_object);
        item.AddString(EDF_FILE_PATH, category->skins.front().path);
        item.AddVec3(EDF_TRANSLATION, positions[i] + vec3(0, .25f, 0));
        MapEditor::AddEntityFromDesc(&graph, item, true);
    }
}
}  // namespace LobbyLayouts
