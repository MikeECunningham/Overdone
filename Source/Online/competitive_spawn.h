// Competitive spawn influences shared by deathmatch and capture the flag. Apache-2.0.
#pragma once
#include <Math/vec3math.h>
#include <algorithm>
#include <cmath>
#include <limits>
#include <vector>

class SceneGraph;
namespace CompetitiveSpawn {
// Walkable perimeter clamped to the authored part of the level. Returns an
// empty list and the original center when there is no connected navmesh.
std::vector<vec3> Perimeter(SceneGraph* graph, const vec3& origin, vec3& center, vec3& half_extent);

// Friendly fields attract a spawn. Any hostile field vetoes the location,
// including places covered by several friendly fields or another team's base.
struct Field { vec3 pos; float radius; bool friendly, base; bool contested = false; };
inline float HorizontalDistance(const vec3& a, const vec3& b) {
    return std::hypot(a.x() - b.x(), a.z() - b.z());
}
// A teammate in contact is not a reinforcement point, even on the far
// side of their circle. Calculate once per search, before sampling spots.
inline void MarkContestedSquadSpawns(std::vector<Field>& fields) {
    for (auto& ally : fields) {
        if (!ally.friendly || ally.base) continue;
        ally.contested = std::any_of(fields.begin(), fields.end(), [&](const Field& other) {
            return !other.friendly && !other.base &&
                   HorizontalDistance(ally.pos, other.pos) <= ally.radius + other.radius;
        });
    }
}
inline float Score(const vec3& spot, const vec3& origin, const std::vector<Field>& fields) {
    float friendly = 0, nearest_enemy = 40.f;
    for (const auto& f : fields) {
        float d = HorizontalDistance(f.pos, spot);
        if (f.contested) {
            if (d <= f.radius) return -std::numeric_limits<float>::infinity();
            continue;
        }
        if (!f.friendly) {
            if (d <= f.radius) return -std::numeric_limits<float>::infinity();
            nearest_enemy = std::min(nearest_enemy, d - f.radius);
        } else if (!f.base && distance(spot, f.pos) < 1.4f) {
            return -std::numeric_limits<float>::infinity();
        } else {
            // Preserve a preference for the contested team's perimeter even
            // after every point inside its base has been vetoed.
            float closeness = f.base ? d : std::fabs(d - 3.f);
            float attraction = 30.f - .9f * closeness;
            if (d < f.radius) attraction += f.base ? 60.f : 80.f;
            friendly = std::max(friendly, attraction);
        }
    }
    return friendly + .5f * nearest_enemy - .09f * HorizontalDistance(origin, spot);
}
}  // namespace CompetitiveSpawn
