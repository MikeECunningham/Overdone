#pragma once

#include <tinyxml.h>

#include <cstring>
#include <unordered_map>
#include <unordered_set>
#include <vector>

namespace LevelObjectIDs {
// Legacy exports can contain signed, sparse IDs unsuitable as indices in
// the scene's dense table. Reserve the same high range as Lichenthrope's
// visual effects. -1 means no connection and 0 may belong to the terrain.
constexpr bool IsDense(int id) {
    return id >= 0 && id < (1 << 23);
}

inline size_t Repair(TiXmlElement* first) {
    struct Field {
        TiXmlElement* element;
        const char* key;
        int id;
    };
    std::unordered_set<int> reserved;
    std::vector<Field> pending;
    std::vector<TiXmlElement*> stack;
    for (auto* section = first; section; section = section->NextSiblingElement()) {
        const char* name = section->Value();
        if (strcmp(name, "ActorObjects") && strcmp(name, "Decals") && strcmp(name, "EnvObjects") &&
            strcmp(name, "Groups") && strcmp(name, "Hotspots")) continue;
        if (auto* node = section->FirstChildElement()) stack.push_back(node);
        while (!stack.empty()) {
            auto* node = stack.back();
            stack.pop_back();
            if (auto* sibling = node->NextSiblingElement()) stack.push_back(sibling);
            if (auto* child = node->FirstChildElement()) stack.push_back(child);
            for (const char* key : {"id", "obj_id", "other_object_id"}) {
                int id;
                if (node->QueryIntAttribute(key, &id) != TIXML_SUCCESS || id == -1) continue;
                if (!IsDense(id)) {
                    pending.push_back({node, key, id});
                } else {
                    reserved.insert(id);
                }
            }
        }
    }
    // First appearance in document order determines the replacement. The
    // same mapping covers forward references, nested groups and attachments.
    std::unordered_map<int, int> replacements;
    int next = 1;
    for (const auto& field : pending) {
        auto& id = replacements[field.id];
        if (!id) {
            while (reserved.count(next)) ++next;
            id = next++;
        }
        field.element->SetAttribute(field.key, id);
    }
    return replacements.size();
}
}  // namespace LevelObjectIDs
