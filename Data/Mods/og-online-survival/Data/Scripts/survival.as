// Host-run Survival level script. Apache-2.0.
#include "encounter_director.as"
#include "navigation_gap.as"

const string mod_id = "og-online-survival";
// Both presets are ordinary rulesets. Capture immutable spawn rules once,
// before either the first forecast or a restore of a partially paid order.
int boss_frequency = 5, boss_multiplier = 4;
float boss_interval = 300.0f;
int arrival_delay_ms = 20000, max_reduction = 50, tier_seconds = 18;
int fixed_waves = 0, wave_delay = 20, wave_extra = 3, sale_ms = 0;
float radius_factor = 1.0f;
bool continuous = false;
float stream_start = 0, boss_due = 0, last_cleanup = -1, stopped_at = -1;
float hud_start = 0, hud_boss = 0;
float RunSeconds() {
    return max(0.0f, (stopped_at >= 0 ? stopped_at : the_time) - stream_start);
}
int StreamTier() { return 1 + int(RunSeconds()) / tier_seconds; }
string ClockText(int seconds) {
    return "" + seconds / 60 + ":" + (seconds % 60 < 10 ? "0" : "") + seconds % 60;
}
float WaveInterval(int opponents) { return float(wave_delay + wave_extra * max(0, opponents - 1)); }
const int deployment_seconds = 4;
const float battery_break = 10.0f - deployment_seconds;
const int victory_countdown = 10;
const float finish_camera_time = 3.0f;
const float scoreboard_page_seconds = 5.0f;
const int first_armed_battery = 4;
const array<string> actors = {
    "Data/Objects/characters/rabbits/male_rabbit_1_actor.xml",
    "Data/Objects/characters/rats/rat_actor.xml",
    "Data/Objects/characters/raider_rabbit_actor.xml",
    "Data/Objects/characters/cats/cat_actor.xml",
    "Data/Objects/characters/dogs/dog_soldier_actor.xml",
    "Data/Objects/characters/wolves/male_wolf_actor.xml"
};
const array<string> weapons = {"Data/Items/flint_knife.xml", "Data/Items/staffbasic.xml",
    "Data/Items/Rapier.xml", "Data/Items/Bastard.xml"};

// Local hints, independent of the saved orders. Even a client that missed
// the countdown can build a fighter through the ordinary creation path.
array<bool> requested(actors.length(), false);
void RequestBody(int kind) {
    if (kind < 0 || kind >= int(actors.length()) || requested[kind]) return;
    requested[kind] = true;
    PreloadActorAssets(actors[kind]);
}

void RequestRemoteBodies(JSONValue pending) {
    if (!pending.isArray()) return;
    for (uint i = 0; i < pending.size(); ++i) {
        JSONValue orders = pending[int(i)]["orders"];
        if (!orders.isArray()) continue;
        for (int j = int(orders.size()) - 1; j >= 0; --j) {
            JSONValue order = orders[j];
            if (order.isArray() && order.size() > 0 && order[0].isInt()) RequestBody(order[0].asInt());
        }
    }
}

enum Phase { preparing, fighting, resting, defeated, victory, results }
Phase phase = preparing;
int battery = 1;
int launched = 0;
int wave_count = 1;
float due = 0, next_tick = 0, next_publish = 0;
float next_stage = -1;
int reservation = 0;
bool plans_changed = false;
int published_orders = 0;
int last_countdown_second = 0;
bool host_ready = false;
bool awaiting_deployment = false;
bool revival_due = false;
vec3 home;
array<int> teams, eliminated, winning_slots;
class TeamScore {
    int team, waves, kills;
    int peak_members = 0, launched = 0, last_tick_second = 0;
    float delay = 0; // During combat, the team's next deadline is due + delay.
    float last_contact = 0;
    int serial = 0; // Monotone deployment ID in the continuous mode.
    float next_mob = 0;
}
array<TeamScore@> scores;
TeamScore@ ScoreFor(int team) {
    for (uint i = 0; i < scores.length(); ++i)
        if (scores[i].team == team) return scores[i];
    TeamScore@ score = TeamScore(); score.team = team;
    scores.insertLast(score);
    return score;
}
class Raider {
    int team, slot, kind;
    int spent = 0, shields = 0;
    bool boss = false;
    int weapon = -1;
    int64 upgrades = 0;
    int squad = -1;  // First formation slot. Unique within this team and wave.
    int id = -1;  // Pending a safe spawn or reconstruction from a save.
    int spawn_attempt = 0;
    float retry_at = 0;
    float deployed_at = -1, search_elapsed = 0, next_order = 0;
    int patrol = 0;
    int staged_actor = -1, staged_weapon = -1, ticket = 0;
}
class Forecast {
    int battery, wave, team, members, seed, total;
    array<Raider@> fighters;
    // The back of the formation deploys first, including squad leaders.
    int cursor = -1, jobs = 0;
    bool equip = false;
    float last_stage = -1;
    int delay_ms = 0;

    void Queue() {
        cursor = int(fighters.length()) - 1;
        jobs = int(fighters.length());
        for (int i = cursor; i >= 0; --i) {
            RequestBody(fighters[i].kind);
            if (fighters[i].weapon >= 0) ++jobs;
        }
        // Leave the launch and its first few simulation ticks free for
        // activation and script preparation. A closer deadline can bring
        // work forward, but an extra team must never postpone it.
        if (jobs > 0) {
            float start = the_time + 0.25f;
            if (next_stage < 0 || start < next_stage) next_stage = start;
        }
    }
}
array<Forecast@> forecasts;
class Wave {
    int number;
    array<int> teams, costs;  // Per team, including actors already removed.
    array<Raider@> remaining;
}
array<Wave@> waves;
int text_id = -1, score_id = -1;
string status_text, score_text;
float status_width = 0, status_height = 0;
int status_canvas_height = 80;
int score_height = 0;
int last_result_press = -2;
float next_hud = -1.0f;
string hud_snapshot;
JSONValue hud_state;
float hud_due = 0;

class NeutralMarker {
    int screen, actor;
    bool locator;
}
array<NeutralMarker> neutral_markers;

bool IsNeutralWaveEnemy(MovementObject@ actor, int team) {
    return actor.OnTeam("survival_enemies") && actor.OnTeam("lobby_team_" + team);
}

vec3 MarkerPoint(MovementObject@ actor) {
    return actor.rigged_object().GetIKChainPos("head", 1) + vec3(0, 0.30f, 0);
}

float MarkerSize() {
    return min(20.0f, max(12.0f, GetScreenHeight() / 55.0f));
}

void UpdateNeutralMarkers() {
    neutral_markers.resize(0);
    if (hud_state["phase"].asInt() != fighting) return;
    array<int> searching = ReadNumbers(hud_state["searching"]);
    array<LobbyPlayer>@ roster = LobbyPlayers();
    for (int i = 0; i < GetNumCharacters(); ++i) {
        MovementObject@ actor = ReadCharacter(i);
        if (!actor.OnTeam("survival_enemies") || !Up(actor.GetID())) continue;
        for (uint j = 0; j < roster.length(); ++j) {
            if (!roster[j].local || roster[j].bot) continue;
            bool neutral = IsNeutralWaveEnemy(actor, roster[j].team);
            if (!neutral && searching.find(roster[j].team) < 0) continue;
            vec2 pixel;
            if (neutral && !ProjectToLocalScreen(roster[j].screen, MarkerPoint(actor), MarkerSize() * 0.5f, pixel, true)) continue;
            NeutralMarker marker;
            marker.locator = !neutral;
            marker.screen = roster[j].screen;
            marker.actor = actor.GetID();
            neutral_markers.insertLast(marker);
        }
    }
}

void DrawNeutralMarkers() {
    float size = MarkerSize();
    for (uint i = 0; i < neutral_markers.length(); ++i) {
        int id = neutral_markers[i].actor;
        if (!Up(id)) continue;
        vec2 pixel;
        bool locator = neutral_markers[i].locator;
        if (!ProjectToLocalScreen(neutral_markers[i].screen, MarkerPoint(ReadCharacterID(id)), size * 0.5f, pixel, !locator, locator)) continue;
        HUDImage@ icon = hud.AddImage();
        icon.SetImageFromPath("Data/Images/survival-neutral.png");
        if (locator) icon.color = vec4(1, 0.28f, 0.12f, 1);
        icon.position = vec3(pixel.x - size * 0.5f, pixel.y - size * 0.5f, 2);
        icon.scale = vec3(size / icon.GetWidth(), size / icon.GetHeight(), 1);
    }
}

void CountdownTick() {
    if (phase == fighting && continuous) return;
    if (phase == fighting) {
        array<string> recipients(4);
        array<int> counts(4);
        for (uint i = 0; i < teams.length(); ++i) {
            TeamScore@ score = ScoreFor(teams[i]);
            int tick = int(ceil(due + score.delay - the_time));
            if (score.launched >= wave_count || eliminated.find(score.team) >= 0 || tick < 1 || tick > 3) tick = 0;
            if (tick > 0 && tick != score.last_tick_second) {
                recipients[tick] += " " + score.team;
                ++counts[tick];
            }
            score.last_tick_second = tick;
        }
        for (int tick = 1; tick <= 3; ++tick) if (counts[tick] > 0) {
            string cue = "ohl survival countdown " + tick;
            if (counts[tick] < int(teams.length())) cue += recipients[tick];
            level.SendMessage(cue);
        }
        return;
    }
    int second = int(ceil(due - the_time));
    // The final four seconds of a battery break are the deployment phase.
    // Announce the approaching first wave just once across that transition.
    if (phase != victory && phase != preparing) second = 0;
    if (second < 1 || second > 3) second = 0;
    if (second != 0 && second != last_countdown_second)
        level.SendMessage("ohl survival countdown " + second);
    last_countdown_second = second;
}

int WavesForBattery(int number) { return fixed_waves == 0 ? DirectorWaves(number) : fixed_waves; }
string BatteryKey() { return "survival:" + GetCurrLevelRelPath() + ":battery:" + battery; }
string WaveKey(int wave) { return BatteryKey() + ":wave:" + wave; }

bool Up(int id) {
    return MovementObjectExists(id) && ReadObjectFromID(id).GetEnabled() &&
           ReadCharacterID(id).GetIntVar("knocked_out") == 0;
}

#include "freeplay_roster.as"

int SpawnOption(const string &in name, const array<int> &in options) {
    int index = LobbyGetModeSetting(mod_id + "." + name);
    return options[max(0, min(int(options.length()) - 1, index))];
}
void Init(string level_name) {
    continuous = LobbyGetModeSetting("og-online-survival.continuous") != 0;
    boss_frequency = SpawnOption("boss_frequency", {0, 2, 3, 5, 8, 10});
    boss_interval = float(60 * boss_frequency);
    boss_multiplier = SpawnOption("boss_budget", {2, 3, 4, 6, 8});
    radius_factor = 0.01f * SpawnOption("spawn_distance", {75, 100, 150});
    sale_ms = 1000 * SpawnOption("weapon_lifetime", {continuous ? 30 : 0, 0, 15, 30, 60, 90});
    arrival_delay_ms = 1000 * SpawnOption("arrival_delay", {5, 8, 12, 15, 20, 30});
    max_reduction = SpawnOption("acceleration", {0, 25, 50, 75, 80});
    tier_seconds = SpawnOption("arrival_growth", {10, 18, 30, 45, 60});
    fixed_waves = LobbyGetModeSetting("og-online-survival.waves");
    wave_delay = SpawnOption("wave_delay", {10, 15, 20, 30, 45, 60});
    wave_extra = SpawnOption("wave_extra", {0, 1, 3, 5});
    // Declare possible assets while the map is loading. No director calls,
    // rolls, actors or weapons until a real order is placed.
    for (uint i = 0; i < actors.length(); ++i) RequestBody(int(i));
    for (uint i = 0; i < weapons.length(); ++i) PreloadItemAssets(weapons[i]);
    text_id = level.CreateTextElement();
    level.GetTextElement(text_id).Create(512, 80);
    score_id = level.CreateTextElement();
    level.GetTextElement(score_id).Create(512, 512);

    PrepareFreeplayRoster(home, "Survival Team");
}

array<int> RosterTeams(const array<PlayerState> &in seats) {
    array<int> result;
    for (uint i = 0; i < seats.length(); ++i)
        if (MovementObjectExists(seats[i].avatar_id) && result.find(seats[i].team) < 0)
            result.insertLast(seats[i].team);
    return result;
}

array<int> Members(const array<PlayerState> &in seats, int team, bool only_up) {
    array<int> members;
    for (uint i = 0; i < seats.length(); ++i) {
        int id = seats[i].avatar_id;
        if (seats[i].team == team && MovementObjectExists(id) && (!only_up || Up(id))) members.insertLast(id);
    }
    return members;
}

array<int> Winners(const array<PlayerState> &in seats, const array<int> &in participants) {
    array<int> winners;
    for (uint i = 0; i < seats.length(); ++i) {
        if (participants.find(seats[i].team) >= 0 && eliminated.find(seats[i].team) < 0 &&
            MovementObjectExists(seats[i].avatar_id)) winners.insertLast(seats[i].avatar_id);
    }
    return winners;
}

string EnemyTags(int target, const array<int> &in present) {
    string tags = "survival_enemies";
    for (uint t = 0; t < present.length(); ++t)
        if (present[t] != target) tags += ",lobby_team_" + present[t];
    return tags;
}

void SetTags(int id, const string &in tags) {
    Object@ object = ReadObjectFromID(id);
    ScriptParams@ params = object.GetScriptParams();
    if (params.HasParam("Teams") && params.GetString("Teams") == tags) return;
    params.SetString("Teams", tags);
    object.UpdateScriptParams();
}

vec2 SpawnRadii(int number) {
    float growth = float(min(20, max(1, number)) - 1) / 19.0f;
    return mix(vec2(12, 20), vec2(40, 64), growth) * radius_factor;
}

// Prefer a walkable route over an assisted climb or a search at the foot
// of a tall perch, even if the latter has more space for a formation.
enum Approach { blocked, staging, crossing, walking }
Approach RouteTo(vec3 spot, vec3 anchor, vec3 &out rally, bool allow_gap = false) {
    NavPath route = GetPath(spot, anchor);
    if (allow_gap && !route.success && route.NumPoints() > 1)
        return LandingBeyondGap(route.GetPoint(route.NumPoints() - 1), spot, anchor, rally) ? crossing : blocked;
    float span = sqrt(xz_distance_squared(spot, anchor));
    float stand_off = min(6.0f, span / 3.0f);
    if (route.NumPoints() != 1) {
        if (!route.success || route.NumPoints() < 2) return blocked;
        // Stop short along the walkable route. A hidden, stationary fighter
        // should be able to let the search party pass without being discovered.
        rally = route.GetPoint(route.NumPoints() - 1);
        for (int i = route.NumPoints() - 2; i >= 0; --i) {
            vec3 previous = route.GetPoint(i);
            float leg = distance(previous, rally);
            if (leg > stand_off) {
                rally = mix(rally, previous, stand_off / leg);
                break;
            }
            stand_off -= leg;
            rally = previous;
        }
        return walking;
    }
    // Without navigation data the engine returns just the requested endpoint.
    // Check the straight approach for walls, missing ground and changes of floor.
    if (distance_squared(route.GetPoint(0), anchor) > 0.01f) return blocked;
    int steps = max(1, int(ceil(span / 2.0f)));
    vec3 previous = spot;
    rally = spot;
    for (int i = 1; i <= steps; ++i) {
        vec3 sample = mix(spot, anchor, float(i) / float(steps));
        sample.y = previous.y;
        vec3 floor = col.GetRayCollision(sample + vec3(0, 1, 0), sample - vec3(0, 2.5f, 0));
        vec3 next = floor + vec3(0, 0.8f, 0);
        if (floor == sample - vec3(0, 2.5f, 0) || abs(next.y - previous.y) > 1.3f ||
            distance_squared(col.GetRayCollision(previous, next), next) > 0.01f) return blocked;
        if (float(steps - i) * span / float(steps) >= stand_off) rally = next;
        previous = next;
    }
    return abs(previous.y - anchor.y) < 1.5f ? walking : blocked;
}

bool GroundCandidate(vec3 sample, vec3 direction, float rise, vec3 &out pos) {
    NavPoint nav = GetNavPoint(sample);
    if (nav.IsSuccess()) sample = nav.GetPoint() + vec3(0, 0.8f, 0);
    if (Online_FindSafeSpot(sample, direction, 0, pos)) return true;
    // Also try the slope below a high sample or above a low one.
    vec3 end = sample - vec3(0, rise, 0);
    vec3 floor = col.GetRayCollision(sample + vec3(0, rise, 0), end);
    return distance_squared(floor, end) >= 0.01f &&
           Online_FindSafeSpot(floor + vec3(0, 0.8f, 0), direction, 0, pos);
}

float NearestSpawnSquared(vec3 pos) {
    float nearest = 1e20f;
    for (int n = 0, count = GetNumCharacters(); n < count; ++n) {
        MovementObject@ other = ReadCharacter(n);
        if (!ReadObjectFromID(other.GetID()).GetEnabled()) continue;
        float gap = distance_squared(other.position, pos);
        if (gap < 1.0f) return 0;  // Don't place a new body inside a corpse.
        if (gap < nearest && other.GetIntVar("knocked_out") == 0) nearest = gap;
    }
    return nearest;
}

bool OutsidePlayers(const array<int> &in targets, vec3 pos, float radius_sq) {
    for (uint n = 0; n < targets.length(); ++n)
        if (xz_distance_squared(pos, ReadCharacterID(targets[n]).position) < radius_sq) return false;
    return true;
}

// Compare the final footprint after both navigation and collision snapping.
// A trail can cover considerable elevation. A valley under a spire is out.
const float approach_height = 28.0f;
const float deployment_clearance = 10.0f;
bool SameApproach(vec3 pos, vec3 anchor) {
    return abs(pos.y - anchor.y) <= approach_height;
}

// A small roof or pillar may have no navigation polygon of its own. Pick
// a reachable point at its foot on the incoming side. Do not treat the
// distant bottom of a canyon as the foot of a pillar.
bool FootOfPerch(vec3 spot, vec3 anchor, vec3 &out rally) {
    vec3 dir = normalize(vec3(spot.x - anchor.x, 0, spot.z - anchor.z));
    vec3 probe = anchor + dir * 6.0f;
    vec3 end = probe - vec3(0, approach_height, 0);
    vec3 ground = col.GetRayCollision(probe + vec3(0, 1, 0), end);
    if (ground == end || ground.y > anchor.y - 3.0f) return false;
    vec3 foot;
    if (!Online_FindSafeSpot(ground + vec3(0, 0.8f, 0), dir, 0, foot) ||
        !SameApproach(foot, anchor) || xz_distance_squared(foot, anchor) > 64.0f) return false;
    return RouteTo(spot, foot, rally) == walking;
}

// Look beyond the ordinary ring, then work back through broad, overlapping
// bands. Even on the last pass keep clear of every member of the target team.
const int spawn_passes = 8;
vec2 DeploymentBand(vec2 radii, int pass) {
    if (pass < 2) return radii;
    if (pass == 2) return vec2(radii.x, min(64.0f, radii.y + 16.0f));
    if (pass == 3) return vec2(12.0f, max(24.0f, radii.x));
    if (pass == 4) return vec2(12.0f, 36.0f);
    if (pass == 5) return vec2(deployment_clearance, 24.0f);
    if (pass == 6) return vec2(deployment_clearance, 16.0f);
    return vec2(deployment_clearance, 12.0f);
}

bool SpawnSpot(const array<int> &in targets, vec3 anchor, vec2 radii, int misses, vec3 &out pos, vec3 &out rally, uint seed, bool can_jump = true) {
    int pass = misses % spawn_passes;
    radii = DeploymentBand(radii, pass);
    float near_sq = radii.x * radii.x, far_sq = radii.y * radii.y;
    float desired = max(5.0f, radii.y * 0.30f);
    float minimum = max(3.0f, min(7.0f, radii.y * 0.16f) - float(misses / spawn_passes));
    float best = -1;
    Approach best_route = blocked;
    WaveRandom random;
    random.state = seed;
    float heading = random.Fraction() * 6.2831853f;
    for (int i = 0; i < 12; ++i) {
        float angle = heading + float(i) * 2.3999632f;
        vec3 dir(sin(angle), 0, cos(angle)), candidate, approach;
        float radius = sqrt(mix(near_sq, far_sq, random.Fraction()));
        if (!GroundCandidate(anchor + dir * radius, dir * -1.0f, approach_height, candidate) ||
            !SameApproach(candidate, anchor) || xz_distance_squared(candidate, anchor) > far_sq ||
            !OutsidePlayers(targets, candidate, near_sq)) continue;
        float clearance = NearestSpawnSquared(candidate);
        if (clearance < minimum * minimum || (best_route == walking && clearance <= best)) continue;
        Approach route = RouteTo(candidate, anchor, approach, can_jump && misses >= 3 && best_route != walking);
        if (route == blocked && best_route < crossing && misses >= 4 && FootOfPerch(candidate, anchor, approach))
            route = staging;
        if (route == blocked || route < best_route || (route == best_route && clearance <= best)) continue;
        best_route = route;
        best = clearance; pos = candidate; rally = approach;
        if (route == walking && best >= desired * desired) break;
    }
    return best_route != blocked;
}

// Each purchased escort deploys close enough to travel with the squad,
// but on distinct navigable ground outside a single weapon sweep.
bool EscortSpot(const array<int> &in targets, vec3 anchor, vec3 leader, uint seed, vec3 &out pos, vec3 &out rally) {
    WaveRandom random;
    random.state = seed;
    float keep_out = max(deployment_clearance, sqrt(xz_distance_squared(anchor, leader)) - 2.0f);
    float heading = random.Fraction() * 6.2831853f;
    for (int i = 0; i < 10; ++i) {
        float angle = heading + float(i) * 2.3999632f;
        vec3 dir(sin(angle), 0, cos(angle)), path_end;
        vec3 sample = leader + dir * (3.3f + 2.5f * random.Fraction());
        if (!GroundCandidate(sample, dir * -1.0f, 3.0f, pos) || abs(pos.y - leader.y) > 2.5f ||
            distance_squared(pos, leader) > 49.0f || !SameApproach(pos, anchor) ||
            !OutsidePlayers(targets, pos, keep_out * keep_out) || NearestSpawnSquared(pos) < 9.0f) continue;
        if (RouteTo(pos, leader, path_end) == walking && RouteTo(pos, anchor, rally) == walking) return true;
    }
    return false;
}

uint MixSeed(uint x) {
    x = (x ^ (x >> 16)) * 0x7feb352d;
    x = (x ^ (x >> 15)) * 0x846ca68b;
    return x ^ (x >> 16);
}

class WaveRandom {
    uint state;
    uint Next() { state += 0x9e3779b9; return MixSeed(state); }
    float Fraction() { return float(Next() >> 8) / 16777216.0f; }
}

uint WaveSeed(int seed, int number, int wave) { return DirectorWaveSeed(seed, number, wave); }

// A saved timer may include fighters already killed. Bound it by what
// the currency could ever buy, independently of the surviving roster.
int LongestWaveInterval(int number) {
    int left = 2147483647, count = 0;
    while (left > 0) {
        int charge = DirectorCrowding(count, 4, number);
        if (charge >= left) break;
        left -= 1 + charge;
        ++count;
    }
    return int(WaveInterval(count));
}

// The engine chooses a formation. Survival only owns its deployment and life cycle.
array<Raider@> Deployment(JSONValue units, int team) {
    array<Raider@> result;
    for (int i = 0; i < int(units.size()); ++i) {
        JSONValue unit = units[i];
        Raider@ r = Raider();
        r.team = team;
        r.slot = i;
        r.kind = unit["kind"].asInt();
        r.weapon = unit["weapon"].asInt();
        r.squad = unit["squad"].asInt();
        r.upgrades = unit["upgrades"].asInt64();
        result.insertLast(r);
    }
    return result;
}

// Attach the final, reviewed price to the fighter. A boss can spend spare
// points on knockout shields even if the AI and stat categories are disabled.
array<Raider@> Purchase(JSONValue quote, int team) {
    JSONValue units = DirectorPlanWave(quote);
    array<Raider@> roster = Deployment(units, team);
    for (int i = 0; i < int(roster.length()); ++i) {
        Raider@ r = roster[i];
        r.spent = DirectorSpend(quote, units[i], i);
        r.boss = quote["boss"].asBool();
        if (r.boss) {
            r.shields = min(8, max(0, quote["budget"].asInt() - r.spent) / 3);
            r.spent += 3 * r.shields;
        }
    }
    return roster;
}

// A mod may remove a parked object and the scene can recycle its ID.
bool Reserved(int id, int ticket, bool weapon) {
    if (id < 0 || !ObjectExists(id)) return false;
    Object@ object = ReadObjectFromID(id);
    if (object.GetEnabled() || object.GetType() != (weapon ? _item_object : _movement_object)) return false;
    ScriptParams@ params = object.GetScriptParams();
    return params.HasParam("Survival Staged") && params.GetInt("Survival Staged") != 0 &&
           params.HasParam("Survival Reservation") && params.GetInt("Survival Reservation") == ticket;
}

void DiscardPrepared(Raider@ r) {
    if (Reserved(r.staged_actor, r.ticket, false)) QueueDeleteObjectID(r.staged_actor);
    if (Reserved(r.staged_weapon, r.ticket, true)) QueueDeleteObjectID(r.staged_weapon);
    r.staged_actor = r.staged_weapon = -1;
}

void DiscardForecast(int index) {
    Forecast@ f = forecasts[index];
    for (uint i = 0; i < f.fighters.length(); ++i) DiscardPrepared(f.fighters[i]);
    forecasts.removeAt(index);
    plans_changed = true;
}

Forecast@ Formation(int number, int wave, int team, int members) {
    int seed = LobbyGetModeSetting("survival_seed");
    int total = number == battery ? wave_count : WavesForBattery(number);
    // Party size is input to a NEW quote. A join, casualty or purchase cannot
    // invalidate an order already placed or repeat a mod's decision hooks.
    for (int i = int(forecasts.length()) - 1; i >= 0; --i) {
        Forecast@ f = forecasts[i];
        if (f.team != team) continue;
        if (f.battery == number && f.wave == wave && f.seed == seed && f.total == total) return f;
        DiscardForecast(i);
    }
    Forecast@ f = Forecast();
    f.battery = number; f.wave = wave; f.team = team; f.members = members; f.seed = seed; f.total = total;
    bool boss = boss_frequency > 0 && number % boss_frequency == 0 && wave == total;
    f.fighters = Purchase(DirectorWaveQuote(mod_id, seed, number, wave, total, team, members, -1, boss, boss_multiplier), team);
    f.Queue();
    forecasts.insertLast(f);
    plans_changed = true;
    return f;
}

// Commit all teams before constructing any objects. A delayed team has its
// own clock. Its next order uses the sample when ITS current wave begins.
void PlanNextWave(const array<PlayerState> &in seats) {
    if (continuous) { PlanArrivals(seats); return; }
    bool next_battery = phase == resting || phase == victory;
    array<int> present = RosterTeams(seats);
    for (int i = int(forecasts.length()) - 1; i >= 0; --i) {
        int team = forecasts[i].team;
        if (present.find(team) < 0 || (!next_battery && (eliminated.find(team) >= 0 ||
            ScoreFor(team).launched >= wave_count || Members(seats, team, true).isEmpty())))
            DiscardForecast(i);
    }
    for (uint i = 0; i < present.length(); ++i) {
        int team = present[i];
        if (phase == fighting && teams.find(team) < 0) continue;
        if (!next_battery && eliminated.find(team) >= 0) continue;
        int count = Members(seats, team, !next_battery).length();
        if (count == 0) continue;
        if (!next_battery) count = max(count, ScoreFor(team).peak_members);
        int next_wave = next_battery ? 1 : ScoreFor(team).launched + 1;
        if (!next_battery && next_wave > wave_count) continue;
        Formation(next_battery ? battery + 1 : battery, next_wave, team, count);
    }
}

// Only simulation time controls this queue. One body OR one weapon, between
// director updates. A stalled frame never causes a burst of catch-up work.
void StageOne() {
    next_stage = -1;
    Forecast@ first;
    float deadline = 1e20f;
    int work = 0;
    for (uint i = 0; i < forecasts.length(); ++i) {
        Forecast@ f = forecasts[i];
        if (f.jobs == 0) continue;
        float when = due;
        if (phase == fighting) when = continuous ? ScoreFor(f.team).next_mob : due + ScoreFor(f.team).delay;
        if (phase == victory) when += battery_break + deployment_seconds;
        if (phase == resting) when += deployment_seconds;
        if (when <= the_time + 0.05f) continue;
        work += f.jobs;
        if (first is null || when < deadline || (when == deadline && f.last_stage < first.last_stage)) {
            @first = f;
            deadline = when;
        }
    }
    if (first is null) return;
    Raider@ r = first.fighters[first.cursor];
    if (!first.equip) r.ticket = ++reservation;
    string path = first.equip ? weapons[r.weapon] : actors[r.kind];
    // A failed preload must not hold up the rest of the line. Spawn has the
    // normal synchronous fallback, including when a save is loaded just in time.
    int id = Online_PrepareSurvivalObject(path, home);
    if (id >= 0 && ObjectExists(id))
        ReadObjectFromID(id).GetScriptParams().SetInt("Survival Reservation", r.ticket);
    if (first.equip) r.staged_weapon = id;
    else r.staged_actor = id;
    first.equip = !first.equip && r.weapon >= 0;
    if (!first.equip) --first.cursor;
    --first.jobs;
    first.last_stage = the_time;
    // Leave a margin before deployment. Short clocks can service more than
    // five objects a second, long clocks give client loaders time to catch up.
    if (work > 1) next_stage = the_time + min(1.0f, max(0.05f, (deadline - the_time - 0.5f) / work));
}

// Version-one saves only stored team and slot. Reconstruct those original
// opponents once; new snapshots store the purchases made at wave launch.
int LegacyEnemyTier() {
    if (battery < first_armed_battery) return 0;
    return min(12, 1 + (battery - first_armed_battery) / 3);
}

int LegacySpecies(int wave, int slot) {
    int tier = LegacyEnemyTier();
    int roll = (slot * 37 + wave * 17 + (battery % 100) * 29) % 100;
    if (tier >= 6 && roll >= 100 - min(16, 4 + (tier - 6) * 2)) return 5;
    if (tier >= 3 && roll >= 50 && roll < 50 + min(20, 6 + (tier - 3) * 2)) return 4;
    if (tier >= 1 && roll < min(28, 8 + tier * 2)) return 3;
    return (roll + slot) % 3;
}

int LegacyWeapon(int wave, int slot, int kind) {
    int tier = LegacyEnemyTier();
    if (tier == 0 || kind == 5) return -1;
    int roll = (slot * 47 + wave * 23 + (battery % 100) * 31) % 100;
    if (roll >= 8 + tier * 4) return -1;
    return (slot + wave + battery) % min(4, 1 + tier / 2);
}

int SquadLeader(Wave@ w, Raider@ r) {
    if (r.squad < 0) return -1;
    // Deployment is back-to-front. The highest surviving slot leads, even
    // after a save, a delayed deployment, or a kill in the middle of a wave.
    for (int j = int(w.remaining.length()) - 1; j >= 0; --j) {
        Raider@ other = w.remaining[j];
        if (other.team == r.team && other.squad == r.squad && Up(other.id))
            return other.id == r.id ? -1 : other.id;
    }
    return -1;
}

bool Spawn(Raider@ r, int wave, const array<int> &in targets, const array<int> &in present, int leader = -1) {
    if (targets.length() == 0) return false;
    int seed = wave + (r.squad < 0 ? r.slot : r.squad) + r.team + r.spawn_attempt / 2 + r.spawn_attempt / spawn_passes;
    int target = targets[seed % targets.length()];
    vec3 anchor = ReadCharacterID(target).position;
    vec3 pos, rally;
    uint placement = WaveSeed(LobbyGetModeSetting("survival_seed"), battery, wave);
    placement = MixSeed(MixSeed(placement + uint(r.team)) + uint(r.slot)) + uint(r.spawn_attempt);
    bool together = Up(leader) && EscortSpot(targets, anchor, ReadCharacterID(leader).position, placement, pos, rally);
    int kind = r.kind;
    // Only rabbits use the full launch velocity assumed by the gap probe.
    bool can_jump = kind == 0 || kind == 2;
    if (!together && !SpawnSpot(targets, anchor, SpawnRadii(continuous ? StreamTier() : battery), r.spawn_attempt, pos, rally, placement, can_jump)) return false;
    int id = r.staged_actor;
    if (!Online_DeploySurvivalObject(id, pos)) id = CreateObject(actors[kind], true);
    if (!MovementObjectExists(id)) return false;
    r.staged_actor = -1;
    r.id = id;
    r.deployed_at = the_time;
    r.next_order = the_time + 0.5f;
    Object@ o = ReadObjectFromID(id);
    o.SetTranslation(pos);
    o.SetPlayer(false);
    ScriptParams@ p = o.GetScriptParams();
    p.SetInt("Survival Kind", kind);
    p.SetInt("Survival Battery", battery);
    p.SetInt("Survival Team", r.team);
    p.SetInt("Survival Wave", wave);
    p.SetInt("Survival Slot", r.slot);
    p.SetInt("Director Spend", r.spent);
    if (r.boss) p.SetInt("Survival Boss", 1);
    DirectorInstallOrder(id, r.upgrades);
    // A wolf with zero shields bleeds out on its very first blade hit,
    // regardless of vitality. Campaign wolves carry 3–5 knockout shields.
    int shields = kind == 5 ? 3 + min(2, int(r.upgrades & 15)) : 0;
    if (r.boss) shields += 2 + r.shields;
    if (shields > 0) p.SetInt("Knockout Shield", shields);
    if (r.squad >= 0) p.SetInt("Survival Squad", r.squad);
    p.SetInt("Survival Loadout Seed", int(MixSeed(WaveSeed(LobbyGetModeSetting("survival_seed"), battery, wave) + uint(r.slot))));
    SetTags(id, EnemyTags(r.team, present));
    int weapon = r.weapon;
    if (weapon >= 0) {
        int item = r.staged_weapon;
        if (!Reserved(item, r.ticket, true) || !Online_DeploySurvivalObject(item, pos))
            item = CreateObject(weapons[weapon], true);
        r.staged_weapon = -1;
        if (ObjectExists(item)) {
            Object@ w = ReadObjectFromID(item);
            w.SetTranslation(pos);
            w.GetScriptParams().SetInt("Survival Weapon", battery);
            w.GetScriptParams().SetInt("Survival Weapon Team", r.team);
            o.AttachItem(w, _at_grip, false);
        }
    }
    bool armed = r.boss || (continuous ? StreamTier() : battery) >= first_armed_battery;
    p.SetInt("Survival Armed", armed ? 1 : 0);
    Online_FreezeSurvivalEnemy(id, armed);
    MovementObject@ mo = ReadCharacterID(id);
    if (mo.HasVar("survival_raider")) mo.SetBoolVar("survival_raider", true);
    mo.SetRotationFromFacing(normalize(vec3(anchor.x - pos.x, 0, anchor.z - pos.z)));
    if (Up(leader) && mo.HasVar("escort_id")) {
        mo.ReceiveScriptMessage("escort_me " + leader);
        return true;
    }
    vec3 sweep;
    if (SearchPoint(pos, anchor, r.search_elapsed, placement, sweep)) {
        rally = sweep;
        ++r.patrol;
    }
    SendSearchOrder(mo, rally);
    r.next_order = the_time + min(9.0f, 2.0f + 0.18f * distance(pos, rally));
    return true;
}

// Investigation starts with a broad sweep around a living player. Each
// subsequent leg samples their current area, with no outward random walk.
float SearchSpread(float seconds) {
    return mix(min(22.0f, SpawnRadii(battery).x * 0.8f), 0.8f,
               min(1.0f, max(0.0f, seconds / 75.0f)));
}

bool SearchPoint(vec3 from, vec3 center, float age, uint seed, vec3 &out goal) {
    WaveRandom random;
    random.state = MixSeed(seed ^ 0x43484b31);
    float start = random.Fraction() * 6.2831853f;
    float spread = SearchSpread(age);
    float far_sq = (spread + 1.0f) * (spread + 1.0f);
    for (int i = 0; i < 5; ++i) {
        float angle = start + float(i) * 2.3999632f;
        vec3 dir(sin(angle), 0, cos(angle)), path_end, pos;
        float radius = spread * sqrt(mix(0.16f, 1.0f, random.Fraction()));
        if (!GroundCandidate(center + dir * radius, dir * -1.0f, 3.0f, pos) ||
            !SameApproach(pos, center) || xz_distance_squared(center, pos) > far_sq ||
            (spread > 3.0f && distance_squared(from, pos) < 6.25f)) continue;
        if (RouteTo(from, pos, path_end) == walking) {
            goal = pos;
            return true;
        }
    }
    return false;
}

void SendSearchOrder(MovementObject@ mo, vec3 point) {
    if (mo.HasVar("survival_patrol_pending")) {
        mo.SetFloatVar("survival_patrol_x", point.x);
        mo.SetFloatVar("survival_patrol_y", point.y);
        mo.SetFloatVar("survival_patrol_z", point.z);
        mo.SetBoolVar("survival_patrol_pending", true);
    } else if (mo.HasFunction("vec3 GetInvestigateTargetPos()") && mo.HasFunction("void SetGoal(AIGoal)") &&
               mo.HasFunction("void SetSubGoal(AISubGoal)") && mo.HasVar("nav_target") && mo.HasVar("investigate_target_id")) {
        // Compatibility with custom minds that expose the original guard API.
        mo.Execute("nav_target = vec3(" + point.x + "," + point.y + "," + point.z + "); investigate_target_id = -1; " +
                   "SetGoal(_investigate); SetSubGoal(_investigate_urgent);");
    }
}

void Patrol(Wave@ w, Raider@ r, MovementObject@ mo, const array<PlayerState> &in seats) {
    if (the_time < r.next_order) return;
    r.next_order = the_time + 0.8f;
    if (mo.static_char || !mo.HasVar("goal")) return;
    if (mo.HasVar("survival_patrol_idle")) {
        if (!mo.GetBoolVar("survival_patrol_idle")) return;
    } else if (mo.GetIntVar("goal") != 0) return;  // Only interrupt idle custom guards.

    int leader = SquadLeader(w, r);
    if (leader >= 0 && mo.HasVar("escort_id")) {
        if (mo.GetIntVar("escort_id") != leader || mo.GetIntVar("goal") != 4)
            mo.ReceiveScriptMessage("escort_me " + leader);
        return;
    }
    array<int> targets = Members(seats, r.team, true);
    if (targets.isEmpty()) return;
    if (r.deployed_at < 0) r.deployed_at = the_time;
    uint seed = WaveSeed(LobbyGetModeSetting("survival_seed"), battery, w.number);
    seed = MixSeed(MixSeed(seed + uint(r.slot)) + uint(r.patrol++));
    vec3 center = ReadCharacterID(targets[seed % targets.length()]).position;
    vec3 waypoint;
    if (!SearchPoint(mo.position, center, r.search_elapsed + the_time - r.deployed_at, seed, waypoint)) return;
    SendSearchOrder(mo, waypoint);
    r.next_order = the_time + min(8.0f, 2.0f + 0.18f * distance(mo.position, waypoint));
}

int LowestLaunched() {
    int lowest = wave_count;
    for (uint i = 0; i < teams.length(); ++i)
        if (eliminated.find(teams[i]) < 0) lowest = min(lowest, ScoreFor(teams[i]).launched);
    return lowest;
}

void LaunchTeam(int team, int members) {
    TeamScore@ score = ScoreFor(team);
    int number = ++score.launched;
    if (number > launched) {
        launched = number;
        Online_ChallengeEncounterBegin(WaveKey(number));
        Online_CaptureEnemyDifficulty(false);
    }
    Wave@ w;
    for (uint i = 0; i < waves.length(); ++i)
        if (waves[i].number == number) { @w = waves[i]; break; }
    if (w is null) {
        @w = Wave();
        w.number = number;
        waves.insertLast(w);
    }
    w.teams.insertLast(team);
    if (number == 1) score.last_contact = the_time;
    score.peak_members = max(score.peak_members, members);
    Forecast@ f = Formation(battery, number, team, score.peak_members);
    score.delay = the_time - due + WaveInterval(f.fighters.length());
    int spent = 0;
    for (uint j = 0; j < f.fighters.length(); ++j) {
        w.remaining.insertLast(f.fighters[j]);
        spent += f.fighters[j].spent;
    }
    w.costs.insertLast(spent);
    forecasts.removeAt(forecasts.findByRef(f));
    plans_changed = true;
}

#include "wolfire_survivors.as"

void CleanupCorpses() {
    for (int i = 0; i < GetNumCharacters(); ++i) {
        MovementObject@ corpse = ReadCharacter(i);
        ScriptParams@ p = ReadObjectFromID(corpse.GetID()).GetScriptParams();
        if (!p.HasParam("Survival Corpse Battery") || corpse.GetIntVar("knocked_out") == 0) continue;
        if (continuous) {
            if (!p.HasParam("Survival Down At")) p.SetInt("Survival Down At", int(RunSeconds()));
            if (RunSeconds() - p.GetInt("Survival Down At") < 45.0f) continue;
        } else if (p.GetInt("Survival Corpse Battery") >= battery) continue;
        int partner = corpse.HasVar("tether_id") ? corpse.GetIntVar("tether_id") : -1;
        if (partner >= 0 && MovementObjectExists(partner)) continue;
        QueueDeleteObjectID(corpse.GetID());
    }
}

void CleanupGear() {
    array<int>@ items = GetObjectIDsType(_item_object);
    for (uint i = 0; i < items.length(); ++i) {
        int id = items[i];
        ScriptParams@ params = ReadObjectFromID(id).GetScriptParams();
        if (params.HasParam("Progression Issued To Slot") || !(params.HasParam("Survival Weapon") || params.HasParam("Campaign Weapon Owner"))) continue;
        const string stamp = "Survival Ground Battery";
        if (ReadItemID(id).HeldByWhom() >= 0 || ReadItemID(id).StuckInWhom() >= 0) {
            if (params.HasParam(stamp)) params.Remove(stamp);
        } else if (!params.HasParam(stamp)) {
            params.SetInt(stamp, battery);
        } else if (params.GetInt(stamp) < battery) {
            QueueDeleteObjectID(id);
        }
    }
}

void DeployDownedSeats(const array<PlayerState> &in seats) {
    for (uint i = 0; i < seats.length(); ++i) {
        int id = seats[i].avatar_id;
        if (MovementObjectExists(id) && !Up(id)) {
            array<int> allies = Members(seats, seats[i].team, true);
            if (allies.isEmpty()) continue;
            vec3 near = ReadCharacterID(allies[0]).position;
            Online_PlaceAvatar(id, Online_SafeSpotNear(near, vec3(0, 0, 1), int(i + 1)), vec3(0, 0, 1));
        }
    }
}

void ReviveAfterShop(const array<PlayerState> &in seats) {
    if (!revival_due || ProgressionShopOpen()) return;
    revival_due = false;
    if (!ProgressionShopHealingEnabled()) DeployDownedSeats(seats);
    Publish();
}

void EnterPhase(Phase next) {
    phase = next;
    level.SendMessage(phase == fighting ? "revival_open" : "revival_closed");
}

void StartBattery(const array<PlayerState> &in seats) {
    Online_CaptureEnemyDifficulty(false);
    teams = RosterTeams(seats);
    for (uint i = 0; i < teams.length(); ++i) ScoreFor(teams[i]);
    for (uint i = 0; i < scores.length(); ++i) {
        scores[i].peak_members = scores[i].launched = scores[i].last_tick_second = 0;
        scores[i].delay = 0;
    }
    eliminated.resize(0);
    waves.resize(0);
    launched = 0;
    wave_count = continuous ? 1 : WavesForBattery(battery);
    winning_slots.resize(0);
    EnterPhase(preparing);
    awaiting_deployment = !HasSurvivor(seats);
    due = the_time + deployment_seconds;
    if (battery == 1) stream_start = due;
    if (continuous) {
        Online_ChallengeEncounterBegin(BossKey(1));
        boss_due = stream_start + boss_interval;
        for (uint i = 0; i < scores.length(); ++i) scores[i].next_mob = due;
    }
    PlanNextWave(seats);
}

JSONValue Numbers(const array<int> &in nums) {
    JSONValue value(JSONarrayValue);
    for (uint i = 0; i < nums.length(); ++i) value.append(JSONValue(nums[i]));
    return value;
}
array<int> ReadNumbers(JSONValue value) {
    array<int> nums;
    for (uint i = 0; i < value.size(); ++i) nums.insertLast(value[int(i)].asInt());
    return nums;
}

bool SearchActive(TeamScore@ score) {
    return phase == fighting && eliminated.find(score.team) < 0 &&
           the_time - score.last_contact >= 45.0f;
}

// Save the director's decisions, never object IDs or the progress of local
// loaders. A new world will construct its own copies with the time available.
JSONValue PendingOrders() {
    JSONValue rows(JSONarrayValue);
    for (uint i = 0; i < forecasts.length(); ++i) {
        Forecast@ f = forecasts[i];
        JSONValue row;
        row["battery"] = JSONValue(f.battery); row["wave"] = JSONValue(f.wave);
        row["team"] = JSONValue(f.team); row["members"] = JSONValue(f.members);
        row["seed"] = JSONValue(f.seed); row["total"] = JSONValue(f.total);
        if (continuous) row["delay_ms"] = JSONValue(f.delay_ms);
        row["orders"] = JSONValue(JSONarrayValue);
        for (uint j = 0; j < f.fighters.length(); ++j) {
            Raider@ r = f.fighters[j];
            JSONValue order(JSONarrayValue);
            order.append(JSONValue(r.kind)); order.append(JSONValue(r.weapon));
            order.append(JSONValue(r.squad));
            order.append(JSONValue(int(r.upgrades))); order.append(JSONValue(int(r.upgrades >> 32)));
            order.append(JSONValue(r.spent));
            order.append(JSONValue(r.boss ? r.shields + 1 : 0));
            row["orders"].append(order);
        }
        rows.append(row);
    }
    return rows;
}

Forecast@ ReadOrder(JSONValue row, const array<int> &in present) {
    if (!row.isObject() || !row["team"].isInt() || !row["wave"].isInt() ||
        !row["battery"].isInt() || !row["total"].isInt() || !row["members"].isInt() ||
        !row["seed"].isInt() || !row["orders"].isArray() || row["orders"].size() == 0)
        return null;
    int team = row["team"].asInt();
    if (present.find(team) < 0) return null;
    for (uint i = 0; i < forecasts.length(); ++i) if (forecasts[i].team == team) return null;
    bool next = phase == victory || phase == resting;
    Forecast@ f = Forecast();
    f.team = team; f.battery = row["battery"].asInt(); f.wave = row["wave"].asInt();
    f.total = row["total"].asInt(); f.members = row["members"].asInt(); f.seed = row["seed"].asInt();
    if (f.battery != (next ? battery + 1 : battery) ||
        f.total != (next ? WavesForBattery(f.battery) : wave_count) ||
        f.wave != (next ? 1 : ScoreFor(team).launched + 1) || f.wave > f.total ||
        f.seed != LobbyGetModeSetting("survival_seed") || f.members < 1 || f.members > 4096) return null;
    if (continuous) f.delay_ms = min(arrival_delay_ms, max(1000, row["delay_ms"].asInt()));
    JSONValue orders = row["orders"];
    if (continuous && orders.size() != 1) return null;
    for (int j = 0; j < int(orders.size()); ++j) {
        JSONValue unit = orders[j];
        if (!unit.isArray() || (unit.size() != 5 && unit.size() != 7)) return null;
        for (int k = 0; k < int(unit.size()); ++k) if (!unit[k].isInt()) return null;
        Raider@ r = Raider();
        r.slot = j; r.team = team;
        if (unit.size() >= 7) {
            r.spent = max(0, unit[5].asInt());
            r.boss = unit[6].asInt() > 0;
            r.shields = max(0, min(8, unit[6].asInt() - 1));
        }
        r.kind = unit[0].asInt(); r.weapon = unit[1].asInt(); r.squad = unit[2].asInt();
        r.upgrades = int64(unit[3].asInt()) | (int64(unit[4].asInt()) << 32);
        if (r.kind < 0 || r.kind >= int(actors.length()) || r.weapon < -1 || r.weapon >= int(weapons.length()) ||
            r.squad < -1 || r.squad > j || !DirectorValid(r.upgrades, DirectorAll)) return null;
        r.upgrades = DirectorActivePlan(r.upgrades);
        f.fighters.insertLast(r);
    }
    return f;
}

// Seat IDs, original map IDs and wave slots are different namespaces. Give
// the engine a stable key for each deployed raider, including the bodies
// awaiting cleanup. Forecast reservations have no wave slot and stay orders.
string RaiderKey(int generation, int wave, int team, int slot) {
    return "survival." + generation + "." + wave + "." + team + "." + slot;
}

void RememberRaiders() {
    array<PlayerState>@ seats = GetPlayerStates();
    for (int i = 0; i < GetNumCharacters(); ++i) {
        MovementObject@ mo = ReadCharacter(i);
        int id = mo.GetID();
        ScriptParams@ p = ReadObjectFromID(id).GetScriptParams();
        if (!p.HasParam("Survival Kind") || !p.HasParam("Survival Slot") || !ReadObjectFromID(id).GetEnabled()) continue;
        int generation = p.GetInt("Survival Battery"), wave = p.GetInt("Survival Wave");
        int team = p.GetInt("Survival Team"), slot = p.GetInt("Survival Slot");
        int64 plan = DirectorCurrentOrder(id);
        int squad = p.HasParam("Survival Squad") ? p.GetInt("Survival Squad") : -1;
        int body = p.HasParam("Survival Corpse Battery") ? p.GetInt("Survival Corpse Battery") : -1;
        int down = p.HasParam("Survival Down At") ? p.GetInt("Survival Down At") : -1;
        int shields = mo.HasVar("max_ko_shield") ? mo.GetIntVar("max_ko_shield") : 0;
        int left = mo.HasVar("ko_shield") ? mo.GetIntVar("ko_shield") : 0;
        int target = -1;
        if (mo.HasVar("goal") && mo.GetIntVar("goal") == 1 && mo.HasVar("chase_target_id")) {
            int other = mo.GetIntVar("chase_target_id");
            for (uint j = 0; j < seats.length(); ++j)
                if (other >= 0 && seats[j].avatar_id == other) target = int(seats[j].id);
        }
        // Keep the spawn recipe on the actor, outside the replicated director
        // summary. The common world pass owns vitals, facing and real weapons.
        p.SetString("Session Actor", RaiderKey(generation, wave, team, slot));
        p.SetString("Session Spawn", "" + p.GetInt("Survival Kind") + " " + p.GetInt("Director Spend") +
                    " " + int(plan) + " " + int(plan >> 32) + " " + int(p.HasParam("Survival Boss") ? 1 : 0) +
                    " " + squad + " " + p.GetInt("Survival Loadout Seed") + " " + shields + " " + left +
                    " " + body + " " + down + " " + mo.position.x + " " + mo.position.y + " " + mo.position.z +
                    " " + target + " " + (p.HasParam("Survival Armed") ? p.GetInt("Survival Armed") : 0));
    }
}

void RestoreRaider(const string &in msg) {
    if (!Online_IsHosting() || !SessionResumingGameplay()) return;
    array<string>@ fields = msg.split(" ");
    if (fields.length() != 18) return;
    array<string>@ key = fields[1].split(".");
    if (key.length() != 5 || key[0] != "survival") return;
    int generation = atoi(key[1]), wave = atoi(key[2]), team = atoi(key[3]), slot = atoi(key[4]);
    int kind = atoi(fields[2]), spent = atoi(fields[3]), squad = atoi(fields[7]);
    int64 plan = int64(uint(atoi(fields[4]))) | (int64(atoi(fields[5])) << 32);
    bool boss = atoi(fields[6]) == 1;
    int shields = atoi(fields[9]), left = atoi(fields[10]);
    int body = atoi(fields[11]), down = atoi(fields[12]), target = atoi(fields[16]);
    vec3 pos(atof(fields[13]), atof(fields[14]), atof(fields[15]));
    if (generation < 1 || generation > 1000000 || wave < 1 || wave > 7 || slot < 0 ||
        fields[1] != RaiderKey(generation, wave, team, slot) || kind < 0 || kind >= int(actors.length()) ||
        !DirectorValid(plan, DirectorAll) || !(length_squared(pos) <= 3.0e12f)) return;
    // Never read an asset path or an instruction from the card. Materialise
    // only the species in the mode's own table, without a fresh loadout roll.
    int id = CreateObject(actors[kind], true);
    if (!MovementObjectExists(id)) return;
    Object@ o = ReadObjectFromID(id);
    o.SetTranslation(pos);
    o.SetPlayer(false);
    ScriptParams@ p = o.GetScriptParams();
    p.SetString("Session Actor", fields[1]);
    p.SetString("Session Spawn", msg.substr(15 + fields[1].length()));
    p.SetInt("Survival Kind", kind);
    p.SetInt("Survival Battery", generation);
    p.SetInt("Survival Team", team);
    p.SetInt("Survival Wave", wave);
    p.SetInt("Survival Slot", slot);
    p.SetInt("Director Spend", max(0, spent));
    p.SetInt("Survival Loadout Seed", atoi(fields[8]));
    if (boss) p.SetInt("Survival Boss", 1);
    if (squad >= 0) p.SetInt("Survival Squad", squad);
    if (body >= 0) p.SetInt("Survival Corpse Battery", body);
    if (down >= 0) p.SetInt("Survival Down At", down);
    shields = min(1000, max(0, shields));
    if (shields > 0) p.SetInt("Knockout Shield", shields);
    DirectorInstallOrder(id, plan);
    SetTags(id, EnemyTags(team, RosterTeams(GetPlayerStates())));
    bool armed = atoi(fields[17]) == 1;
    p.SetInt("Survival Armed", armed ? 1 : 0);
    Online_FreezeSurvivalEnemy(id, armed);
    MovementObject@ mo = ReadCharacterID(id);
    if (mo.HasVar("survival_raider")) mo.SetBoolVar("survival_raider", true);
    if (mo.HasVar("max_ko_shield")) mo.SetIntVar("max_ko_shield", shields);
    if (mo.HasVar("ko_shield")) mo.SetIntVar("ko_shield", min(shields, max(0, left)));
    if (body < 0 && target >= 0) p.SetInt("Survival Resume Target", target);
}

// A save can happen between regular publications. Capture both the latest
// deadline and any refits, even if the character update is pending.
void BeforeSessionSave() {
    if (Online_IsHosting() && host_ready) {
        RememberRaiders();
        Publish();
    }
}

void Publish() {
    int total_kills = 0;
    for(uint i=0; i<scores.length(); ++i) total_kills += scores[i].kills;
    string milestone = continuous ? "Wolfire Survivors  " + ClockText(int(RunSeconds())) : "Battery " + battery;
    LobbyMatchResult(milestone + "   /   " + total_kills + " enemies defeated");
    JSON json;
    JSONValue s;
    s["map"] = JSONValue(GetCurrLevelRelPath());
    s["continuous"] = JSONValue(continuous);
    if (continuous || sale_ms > 0) s["elapsed"] = JSONValue(RunSeconds());
    if (continuous) {
        s["boss_in"] = JSONValue(max(0.0f, boss_due - the_time));
    }
    s["home"] = JSONValue(JSONarrayValue);
    s["home"].append(JSONValue(home.x)); s["home"].append(JSONValue(home.y)); s["home"].append(JSONValue(home.z));
    s["phase"] = JSONValue(int(phase)); s["battery"] = JSONValue(battery); s["launched"] = JSONValue(launched);
    s["wait"] = JSONValue(max(0, int(ceil(due - the_time))));
    s["teams"] = Numbers(teams); s["eliminated"] = Numbers(eliminated);
    s["revive_after_shop"] = JSONValue(revival_due);
    if (awaiting_deployment) s["deploying"] = JSONValue(true);
    if (phase == victory || phase == resting) s["winners"] = Numbers(winning_slots);
    s["searching"] = JSONValue(JSONarrayValue);
    s["scores"] = JSONValue(JSONarrayValue);
    for (uint i = 0; i < scores.length(); ++i) {
        JSONValue row;
        row["team"] = JSONValue(scores[i].team);
        row["waves"] = JSONValue(scores[i].waves);
        if (continuous) {
            row["serial"] = JSONValue(scores[i].serial);
            row["mob_in"] = JSONValue(max(0.0f, scores[i].next_mob - the_time));
        }
        row["kills"] = JSONValue(scores[i].kills);
        int foes = 0, waiting = 0;
        for (uint w = 0; w < waves.length(); ++w) {
            for (uint r = 0; r < waves[w].remaining.length(); ++r) {
                Raider@ unit = waves[w].remaining[r];
                if (unit.team != scores[i].team) continue;
                ++foes;
                if (unit.boss) row["boss"] = JSONValue(true);
                if (unit.id < 0 && unit.spawn_attempt >= 2 * spawn_passes) ++waiting;
            }
        }
        row["enemies"] = JSONValue(foes);
        if (waiting > 0 && waiting == foes) row["need_space"] = JSONValue(true);
        if (SearchActive(scores[i])) s["searching"].append(JSONValue(scores[i].team));
        row["idle_seconds"] = JSONValue(max(0.0f, the_time - scores[i].last_contact));
        row["launched"] = JSONValue(scores[i].launched);
        row["delay"] = JSONValue(scores[i].delay);
        row["peak_members"] = JSONValue(scores[i].peak_members);
        s["scores"].append(row);
    }
    s["waves"] = JSONValue(JSONarrayValue);
    int orders = DirectorRevision();
    bool refits = published_orders != orders;
    int enemies = 0;
    for (uint i = 0; i < waves.length(); ++i) {
        Wave@ w = waves[i];
        JSONValue row;
        row["number"] = JSONValue(w.number); row["teams"] = Numbers(w.teams);
        if (!continuous) row["costs"] = Numbers(w.costs);
        row["remaining"] = JSONValue(JSONarrayValue);
        row["patrol"] = JSONValue(JSONarrayValue);
        for (uint j = 0; j < w.remaining.length(); ++j) {
            Raider@ unit = w.remaining[j];
            if (refits && unit.id >= 0) unit.upgrades = DirectorCurrentOrder(unit.id, unit.upgrades);
            JSONValue pair(JSONarrayValue);
            pair.append(JSONValue(unit.team)); pair.append(JSONValue(unit.slot));
            pair.append(JSONValue(unit.kind)); pair.append(JSONValue(unit.weapon));
            pair.append(JSONValue(int(unit.upgrades)));
            pair.append(JSONValue(unit.squad));
            pair.append(JSONValue(int(unit.upgrades >> 32)));
            pair.append(JSONValue(unit.spent));
            pair.append(JSONValue(unit.boss ? unit.shields + 1 : 0));
            row["remaining"].append(pair);
            JSONValue patrol(JSONarrayValue);
            patrol.append(JSONValue(unit.patrol));
            patrol.append(JSONValue(min(75.0f, unit.search_elapsed + (unit.deployed_at < 0 ? 0.0f : the_time - unit.deployed_at))));
            row["patrol"].append(patrol);
            ++enemies;
        }
        s["waves"].append(row);
    }
    s["enemies"] = JSONValue(enemies); s["wave_count"] = JSONValue(wave_count);
    if (!forecasts.isEmpty()) s["pending"] = PendingOrders();
    json.getRoot() = s;
    bool saved = SessionSetModData(mod_id, json.writeString());
    if (!saved && !forecasts.isEmpty()) {
        // Preserve the active fight if a very large modded lineup would push
        // this publication over the session data limit.
        s["pending"] = JSONValue(JSONarrayValue);
        json.getRoot() = s;
        saved = SessionSetModData(mod_id, json.writeString());
        if (saved) Log(warning, "Survival orders exceed session size. Upcoming wave will be replanned on load.");
    }
    if (saved) { published_orders = orders; plans_changed = false; }
    next_publish = the_time + 3.0f;
}

// Saves recreate only the remaining formation slots. A promoted guest already
// owns a copy of the surviving fighters; adopt those actors by their wave tags.
bool Restore(JSONValue s, const array<PlayerState> &in seats) {
    if (!s["map"].isString() || s["map"].asString() != GetCurrLevelRelPath() ||
        !s["battery"].isInt() || s["battery"].asInt() < 1 || s["battery"].asInt() > 1000000 ||
        !s["phase"].isInt() || s["phase"].asInt() < preparing || s["phase"].asInt() > results ||
        !s["waves"].isArray() || s["waves"].size() > 7) return false;
    if (continuous != (s["continuous"].isBool() && s["continuous"].asBool())) return false;
    if (continuous && (s["waves"].size() > 1 || s["phase"].asInt() == resting || s["phase"].asInt() == victory))
        return false;
    battery = s["battery"].asInt(); launched = min(7, max(0, s["launched"].asInt()));
    // A pre-rebalance save may already be fighting a longer battery.
    wave_count = continuous ? 1 : WavesForBattery(battery);
    if (launched > 0) {
        if (s["wave_count"].isInt()) wave_count = s["wave_count"].asInt();
        wave_count = min(7, max(launched, wave_count));
    }
    if (s["home"].isArray() && s["home"].size() == 3)
        home = vec3(s["home"][0].asFloat(), s["home"][1].asFloat(), s["home"][2].asFloat());
    EnterPhase(Phase(s["phase"].asInt()));
    revival_due = s["revive_after_shop"].isBool() ? s["revive_after_shop"].asBool() :
                  phase == resting || phase == preparing;
    int max_wait = phase == resting ? int(battery_break) + max(0, ProgressionSurvivalShopSeconds()) : LongestWaveInterval(battery);
    if (phase == victory) max_wait = victory_countdown;
    due = the_time + min(max_wait, max(0, s["wait"].asInt()));
    if (continuous || sale_ms > 0)
        stream_start = phase == preparing && battery == 1 ? due : the_time - max(0.0f, s["elapsed"].asFloat());
    if (continuous) {
        boss_due = phase == preparing ? due + boss_interval : the_time + min(boss_interval, max(0.0f, s["boss_in"].asFloat()));
        if (phase == defeated || phase == results) stopped_at = the_time;
    }
    teams = ReadNumbers(s["teams"]); eliminated = ReadNumbers(s["eliminated"]);
    // If a snapshot was published before seat assignment, use the deployed
    // roster. An empty team list would immediately end a fresh battery.
    if (phase == preparing && teams.length() == 0) teams = RosterTeams(seats);
    winning_slots = ReadNumbers(s["winners"]);
    if ((phase == victory || phase == resting) && !s["winners"].isArray()) {
        // Older intermissions only saved team IDs. Include surviving avatars
        // even if the host has already reassigned their slot to a new team.
        array<int> winners = Winners(seats, teams);
        for (uint i = 0; i < seats.length(); ++i)
            if (Up(seats[i].avatar_id) || winners.find(seats[i].avatar_id) >= 0)
                winning_slots.insertLast(int(seats[i].id));
    }
    awaiting_deployment = phase == preparing && s["deploying"].isBool() && s["deploying"].asBool();
    scores.resize(0);
    // Older saves stored only the single wave counter and its shared deadline.
    for (uint i = 0; i < teams.length(); ++i) ScoreFor(teams[i]).launched = launched;
    if (s["scores"].isArray()) {
        for (uint i = 0; i < s["scores"].size(); ++i) {
            JSONValue row = s["scores"][int(i)];
            int team = row["team"].asInt();
            if (team <= 0 || team > 4096) continue;
            TeamScore@ score = ScoreFor(team);
            score.launched = row["launched"].isInt() ? min(launched,max(0,row["launched"].asInt())) : launched;
            score.delay = min(float(max_wait), max(0.0f,row["delay"].asFloat()));
            score.last_contact = the_time - min(45.0f, max(0.0f, row["idle_seconds"].asFloat()));
            score.waves = max(0, row["waves"].asInt());
            if (continuous) {
                score.serial = max(0, row["serial"].asInt());
                score.next_mob = the_time + min(0.001f * arrival_delay_ms, max(0.0f, row["mob_in"].asFloat()));
            }
            score.kills = max(0, row["kills"].asInt());
            score.peak_members = min(4096, max(0, row["peak_members"].asInt()));
        }
    }
    for (uint i = 0; i < teams.length(); ++i) {
        TeamScore@ score = ScoreFor(teams[i]);
        if (score.peak_members == 0 && launched > 0)
            score.peak_members = int(Members(seats, teams[i], false).length());
    }
    waves.resize(0);
    for (uint i = 0; i < s["waves"].size(); ++i) {
        JSONValue row = s["waves"][int(i)];
        Wave@ w = Wave(); w.number = row["number"].asInt(); w.teams = ReadNumbers(row["teams"]);
        w.costs = ReadNumbers(row["costs"]);
        for (uint j = 0; j < row["remaining"].size(); ++j) {
            JSONValue pair = row["remaining"][int(j)];
            Raider@ r = Raider(); r.team = pair[0].asInt(); r.slot = pair[1].asInt();
            if (pair.size() >= 4 && pair[2].isInt() && pair[3].isInt() &&
                pair[2].asInt() >= 0 && pair[2].asInt() < int(actors.length()) &&
                pair[3].asInt() >= -1 && pair[3].asInt() < int(weapons.length())) {
                r.kind = pair[2].asInt(); r.weapon = pair[3].asInt();
                if (pair.size() >= 5 && pair[4].isInt()) {
                    int old = max(0, pair[4].asInt());
                    // Old saves used three single-purchase bits. Each granted
                    // the equivalent of the full training track(s).
                    int drills = ((old & (1<<28)) != 0 ? 5 : 0)
                               | ((old & (1<<29)) != 0 ? (5<<3) | (5<<6) : 0)
                               | ((old & (1<<30)) != 0 ? (5<<9) | (5<<12) : 0);
                    if (pair.size() >= 7 && pair[6].isInt()) drills = pair[6].asInt() & 32767;
                    r.upgrades = int64(old & 0x3fffffff) | (int64(drills) << 32);
                    r.upgrades = DirectorValid(r.upgrades, DirectorAll) ? DirectorActivePlan(r.upgrades) : 0;
                }
                if (pair.size() >= 6 && pair[5].isInt() && pair[5].asInt() >= 0 &&
                    pair[5].asInt() <= r.slot)
                    r.squad = pair[5].asInt();
            } else {
                r.kind = LegacySpecies(w.number, r.slot);
                r.weapon = LegacyWeapon(w.number, r.slot, r.kind);
            }
            if (pair.size() >= 9 && pair[7].isInt() && pair[8].isInt()) {
                r.spent = max(0, pair[7].asInt());
                r.boss = pair[8].asInt() > 0;
                r.shields = max(0, min(8, pair[8].asInt() - 1));
            }
            if (row["patrol"].isArray() && j < row["patrol"].size()) {
                JSONValue patrol = row["patrol"][int(j)];
                if (patrol.isArray() && patrol.size() >= 2) {
                    r.patrol = max(0, patrol[0].asInt());
                    if (patrol[1].asFloat() >= 0)
                        r.search_elapsed = min(75.0f, patrol[1].asFloat());
                }
            }
            w.remaining.insertLast(r);
        }
        waves.insertLast(w);
    }
    for (int i = 0; i < GetNumCharacters(); ++i) {
        MovementObject@ mo = ReadCharacter(i);
        ScriptParams@ p = ReadObjectFromID(mo.GetID()).GetScriptParams();
        if (p.HasParam("Survival Staged") && p.GetInt("Survival Staged") != 0) {
            QueueDeleteObjectID(mo.GetID());
            continue;
        }
        if (!p.HasParam("Survival Slot")) continue;
        bool adopted = false;
        // A save can fall between a fatal hit and the director retiring
        // its slot. Let the normal retirement pass count that kill once.
        bool current = p.HasParam("Survival Battery") && p.GetInt("Survival Battery") == battery &&
                       (Up(mo.GetID()) || (p.HasParam("Session Actor") && !p.HasParam("Survival Corpse Battery")));
        for (uint j = 0; current && j < waves.length(); ++j) {
            if (waves[j].number != p.GetInt("Survival Wave")) continue;
            for (uint k = 0; k < waves[j].remaining.length(); ++k) {
                Raider@ r = waves[j].remaining[k];
                if (r.team == p.GetInt("Survival Team") && r.slot == p.GetInt("Survival Slot") && r.id < 0) {
                    r.id = mo.GetID();
                    r.deployed_at = the_time;
                    p.SetInt("Survival Kind", r.kind);
                    if (p.HasParam("Survival Resume Target")) {
                        int target = p.GetInt("Survival Resume Target");
                        p.Remove("Survival Resume Target");
                        for (uint m = 0; m < seats.length(); ++m) {
                            if (int(seats[m].id) == target && seats[m].team == r.team &&
                                Up(seats[m].avatar_id) && mo.HasVar("chase_target_id"))
                                mo.Execute("Notice(" + seats[m].avatar_id + ");");
                        }
                    }
                    p.SetInt("Director Spend", r.spent);
                    if (r.boss) p.SetInt("Survival Boss", 1);
                    DirectorInstallOrder(r.id, r.upgrades);
                    adopted = true;
                    break;
                }
            }
        }
        if (!adopted && !Up(mo.GetID()) && p.HasParam("Survival Battery")) {
            if (!p.HasParam("Survival Corpse Battery")) p.SetInt("Survival Corpse Battery", p.GetInt("Survival Battery"));
        } else if (!adopted) QueueDeleteObjectID(mo.GetID());
    }
    array<int>@ items = GetObjectIDsType(_item_object);
    for (uint i = 0; i < items.length(); ++i) {
        ScriptParams@ p = ReadObjectFromID(items[i]).GetScriptParams();
        if (p.HasParam("Survival Staged") && p.GetInt("Survival Staged") != 0) QueueDeleteObjectID(items[i]);
    }
    forecasts.resize(0);
    next_stage = -1;
    if (phase != defeated && phase != results) {
        JSONValue pending = s["pending"];
        if (pending.isArray()) {
            array<int> present = RosterTeams(seats);
            for (int i = 0; i < int(pending.size()); ++i) {
                Forecast@ f = ReadOrder(pending[i], present);
                if (f is null) continue;
                f.Queue();
                forecasts.insertLast(f);
            }
        }
        PlanNextWave(seats);
    }
    return true;
}

void BeginDefeat() {
    while (!forecasts.isEmpty()) DiscardForecast(int(forecasts.length()) - 1);
    if (continuous) {
        stopped_at = the_time;
        Online_ChallengeEncounterWipe(BossKey(MostBossesDefeated() + 1));
    } else Online_ChallengeEncounterWipe(WaveKey(waves.length() == 0 ? max(1, launched) : waves[0].number));
    eliminated = teams;
    // Hold the final living opponents in the scene during the death camera.
    // Pending formation slots never entered the fight.
    for (uint i = 0; i < waves.length(); ++i) {
        Wave@ w = waves[i];
        for (int j = int(w.remaining.length()) - 1; j >= 0; --j) {
            Raider@ r = w.remaining[j];
            if (Up(r.id)) continue;
            DiscardPrepared(r);
            if (MovementObjectExists(r.id) && ReadCharacterID(r.id).GetIntVar("knocked_out") != 0)
                ++ScoreFor(r.team).kills;
            w.remaining.removeAt(j);
        }
    }
    EnterPhase(defeated); due = the_time + finish_camera_time;
    Publish();
    SessionFinishSurvivalRun();
}

bool HasSurvivor(const array<PlayerState> &in seats) {
    for (uint i = 0; i < seats.length(); ++i) {
        if (!Up(seats[i].avatar_id)) continue;
        if (phase == victory || phase == resting) {
            if (winning_slots.find(int(seats[i].id)) >= 0) return true;
        } else if (teams.find(seats[i].team) >= 0 && eliminated.find(seats[i].team) < 0) {
            return true;
        }
    }
    return false;
}

void Fight(const array<PlayerState> &in seats) {
    bool changed = false;
    array<int> present = RosterTeams(seats);
    // Newly joined teams enter with the next wave. Keep eliminated teams in
    // the original roster so switching seats cannot re-enter this battery.
    int entry_wave = continuous ? 0 : LowestLaunched();
    if (entry_wave < wave_count) for (uint i = 0; i < present.length(); ++i)
        if (teams.find(present[i]) < 0 && Members(seats, present[i], true).length() > 0) {
            teams.insertLast(present[i]);
            ScoreFor(present[i]).launched = entry_wave;
            ScoreFor(present[i]).delay = 0;
            ScoreFor(present[i]).next_mob = the_time;
            changed = true;
        }
    for (uint i = 0; i < teams.length(); ++i)
        if (eliminated.find(teams[i]) < 0 && Members(seats, teams[i], true).length() == 0) {
            eliminated.insertLast(teams[i]); changed = true;
        }

    if (eliminated.length() == teams.length()) {
        BeginDefeat();
        return;
    }
    int lowest = 0;
    if (continuous) {
        if (AdvanceArrivals(seats)) changed = true;
        if (last_cleanup < 0 || the_time - last_cleanup >= 2.0f) {
            CleanupCorpses();
            last_cleanup = the_time;
        }
    } else {
        float next_delay = 1e20f;
        for (uint i = 0; i < teams.length(); ++i) {
            int team = teams[i];
            TeamScore@ score = ScoreFor(team);
            if (eliminated.find(team) >= 0 || score.launched >= wave_count) continue;
            if (the_time >= due + score.delay) {
                LaunchTeam(team, Members(seats, team, true).length());
                changed = true;
            }
            if (score.launched < wave_count) next_delay = min(next_delay, score.delay);
        }
        if (next_delay < 1e20f && next_delay != 0) {
            due += next_delay;
            for (uint i = 0; i < scores.length(); ++i)
                scores[i].delay = max(0.0f, scores[i].delay - next_delay);
        }
        lowest = LowestLaunched();
    }
    bool boss_milestone = false;
    int spawn_budget = 3;
    bool built_actor = false;  // a short countdown or a new seat can leave some bodies unprepared
    for (int i = int(waves.length()) - 1; i >= 0; --i) {
        Wave@ w = waves[i];
        for (int j = int(w.remaining.length()) - 1; j >= 0; --j) {
            Raider@ r = w.remaining[j];
            if (eliminated.find(r.team) >= 0) {
                DiscardPrepared(r);
                if (MovementObjectExists(r.id)) QueueDeleteObjectID(r.id);
            } else if (r.id < 0) {
                if (spawn_budget > 0 && the_time >= r.retry_at) {
                    bool cold = !Reserved(r.staged_actor, r.ticket, false);
                    if (cold && built_actor) continue;
                    if (cold) r.staged_actor = -1;
                    --spawn_budget;
                    if (!Spawn(r, w.number, Members(seats, r.team, true), present, SquadLeader(w, r))) {
                        ++r.spawn_attempt;
                        r.retry_at = the_time + 0.6f;
                    } else if (cold) built_actor = true;
                }
                continue;
            } else if (Up(r.id)) {
                MovementObject@ foe = ReadCharacterID(r.id);
                if (foe.HasVar("last_damaged_time") && foe.HasVar("time") &&
                    foe.GetFloatVar("time") - foe.GetFloatVar("last_damaged_time") < 0.5f &&
                    foe.HasVar("attacked_by_id") && Members(seats, r.team, false).find(foe.GetIntVar("attacked_by_id")) >= 0)
                    ScoreFor(r.team).last_contact = the_time;
                if (foe.HasVar("state") && foe.GetIntVar("state") == 2 && foe.HasVar("target_id") &&
                    Members(seats, r.team, true).find(foe.GetIntVar("target_id")) >= 0)
                    ScoreFor(r.team).last_contact = the_time;
                SetTags(r.id, EnemyTags(r.team, present));
                Patrol(w, r, foe, seats);
                continue;
            } else if (MovementObjectExists(r.id)) {
                ScriptParams@ corpse = ReadObjectFromID(r.id).GetScriptParams();
                corpse.SetInt("Survival Corpse Battery", battery);
                if (continuous) corpse.SetInt("Survival Down At", int(RunSeconds()));
            }
            // Both sides can fall in the same tick. Count the opponent even
            // when its team has just been eliminated and its cohort despawns.
            if (MovementObjectExists(r.id) && ReadCharacterID(r.id).GetIntVar("knocked_out") != 0) {
                TeamScore@ score = ScoreFor(r.team);
                ++score.kills;
                if (r.boss && eliminated.find(r.team) < 0)
                    ProgressionBossChest(r.team, continuous ? score.waves + 1 : battery);
                if (continuous && r.boss && eliminated.find(r.team) < 0) {
                    bool first_clear = score.waves == MostBossesDefeated();
                    ++score.waves;
                    if (first_clear) {
                        string key = BossKey(score.waves);
                        Online_ChallengeEncounterWin(key);
                        Online_ChallengeCompletion(key);
                        Online_ChallengeEncounterBegin(BossKey(score.waves + 1));
                        boss_milestone = true;
                    }
                }
                score.last_contact = the_time;
            }
            w.remaining.removeAt(j); changed = true;
            if (!continuous && eliminated.find(r.team) < 0) {
                bool team_clear = true;
                for (uint k = 0; k < w.remaining.length(); ++k)
                    if (w.remaining[k].team == r.team) { team_clear = false; break; }
                if (team_clear) {
                    ++ScoreFor(r.team).waves;
                    int index = w.teams.find(r.team);
                    int spent = index >= 0 && index < int(w.costs.length()) ? w.costs[index] : 0;
                    ProgressionSurvivalClear(battery, w.number, Members(seats, r.team, false), spent);
                }
            }
        }
        if (!continuous && w.remaining.length() == 0 && lowest >= w.number) {
            array<int> winners = Winners(seats, w.teams);
            if (winners.length() > 0) {
                string key = WaveKey(w.number);
                Online_ChallengeEncounterWin(key);
            }
            waves.removeAt(i); changed = true;
        }
    }
    // Use the same post-contact snapshot for the host sight table and
    // the waypoint HUD. Never reveal other teams' peaceful formations.
    for (uint s = 0; s < seats.length(); ++s) {
        int viewer = seats[s].avatar_id;
        if (!Up(viewer)) continue;
        int team = seats[s].team;
        if (!SearchActive(ScoreFor(team))) continue;
        for (uint i = 0; i < waves.length(); ++i) {
            Wave@ wave = waves[i];
            for (uint j = 0; j < wave.remaining.length(); ++j) {
                Raider@ enemy = wave.remaining[j];
                if (enemy.team == team && Up(enemy.id)) Online_ObserveBotTarget(viewer, enemy.id);
            }
        }
    }
    if (!continuous && lowest == wave_count && waves.length() == 0) {
        Online_ChallengeCompletion(BatteryKey());
        array<int> survivors = Winners(seats, teams);
        for (uint i = 0; i < seats.length(); ++i)
            if (survivors.find(seats[i].avatar_id) >= 0) winning_slots.insertLast(int(seats[i].id));
        EnterPhase(victory); due = the_time + victory_countdown;
        level.SendMessage("ohl survival battery_complete");
        changed = true;
    }
    if (changed) PlanNextWave(seats);
    if (changed || plans_changed || the_time >= next_publish || published_orders != DirectorRevision()) Publish();
    if (phase == victory || boss_milestone) SessionAutosave();
}

void Update(int is_paused) {
    if (Online_IsHosting() && phase == results && score_text != "") {
        array<MousePress>@ presses = GetRawMouseInputs();
        int newest = presses.length() == 0 ? -1 : int(presses[presses.length() - 1].s_id);
        bool clicked = last_result_press != -2 && newest >= 0 && last_result_press != newest;
        last_result_press = newest;
        int input = LobbyGetHostInputID();
        if (input >= 0 && is_paused == 0 && !PlayerMenuHasFocus(input)) {
            bool keyboard = GetLocalPlayerIndexForInputID(input) == GetLocalKeyboardPlayerIndex();
            if (keyboard && clicked) {
                MouseButton button = presses[presses.length() - 1].button;
                if (button == MouseButton::LEFT) { Online_RetrySurvivalRun(); return; }
                if (button == MouseButton::RIGHT) { Online_EndSurvivalRun(); return; }
            } else if (!keyboard) {
                if (GetInputPressed(input, "menu_return")) { Online_RetrySurvivalRun(); return; }
                if (GetInputPressed(input, "menu_cancel")) { Online_EndSurvivalRun(); return; }
            }
        }
    }
    if (is_paused != 0) return;
    if (the_time < next_tick) {
        if (host_ready && next_stage >= 0 && the_time >= next_stage && Online_IsHosting()) StageOne();
        return;
    }
    next_tick = the_time + 0.2f;
    if (the_time >= next_hud) {
        next_hud = the_time + 0.5f;
        UpdateStatusText();
    }
    UpdateNeutralMarkers();
    if (!Online_IsHosting()) { host_ready = false; return; }

    array<PlayerState>@ seats = GetPlayerStates();
    if (!host_ready) {
        if (seats.length() == 0 || SessionResumingGameplay()) return;
        for (uint i = 0; i < seats.length(); ++i) if (!MovementObjectExists(seats[i].avatar_id)) return;
        host_ready = true;
        JSON json; json.parseString(SessionGetModData(mod_id));
        if (!Restore(json.getRoot(), seats)) {
            ProgressionArenaLoadouts();
            StartBattery(seats); Publish(); SessionAutosave();
        } else if (phase == defeated || phase == results) {
            SessionFinishSurvivalRun();
        }
    }
    // A team can clear its attackers before the next overlapping wave spawns.
    // Its idle fighters may scavenge throughout the battery as well as during breaks.
    bool can_scavenge = phase != defeated && phase != results && !ProgressionShopOpen();
    for (uint i = 0; i < seats.length(); ++i) {
        if (!seats[i].is_bot || !MovementObjectExists(seats[i].avatar_id)) continue;
        MovementObject@ bot = ReadCharacterID(seats[i].avatar_id);
        if (bot.HasVar("survival_intermission")) bot.SetBoolVar("survival_intermission", can_scavenge);
        if (bot.HasVar("survival_search_team"))
            bot.SetIntVar("survival_search_team", SearchActive(ScoreFor(seats[i].team)) ? seats[i].team : -1);
    }
    if (sale_ms > 0 && phase != defeated && phase != results) RecycleWeapons();
    ReviveAfterShop(seats);
    if (phase == fighting) { Fight(seats); CountdownTick(); return; }
    if (phase == preparing || phase == victory || phase == resting) {
        if (HasSurvivor(seats)) awaiting_deployment = false;
        else if (!awaiting_deployment || the_time >= due) {
            BeginDefeat();
            return;
        }
        PlanNextWave(seats);
        if (plans_changed) Publish();
    }
    if (phase == resting && ProgressionShopOpen() && ProgressionSurvivalShopSeconds() < 0) {
        due = the_time + battery_break;
        last_countdown_second = 0;
        return;
    }
    if (the_time < due) {
        CountdownTick();
        if (the_time >= next_publish) Publish();
        return;
    }
    if (phase == preparing) {
        if (ProgressionShopOpen()) ProgressionCloseSurvivalUpgrades();
        ReviveAfterShop(seats);
        EnterPhase(fighting);
        Fight(seats);
    } else if (phase == victory) {
        CleanupCorpses();
        if (sale_ms == 0) CleanupGear();
        revival_due = true;
        EnterPhase(resting); due = the_time + battery_break;
        array<int> winners;
        for (uint i = 0; i < seats.length(); ++i)
            if (winning_slots.find(int(seats[i].id)) >= 0 && MovementObjectExists(seats[i].avatar_id))
                winners.insertLast(seats[i].avatar_id);
        ProgressionSurvivalClear(battery, 0, winners);
        Online_RecallSurvivalWeapons();
        if (ProgressionBeginShop(false)) {
            due += max(0, ProgressionSurvivalShopSeconds());
        }
        Publish(); SessionAutosave();
    } else if (phase == resting) {
        LobbyNextRound();
        ++battery; StartBattery(GetPlayerStates()); Publish(); SessionAutosave();
    } else if (phase == defeated) {
        for (uint i = 0; i < waves.length(); ++i)
            for (uint j = 0; j < waves[i].remaining.length(); ++j) {
                int id = waves[i].remaining[j].id;
                if (MovementObjectExists(id)) QueueDeleteObjectID(id);
            }
        waves.resize(0);
        EnterPhase(results); due = the_time;
        array<MousePress>@ presses = GetRawMouseInputs();
        last_result_press = presses.length() == 0 ? -1 : int(presses[presses.length() - 1].s_id);
        Publish();
    }
}

void ReceiveMessage(string msg) {
    if (msg.findFirst("session_spawn survival.") == 0) { RestoreRaider(msg); return; }
    if (msg == "ohl survival battery_complete") PlaySoundGroup("Data/Sounds/versus/fight_win2.xml");
    if (msg.findFirst("ohl survival countdown ") == 0) {
        array<string>@ words = msg.split(" ");
        if (words.length() > 4) {
            array<LobbyPlayer>@ roster = LobbyPlayers();
            bool local = false;
            for (uint i = 0; i < roster.length(); ++i)
                if (roster[i].local && !roster[i].bot && words.find(4, "" + roster[i].team) >= 0) local = true;
            if (!local) return;
        }
        int sound = PlaySound("Data/Sounds/lugaru/consolesuccess.ogg");
        SetSoundGain(sound, 0.4f);
        SetSoundPitch(sound, 1.75f);
    }
}

void UpdateScoreboard() {
    string summary = "Battery " + hud_state["battery"].asInt() + "    Wave " + hud_state["launched"].asInt() +
                     "/" + hud_state["wave_count"].asInt();
    if (continuous) summary = "Wolfire Survivors    " + ClockText(int(hud_state["elapsed"].asFloat()));
    JSONValue rows = hud_state["scores"];
    int count = int(rows.size());
    array<int> visible;
    if (count > 8) {
        // Each machine shows the teams of its couch players first.
        array<LobbyPlayer>@ roster = LobbyPlayers();
        for (uint i = 0; i < roster.length(); ++i) {
            if (!roster[i].local || roster[i].bot) continue;
            for (int j = 0; j < count; ++j) {
                if (rows[j]["team"].asInt() == roster[i].team && visible.find(j) < 0)
                    visible.insertLast(j);
            }
        }
    }
    // The host can leave the scoreboard open indefinitely.
    if (visible.length() > 8) {
        int pages = (int(visible.length()) + 7) / 8;
        int page = int(max(0.0f, the_time - hud_due) / scoreboard_page_seconds) % pages;
        array<int> local = visible;
        visible.resize(0);
        for (int i = page * 8; i < min(int(local.length()), page * 8 + 8); ++i) visible.insertLast(local[i]);
    }
    for (int i = 0; i < count && visible.length() < 8; ++i)
        if (visible.find(i) < 0) visible.insertLast(i);
    string next = "Game over\n" + summary;
    for (uint i = 0; i < visible.length(); ++i) {
        JSONValue row = rows[visible[i]];
        next += "\nTeam " + row["team"].asInt() + (continuous ? "    Bosses " : "    Waves ") + row["waves"].asInt() +
                "    Enemies defeated " + row["kills"].asInt();
    }
    int others = count - int(visible.length());
    if (others > 0) next += "\n+" + others + " teams";
    string prompt = "Waiting for the host";
    if (Online_IsHosting()) {
        int input = LobbyGetHostInputID();
        prompt = input >= 0 && GetLocalPlayerIndexForInputID(input) == GetLocalKeyboardPlayerIndex() ?
                 "Left click to retry   /   Right click for lobby" : "Confirm to retry   /   Cancel for lobby";
    }
    next += "\n" + prompt;
    if (score_text == next) return;
    score_text = next;
    TextCanvasTexture@ canvas = level.GetTextElement(score_id);
    canvas.ClearTextCanvas();
    TextStyle style;
    style.font_face_id = GetFontFaceID("Data/Fonts/Lato-Regular.ttf", 36);
    canvas.SetPenColor(255,255,255,255); canvas.SetPenPosition(vec2(20,44));
    canvas.AddText("Game over", style, UINT32MAX);
    style.font_face_id = GetFontFaceID("Data/Fonts/Lato-Regular.ttf", 24);
    canvas.SetPenPosition(vec2(20,80)); canvas.AddText(summary, style, UINT32MAX);
    int y = 122;
    canvas.SetPenColor(205,205,205,255);
    canvas.SetPenPosition(vec2(20,y)); canvas.AddText("Team", style, UINT32MAX);
    canvas.SetPenPosition(vec2(148,y)); canvas.AddText(continuous ? "Bosses slain" : "Waves cleared", style, UINT32MAX);
    canvas.SetPenPosition(vec2(320,y)); canvas.AddText("Enemies defeated", style, UINT32MAX);
    canvas.SetPenColor(255,255,255,255);
    for (uint i = 0; i < visible.length(); ++i) {
        JSONValue row = rows[visible[i]];
        y += 30;
        canvas.SetPenPosition(vec2(20,y)); canvas.AddText("" + row["team"].asInt(), style, UINT32MAX);
        canvas.SetPenPosition(vec2(148,y)); canvas.AddText("" + row["waves"].asInt(), style, UINT32MAX);
        canvas.SetPenPosition(vec2(320,y)); canvas.AddText("" + row["kills"].asInt(), style, UINT32MAX);
    }
    if (others > 0) {
        y += 30;
        canvas.SetPenPosition(vec2(20,y)); canvas.AddText("+" + others + " teams", style, UINT32MAX);
    }
    y += 40;
    style.font_face_id = GetFontFaceID("Data/Fonts/Lato-Regular.ttf", 22);
    canvas.SetPenPosition(vec2(20,y)); canvas.AddText(prompt, style, UINT32MAX);
    score_height = y + 20;
    canvas.UploadTextCanvasToTexture();
}

void UpdateStatusText() {
    string snapshot = SessionGetModData(mod_id);
    if (hud_snapshot != snapshot) {
        JSON json;
        if (!json.parseString(snapshot)) return;
        hud_state = json.getRoot();
        hud_snapshot = snapshot;
        if (!Online_IsHosting()) RequestRemoteBodies(hud_state["pending"]);
        string objective = "Battery " + hud_state["battery"].asInt();
        int highest = hud_state["launched"].asInt(), lowest = highest;
        JSONValue rows = hud_state["scores"];
        array<int> active = ReadNumbers(hud_state["teams"]), out_teams = ReadNumbers(hud_state["eliminated"]);
        for (uint i = 0; i < rows.size(); ++i) {
            JSONValue row = rows[int(i)];
            int team = row["team"].asInt();
            if (row["launched"].isInt() && active.find(team) >= 0 && out_teams.find(team) < 0)
                lowest = min(lowest, row["launched"].asInt());
        }
        objective += lowest == highest ? "    Wave " + highest : "    Waves " + lowest + "-" + highest;
        if (continuous) {
            hud_start = the_time - hud_state["elapsed"].asFloat();
            hud_boss = the_time + hud_state["boss_in"].asFloat();
            SetScoreboardObjective("Wolfire Survivors");
        } else SetScoreboardObjective(objective + "/" + hud_state["wave_count"].asInt());
        hud_due = the_time + hud_state["wait"].asInt();
    }
    if (!hud_state["battery"].isInt()) return;
    int secs = max(0, int(ceil((Online_IsHosting() ? due : hud_due) - the_time)));
    int stage = hud_state["phase"].asInt();
    level.showing_results = stage == results;
    string line = continuous ? "Wolfire Survivors" : "Battery " + hud_state["battery"].asInt();
    if (continuous && stage == fighting) {
        line += "   " + ClockText(int(Online_IsHosting() ? RunSeconds() : max(0.0f, the_time - hud_start)));
        if (boss_frequency > 0) line += "   Boss in " + ClockText(max(0, int(ceil((Online_IsHosting() ? boss_due : hud_boss) - the_time))));
    }
    if (stage == preparing) line += "   Starts in " + secs + "s";
    if (stage == fighting) {
        int total = hud_state["wave_count"].asInt();
        array<int> local_teams;
        array<LobbyPlayer>@ roster = LobbyPlayers();
        for (uint i = 0; i < roster.length(); ++i)
            if (roster[i].local && !roster[i].bot && local_teams.find(roster[i].team) < 0)
                local_teams.insertLast(roster[i].team);
        JSONValue rows = hud_state["scores"];
        array<int> out_teams = ReadNumbers(hud_state["eliminated"]);
        for (uint i = 0; i < rows.size(); ++i) {
            JSONValue row = rows[int(i)];
            int team = row["team"].asInt();
            if (local_teams.find(team) < 0) continue;
            if (local_teams.length() > 1) line += "\nTeam " + team;
            if (out_teams.find(team) >= 0) { line += "   Eliminated"; continue; }
            int wave = row["launched"].isInt() ? row["launched"].asInt() : hud_state["launched"].asInt();
            if (!continuous) line += "   Wave " + wave + "/" + total;
            if (local_teams.length() == 1) line += "\nEnemies " + row["enemies"].asInt();
            if (row["boss"].isBool() && row["boss"].asBool()) line += "   BOSS";
            if (row["need_space"].isBool() && row["need_space"].asBool())
                line += "   Move to open ground";
            if (!continuous && wave < total) {
                float next = Online_IsHosting() ? due + ScoreFor(team).delay : hud_due + row["delay"].asFloat();
                line += "   Next wave in " + max(0, int(ceil(next - the_time))) + "s";
            }
        }
    }
    if (stage == resting) line += ProgressionShopOpen() && ProgressionSurvivalShopSeconds() < 0 ?
        "   Choose upgrades" : "   Next battery in " + (secs + deployment_seconds) + "s";
    if (stage == victory) {
        bool shop = ProgressionEnabled() && LobbyGetModeSetting("progression_shop") != 0 && LobbyGetModeSetting("progression_shop_anytime") == 0;
        line += " complete\n" + (shop ? "Shop opens in " : "Intermission in ") + secs + "s";
    }
    if (stage == defeated) line += "   Team eliminated";
    if (stage == results) {
        UpdateScoreboard();
        return;
    }
    if (line != status_text) {
        status_text = line;
        TextCanvasTexture@ canvas = level.GetTextElement(text_id);
        array<string>@ rows = line.split("\n");
        int height = max(80, 14 + 30 * int(rows.length()));
        if (height != status_canvas_height) {
            canvas.Create(1024,height);
            status_canvas_height = height;
        }
        canvas.ClearTextCanvas();
        TextStyle style; style.font_face_id = GetFontFaceID("Data/Fonts/Lato-Regular.ttf", 26);
        canvas.SetPenColor(255,255,255,255);
        status_width = 0;
        status_height = 14.0f + 30.0f * rows.length();
        for (uint i = 0; i < rows.length(); ++i) {
            TextMetrics metrics;
            canvas.GetTextMetrics(rows[i], style, metrics, UINT32MAX);
            status_width = max(status_width, ceil(metrics.advance_x / 64.0f) + 20.0f);
            canvas.SetPenPosition(vec2(10, 30 + 30 * i));
            canvas.AddText(rows[i], style, UINT32MAX);
        }
        canvas.UploadTextCanvasToTexture();
    }
}

void DrawGUI() {
    if (score_text != "") {
        float scale = min(GetScreenWidth() * 0.82f / 512.0f, GetScreenHeight() * 0.78f / score_height);
        float left = (GetScreenWidth() - 512.0f * scale) * 0.5f;
        float top = (GetScreenHeight() + score_height * scale) * 0.5f;
        HUDImage@ panel = hud.AddImage();
        panel.SetImageFromPath("Data/Textures/ui/whiteblock.tga");
        panel.color = vec4(0.04f, 0.04f, 0.05f, 0.88f);
        panel.scale = vec3(512.0f * scale / panel.GetWidth(), score_height * scale / panel.GetHeight(), 1);
        panel.position = vec3(left, top - score_height * scale, 3);
        HUDImage@ score = hud.AddImage();
        score.SetImageFromText(level.GetTextElement(score_id));
        score.scale = vec3(scale, scale, 1);
        score.position = vec3(left, top - 512.0f * scale, 4);
        return;
    }
    DrawNeutralMarkers();
    if (text_id < 0 || status_text == "") return;
    vec2 placement = ProgressionLayoutArenaScore(20, 18, status_width, status_height);
    float top = GetScreenHeight() - 18;
    HUDImage@ panel = hud.AddImage();
    panel.SetImageFromPath("Data/Textures/ui/whiteblock.tga");
    panel.color = vec4(0.04f, 0.04f, 0.05f, 0.82f);
    panel.position = vec3(placement.x, top - status_height * placement.y, 3);
    panel.scale = vec3(status_width * placement.y / panel.GetWidth(), status_height * placement.y / panel.GetHeight(), 1);
    HUDImage@ image = hud.AddImage();
    image.SetImageFromText(level.GetTextElement(text_id));
    image.scale = vec3(placement.y, placement.y, 1);
    image.position = vec3(placement.x, top - status_canvas_height * placement.y, 4);
}
