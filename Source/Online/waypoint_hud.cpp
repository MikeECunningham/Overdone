// Screen-space objective pins. Only the local HUD chooses artwork and layout.
// The match state, editor labels and network marker captions stay independent.
// Apache-2.0.
#include <Online/waypoint_hud.h>
#include <Online/online.h>
#include <Online/match_score.h>
#include <Graphics/camera.h>
#include <Graphics/local_viewport.h>
#include <Main/engine.h>
#include <Objects/movementobject.h>
#include <Scripting/angelscript/ascontext.h>
#include <Scripting/angelscript/asfuncs.h>
#include <JSON/json.h>
#include <imgui.h>
#include <imgui_internal.h>
#include <algorithm>
#include <cmath>
#include <vector>

namespace WaypointHUD {
namespace {
enum Icon {
    Flag,
    FlagStand,
    FlagGoal,
    FlagRunner,
    Base,
    BaseGoal,
    DropOff,
    Sword,
    SwordRunner,
    Plant,
    BasePlant,
    Arming,
    Planted,
    Hill,
    Territory,
    Locked,
    Contested,
    Destination,
    Crown,
    Wolf,
    Bot,
    Count
};
constexpr const char* names[] = {
    "flag", "flag_stand", "flag_goal", "flag_runner", "base", "base_goal", "drop_off",
    "sword", "sword_runner", "plant", "base_plant", "arming", "planted",
    "hill", "territory", "locked", "contested", "destination", "crown", "wolf", "bot"};
static_assert(sizeof(names) / sizeof(names[0]) == Count, "Missing waypoint name");

struct Pin {
    Icon icon;
    int screen, follow, number;
    float r, progress;
    ImVec2 center;
};
std::vector<Pin> pins;

ImU32 Ink(const vec3& color, float alpha) {
    return ImGui::ColorConvertFloat4ToU32({color.x(), color.y(), color.z(), alpha});
}

// Coordinates are centered on the badge. The silhouettes use thick strokes
// and negative space so they still read in a small split-screen view.
struct Glyph {
    ImDrawList* draw;
    ImVec2 center;
    float scale;
    ImU32 paper, dark;
    ImVec2 at(float x, float y) const { return {center.x + x * scale, center.y + y * scale}; }
    void line(float x, float y, float u, float v, float width = 2) const {
        draw->AddLine(at(x, y), at(u, v), paper, width * scale);
    }
    void tri(float x, float y, float u, float v, float a, float b, ImU32 ink = 0) const {
        // ImGui extrudes its anti-alias fringe outward for clockwise vertices.
        ImVec2 p = at(u, v), q = at(a, b);
        if ((u - x) * (b - y) < (v - y) * (a - x)) std::swap(p, q);
        draw->AddTriangleFilled(at(x, y), p, q, ink ? ink : paper);
    }
    void rect(float l, float t, float r, float b) const {
        draw->AddRectFilled(at(l, t), at(r, b), paper);
    }
    void tray() const {
        rect(-8, 6, 8, 8);
        rect(-8, 3, -6, 7);
        rect(6, 3, 8, 7);
    }
    void person(float x, float y, float s) const {
        draw->AddCircleFilled(at(x, y - 6.4f * s), 2.6f * s * scale, paper, 12);
        rect(x - 2 * s, y - 3 * s, x + 2 * s, y + 3 * s);
        for (int side : {-1, 1}) {
            line(x, y - 2 * s, x + side * 6 * s, y + s, 2.5f * s);
            line(x + side * s, y + 2 * s, x + side * 3.7f * s, y + 9 * s, 2.7f * s);
        }
    }
    void sword(float x, float y, float dir, float s) const {
        auto p = [&](float u, float v) { return at(x + dir * u * s, y + v * s); };
        ImVec2 blade[] = {p(-3, -.5f), p(3.5f, -7), p(8.5f, -8.5f), p(7, -3.5f), p(.5f, 3)};
        if (dir < 0) std::reverse(blade, blade + IM_ARRAYSIZE(blade));
        draw->AddConvexPolyFilled(blade, IM_ARRAYSIZE(blade), paper);
        draw->AddLine(p(-7, -1), p(1, 7), paper, 2.4f * s * scale);
        draw->AddLine(p(-3, 3), p(-8, 8), paper, 2.8f * s * scale);
    }
    void drawIcon(Icon icon, int number) const {
        switch (icon) {
            case Flag:
            case FlagStand:
            case FlagGoal:
            case FlagRunner: {
                const bool stand = icon == FlagStand || icon == FlagGoal;
                const bool carried = icon == FlagRunner;
                const float x = carried ? 0 : -6;
                rect(x - 1, -8, x + 1, stand ? 5 : 9);
                // A forked pennant. The stand and scoring tray remain distinct.
                const float tip = carried ? 9 : 8;
                const float hem = icon == FlagGoal ? -1 : 1;
                rect(x, -7, tip - 3, hem);
                tri(tip - 3, -7, tip, -7, tip - 3, (hem - 7) / 2);
                tri(tip - 3, hem, tip - 3, (hem - 7) / 2, tip, hem);
                if (icon == FlagStand) rect(-9, 5, 6, 7);
                if (icon == FlagGoal) {
                    tray();
                    tri(-2, 1, 5, 1, 1.5f, 5);
                }
                if (carried) person(-5, 2, .72f);
                break;
            }
            case Base:
            case BaseGoal:
            case BasePlant: {
                float y = icon == Base ? -6 : 0;
                rect(-7, y + 3, 7, 8);
                for (int x : {-6, 0, 6}) rect(x - 1.55f, y, x + 1.55f, y + 4);
                draw->AddRectFilled(at(-2, 4), at(2, 8), dark, 1.4f * scale);
                if (icon == BaseGoal) {
                    rect(-1.4f, -10, 1.4f, -6);
                    tri(-5, -6, 5, -6, 0, -1);
                }
                if (icon == BasePlant) {
                    rect(-1, -10, 1, -5);
                    rect(-4, -8, 4, -6);
                    tri(-1.5f, -6, 1.5f, -6, 0, 0);
                }
                break;
            }
            case DropOff:
                rect(-1.7f, -9, 1.7f, 0);
                tri(-6, -2, 6, -2, 0, 4);
                tray();
                break;
            case Sword:
                sword(0, 0, 1, 1);
                break;
            case SwordRunner:
                person(-4, 2, .73f);
                sword(3, -2, 1, .8f);
                break;
            case Plant:
            case Arming:
            case Planted:
                rect(-1, -10, 1, -5);
                rect(-5, -6, 5, -4);
                rect(-1.6f, -4, 1.6f, 2);
                tri(-1.6f, 2, 1.6f, 2, 0, 5);
                tray();
                if (icon == Planted) {
                    for (int s : {-1, 1}) {
                        line(4 * s, 1, 9 * s, -2);
                        line(5 * s, 2, 10 * s, 2);
                    }
                } else if (icon == Arming) {
                    line(-6, -2, -4, 1);
                    line(6, -2, 4, 1);
                }
                break;
            case Hill:
                tri(-10, 6, -1, -4, 7, 6);
                tri(0, 6, 5, 0, 10, 6);
                rect(-2, -9, 0, -2);
                tri(0, -9, 6, -7, 0, -5);
                break;
            case Territory:
            case Locked:
                if (icon == Locked) {
                    draw->AddCircle(at(0, -5), 4 * scale, paper, 16, 2 * scale);
                    rect(-7, -4, 7, 7);
                    draw->AddCircleFilled(at(0, 0), 1.7f * scale, dark, 10);
                    draw->AddRectFilled(at(-1, 0), at(1, 4), dark);
                } else {
                    rect(-8, -7, 8, 2);
                    tri(-8, 2, 8, 2, 0, 10);
                }
                break;
            case Contested:
                sword(0, 0, 1, .94f);
                sword(0, 0, -1, .94f);
                break;
            case Destination:
                draw->AddCircle(at(0, 0), 8 * scale, paper, 24, 2.5f * scale);
                draw->AddCircleFilled(at(0, 0), 3 * scale, paper, 12);
                break;
            case Crown:
                tri(-10, -6, 0, 4, -7, 4);
                tri(0, -9, 7, 4, -7, 4);
                tri(10, -6, 7, 4, 0, 4);
                rect(-6, 5, 6, 7.5f);
                break;
            case Wolf:
                for (int s : {-1, 1}) {
                    tri(s * 9, -9, s * 7, 2, 0, -2);
                    tri(s * 10, 2, 0, 9, 0, -6);
                    tri(s * 6, -1, s * 2, 0, s, 2.8f, dark);
                }
                tri(-2, 5, 2, 5, 0, 7, dark);
                break;
            case Bot:
                person(0, 0, 1);
                break;
            default:
                break;
        }
        if (number > 0) {
            // The number links a territory to its score card. Keep it even
            // when the crossed swords or padlock replace the shield.
            const bool badge = icon != Territory;
            ImVec2 loc = badge ? at(9, -9) : at(0, -.5f);
            if (badge) draw->AddCircleFilled(loc, 7 * scale, paper, 16);
            const auto label = std::to_string(number);
            auto* font = ImGui::GetFont();
            float size = (number < 10 ? 15 : 11) * scale;
            auto dim = font->CalcTextSizeA(size, 1e4f, 0, label.c_str());
            draw->AddText(font, size, {loc.x - dim.x * .5f, loc.y - dim.y * .5f}, dark, label.c_str());
        }
    }
};

// Use the same local camera projection as sight markers. Only actual
// objectives and explicitly tracked enemies may pin to a screen edge.
void Draw(int screen, const vec3& point, Icon icon, const vec3& color, float progress,
          int follow, int number, int claimant, float emphasis, bool tracked, float opacity) {
    if (!GImGui || !GImGui->WithinFrameScope || icon < 0 || icon >= Count) return;
    const int views = int(Engine::Instance()->RenderedViewCount());
    if (screen < 1 || screen > views) return;
    const auto viewport = LocalViewports::ForPlayer(screen - 1, views);
    const auto size = ImGui::GetIO().DisplaySize;
    const bool bot = icon == Bot;
    const float height = size.y * (viewport.top - viewport.bottom);
    const float unit = std::max(.76f, std::min(2.5f, (height + size.y) / 1440.f));
    const float r = (bot ? 10.f : 17.f) * unit * emphasis;
    const float inset = r * 1.55f + 2;
    vec2 pixel;
    const bool locator = !bot || tracked;
    if (!ProjectToLocalScreen(screen, point, inset, pixel, !locator, locator)) return;
    const float left = viewport.left * size.x + inset, right = viewport.right * size.x - inset;
    const float top = (1 - viewport.top) * size.y + inset, bottom = (1 - viewport.bottom) * size.y - inset;
    const float ceiling = std::min(bottom, std::max(top, MatchScore::ScoreStripHeight() + inset));
    ImVec2 at(pixel.x(), size.y - pixel.y());
    ImVec2 tip(0, 1);
    if (at.x <= left + .1f)
        tip = {-1, 0};
    else if (at.x >= right - .1f)
        tip = {1, 0};
    else if (at.y <= ceiling + .1f)
        tip = {0, -1};
    if (!locator && at.y < ceiling) return;
    // Reserve a line for the remote player's name below a carrier or role.
    // Leave edge pointers on the edge even if their target is behind us.
    if (!bot && follow >= 0 && tip.y == 1 && at.y < bottom - .1f)
        at.y -= r * 1.55f + 9 * unit;
    at.y = std::max(ceiling, at.y);

    // Same-direction objectives share an edge. Fan out along that edge
    // before moving inward. Never push a marker into the next player's view.
    auto fits = [&](ImVec2 p) {
        if (p.x < left - .1f || p.x > right + .1f || p.y < ceiling - .1f || p.y > bottom + .1f) return false;
        for (const auto& other : pins) {
            if (other.screen != screen) continue;
            const float gap = (other.r + r) * 1.18f + 2;
            if (std::abs(p.x - other.center.x) < gap && std::abs(p.y - other.center.y) < gap) return false;
        }
        return true;
    };
    if (!fits(at)) {
        if (!locator) return;
        const bool horizontal = at.y <= ceiling + .1f || at.y >= bottom - .1f;
        for (int i = 0; i < 24; ++i) {
            const float distance = (i / 4 + 1) * (2.55f * r + 3) * (i % 2 ? -1 : 1);
            ImVec2 q = at;
            if ((i % 4 < 2) == horizontal)
                q.x += distance;
            else
                q.y += distance;
            if (fits(q)) {
                at = q;
                break;
            }
        }
    }
    pins.push_back({icon, screen, follow, number, r, progress, at});
    auto* draw = ImGui::GetBackgroundDrawList();
    const auto dark = IM_COL32(13, 17, 23, int(245 * opacity));
    const auto paper = IM_COL32(255, 250, 228, int(255 * opacity));
    const auto team = Ink(color, opacity);
    // A short pointer points down at a visible objective, or out of the
    // viewport when the actual point is behind or outside the camera.
    auto pointer = [&](float width, float length, ImU32 tint) {
        draw->AddTriangleFilled({at.x + (tip.x * .75f - tip.y * width) * r, at.y + (tip.y * .75f + tip.x * width) * r},
                                {at.x + (tip.x * .75f + tip.y * width) * r, at.y + (tip.y * .75f - tip.x * width) * r},
                                {at.x + tip.x * length * r, at.y + tip.y * length * r}, tint);
    };
    pointer(.62f, 1.53f, dark);
    draw->AddCircleFilled(at, r + 1.2f, dark, 28);
    pointer(.46f, 1.38f, team);
    draw->AddCircleFilled(at, r, team, 28);
    draw->AddCircleFilled(at, r * .82f, dark, 28);
    Glyph{draw, at, r / (bot ? 12.f : 13.8f), paper, dark}.drawIcon(icon, number);
    if (progress > 0) {
        const float w = r * 1.18f, y = at.y + r * .96f;
        draw->AddRectFilled({at.x - w - 1, y - 1}, {at.x + w + 1, y + r * .35f + 1}, dark, 2);
        draw->AddRectFilled({at.x - w, y}, {at.x + w, y + r * .35f}, IM_COL32(58, 64, 75, 255), 1);
        const auto fill = claimant > 0 ? Ink(Online::LobbyTeamColor(claimant), 1) : team;
        draw->AddRectFilled({at.x - w, y}, {at.x - w + 2 * w * std::min(1.f, progress), y + r * .35f}, fill, 1);
    }
}

void Objective(int screen, const vec3& point, Icon icon, const vec3& color, float progress,
               int follow, int number, int claimant, float emphasis) {
    Draw(screen, point, icon, color, progress, follow, number, claimant, std::max(.75f, std::min(1.4f, emphasis)), false, 1);
}
}  // namespace

void Attach(ASContext* context) {
    context->RegisterEnum("WaypointIcon");
    for (int i = 0; i < Count; ++i)
        context->RegisterEnumValue("WaypointIcon", (std::string("wp_") + names[i]).c_str(), i);
    context->RegisterGlobalFunction(
        "void Waypoint(int screen, const vec3 &in point, WaypointIcon icon, const vec3 &in color, "
        "float progress=0, int follow=-1, int number=0, int claimant=0, float emphasis=1)",
        asFUNCTION(Objective), asCALL_CDECL);
}

void BeginFrame() { pins.clear(); }

// A carrier or role marker already identifies this actor in this view.
bool Tracks(int screen, int player_id) {
    return std::any_of(pins.begin(), pins.end(), [=](const Pin& pin) {
        return pin.screen == screen && pin.follow == player_id;
    });
}

void DrawRosterTag(int screen, const PlayerState& seat, MovementObject& actor, bool tracked) {
    if (screen < 1 || screen > ActiveCameras::NumCameras() || (!tracked && !actor.visible)) return;
    // Keep the old close-range name tag fade. A bot waypoint must not
    // reveal an unseen opponent through terrain or across the map.
    float opacity = 1;
    if (!tracked) {
        const float range = length(actor.position - ActiveCameras::GetCamera(screen - 1)->GetPos());
        if (range >= 15) return;
        opacity = std::min(1.f, (15 - range) * .2f);
    }
    auto* net = Online::Instance();
    const int assigned = net->AssignedModeTeam(seat.object_id);
    int team = assigned > 0 ? assigned : (net->UsesLobbyTeams() ? seat.team : 1);
    if (net->IsCompetitive() && net->IsFreeForAll()) team = int(seat.player_id);
    const vec3 tint = tracked ? vec3(1, .36f, .22f) : Online::LobbyTeamColor(team);
    if (!seat.is_bot) {
        const char* name = seat.playername.c_str();
        const auto size = ImGui::CalcTextSize(name);
        vec2 pixel;
        if (!ProjectToLocalScreen(screen, actor.position + vec3(0, 1, 0), size.x * .5f + 2, pixel, true, false)) return;
        const float x = pixel.x() - size.x * .5f, y = ImGui::GetIO().DisplaySize.y - pixel.y() - size.y;
        auto* draw = ImGui::GetBackgroundDrawList();
        draw->AddText({x + 1, y + 1}, IM_COL32(0, 0, 0, int(255 * opacity)), name);
        draw->AddText({x, y}, Ink(tint, opacity), name);
        return;
    }
    Draw(screen, actor.position + vec3(0, 1.3f, 0), Bot, tint, 0, int(seat.player_id), 0, 0, tracked ? 1.2f : 1.f, tracked, opacity);
}

Json::Value Inspect() {
    Json::Value out(Json::arrayValue);
    for (const auto& pin : pins) {
        Json::Value entry;
        entry["icon"] = names[pin.icon];
        entry["screen"] = pin.screen;
        entry["follow"] = pin.follow;
        entry["number"] = pin.number;
        entry["progress"] = pin.progress;
        entry["x"] = pin.center.x;
        entry["y"] = pin.center.y;
        entry["radius"] = pin.r;
        out.append(entry);
    }
    return out;
}
}  // namespace WaypointHUD
