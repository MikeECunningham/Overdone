#include "pvp_waypoints.as"

// These collisionless, level-local meshes mirror the replicated objective.
// The flag has one authoritative state even during a simultaneous pickup.
array<int> disks, rings, masts, cloths;
array<int> drawn_states;
array<vec3> drawn_positions;
bool visuals_changed = true;
array<int> site_lines;
void ClearSiteLines() {
    for (uint i = 0; i < site_lines.length(); ++i) DebugDrawRemove(site_lines[i]);
    site_lines.resize(0);
}
void Trim(array<int> &inout ids, uint count) {
    while (ids.length() > count) {
        int id = ids[ids.length()-1]; ids.removeLast();
        if (id >= 0 && ObjectExists(id)) QueueDeleteObjectID(id);
    }
}
int Mesh(array<int> &inout ids, uint index, const string &in path) {
    while (ids.length() <= index) ids.insertLast(-1);
    if (ids[index] == -1 || !ObjectExists(ids[index])) ids[index] = CreateObject("Data/Objects/ctf/" + path + ".xml", true);
    return ids[index];
}
void GroundPedestal(Object@ disk, vec3 center, float size) {
    // A low disc remains visible on a slope if its top follows the supporting
    // surface. Keep it level when one of the samples falls off a step or ledge.
    array<vec3> offsets = {vec3(-.55f,0,0),vec3(.55f,0,0),vec3(0,0,-.55f),vec3(0,0,.55f)};
    array<vec3> hits(4);
    vec3 normal(0,1,0);
    bool complete = true;
    for (uint j=0; j<4; ++j) {
        vec3 sample = center + offsets[j]*size;
        vec3 end = sample-vec3(0,.8f,0);
        hits[j] = col.GetRayCollision(sample+vec3(0,.8f,0),end);
        if (hits[j] == end || abs(hits[j].y-center.y)>.65f) complete = false;
    }
    if (complete) normal = normalize(cross(hits[3]-hits[2],hits[1]-hits[0]));
    quaternion tilt(vec4(0,1,0,0));
    if (normal.y < .99999f) GetRotationBetweenVectors(vec3(0,1,0),normal,tilt);
    disk.SetRotation(tilt); disk.SetTranslation(center + normal*0.065f);
    disk.SetScale(vec3(size,0.65f,size));
}
// When a player switches off decals, project small runs of line onto nearby
// floor contacts. Stop each run at a ledge or a missing floor sample.
void DrawFallbackRing(Site@ site, vec3 color) {
    int segments = max(64,min(512,int(ceil(6.2831853f * site.zone / 0.16f))));
    float step = 6.2831853f*site.zone/segments;
    int strip = -1;
    vec3 previous; bool valid = false;
    for (int i=0; i<=segments; ++i) {
        float a = 6.2831853f*i/segments;
        vec3 edge = site.pos + vec3(cos(a)*site.zone,0,sin(a)*site.zone);
        vec3 end = edge - vec3(0,2,0);
        vec3 point = col.GetRayCollision(edge+vec3(0,2,0),end) + vec3(0,0.035f,0);
        bool hit = point.y > end.y+0.04f;
        if (valid && hit && abs(point.y-previous.y) < 0.075f + step*1.1f) {
            if (strip == -1) {
                strip = DebugDrawColorRibbon(_persistent);
                site_lines.insertLast(strip);
                AddDebugDrawRibbonPoint(strip,previous,vec4(color,0.85f),0.045f);
            }
            AddDebugDrawRibbonPoint(strip,point,vec4(color,0.85f),0.045f);
        } else strip = -1;
        valid = hit; previous = point;
    }
}
bool decals_off = false;
void RenderObjectives(const array<PlayerState> &in seats) {
    bool disabled = GetConfigValueBool("no_decals");
    if (disabled != decals_off) { decals_off = disabled; visuals_changed = true; }
    if (visuals_changed) ClearSiteLines();
    Trim(disks, sites.length()); Trim(rings,sites.length()); Trim(masts, flags.length()); Trim(cloths, flags.length());
    for (uint i = 0; i < sites.length(); ++i) {
        Site@ site = sites[i];
        vec3 color = LobbyTeamColor(site.team);
        if (visuals_changed || i >= disks.length()) {
            int id = Mesh(disks, i, "pedestal");
            if (id >= 0) {
                Object@ disk = ReadObjectFromID(id);
                float size = (site.kind & 2) != 0 ? 1.35f : 0.9f;
                GroundPedestal(disk,site.pos,size);
                disk.SetTint(color * 0.65f + vec3(0.3f));
            }
        }
        if (visuals_changed) FlagPillar(site.pos, site.pillar, color, _persistent, site_lines);
        if (visuals_changed) {
            bool capture = (site.kind & 2) != 0;
            if (capture && !decals_off) {
                int id = Mesh(rings,i,"scoring_ring");
                if (id >= 0) {
                    Object@ ring = ReadObjectFromID(id);
                    float width = 2*(site.zone+0.16f);
                    ring.SetScale(vec3(width,4,width)); ring.SetTranslation(site.pos);
                    ring.SetTint(color); ring.SetEnabled(true);
                }
            } else {
                if (i < rings.length() && rings[i] >= 0 && ObjectExists(rings[i])) ReadObjectFromID(rings[i]).SetEnabled(false);
                if (capture) DrawFallbackRing(site,color);
            }
        }
    }
    drawn_states.resize(flags.length());
    drawn_positions.resize(flags.length());
    for (uint i = 0; i < flags.length(); ++i) {
        Standard@ f = flags[i];
        bool settled = f.state == at_base || f.state == on_ground;
        if (!visuals_changed && settled && drawn_states[i] == int(f.state) && drawn_positions[i] == f.pos) continue;
        drawn_states[i] = int(f.state);
        drawn_positions[i] = f.pos;
        vec3 mount = f.pos;
        quaternion rot(vec4(0,1,0,0));
        float scale = 0.75f;
        if (f.state == carried) {
            int idx = SeatIndex(seats, f.seat);
            if (idx >= 0 && MovementObjectExists(seats[idx].avatar_id)) {
                MovementObject@ mo = ReadCharacterID(seats[idx].avatar_id);
                vec3 facing = mo.GetFacing();
                rot = quaternion(vec4(0, 1, 0, atan2(facing.x, facing.z)));
                mount = mo.rigged_object().GetIKChainPos("torso", 1) + rot * vec3(-0.10f, -0.25f, -0.23f);
                rot = rot * quaternion(vec4(0, 0, 1, -0.22f));
                scale = 0.52f;
            }
        }
        int mast = Mesh(masts, i, "staff"), cloth = Mesh(cloths, i, "pennant");
        if (mast < 0 || cloth < 0) continue;
        Object@ pole = ReadObjectFromID(mast), banner = ReadObjectFromID(cloth);
        pole.SetTranslation(mount + rot*vec3(0,1.475f*scale,0)); pole.SetRotation(rot); pole.SetScale(vec3(scale));
        banner.SetTranslation(mount + rot*(vec3(0.54f,2.58f,-0.07f)*scale)); banner.SetRotation(rot); banner.SetScale(vec3(1.2f, 1, 1)*scale);
        if (visuals_changed) { banner.SetTint(LobbyTeamColor(sites[f.base].team) * 1.25f + vec3(0.12f)); pole.SetTint(vec3(0.55f,0.39f,0.27f)); }
    }
    visuals_changed = false;
}
void DrawGUI() {
    if (flags.isEmpty()) return;
    array<LobbyPlayer>@ locals = LobbyPlayers();
    array<PlayerState>@ seats = GetPlayerStates();
    for (uint j=0; j<locals.length(); ++j) {
        if (!locals[j].local || locals[j].bot) continue;
        int seat=SeatIndex(seats,locals[j].id);
        if (seat<0) continue;
        int viewer=Team(seats[seat]);
        for (uint i=0; i<sites.length(); ++i) {
            Site@ site=sites[i];
            bool base=(site.kind&1)!=0 && ShowWaypoint("base",site.team,viewer);
            bool zone=(site.kind&2)!=0 && ShowWaypoint("zone",site.team,viewer);
            bool home=false;
            if (ShowWaypoint("flag",site.team,viewer)) for (uint k=0; k<flags.length(); ++k)
                if (flags[k].state==at_base && int(flags[k].base)==int(i)) home=true;
            if (!base && !zone && !home) continue;
            WaypointIcon icon = home ? (zone ? wp_flag_goal : base ? wp_flag_stand : wp_flag) :
                                base && zone ? wp_base_goal : zone ? wp_drop_off : wp_base;
            Waypoint(locals[j].screen,site.pos+vec3(0,2.3f,0),icon,LobbyTeamColor(site.team));
        }
        for (uint i=0; i<flags.length(); ++i) {
            Standard@ f=flags[i];
            int owner=sites[f.base].team;
            if (f.state==at_base || !ShowWaypoint("flag",owner,viewer)) continue;
            if (f.state!=carried) {
                float progress=viewer==owner && f.returners>0 ? f.return_progress : 0;
                Waypoint(locals[j].screen,f.pos+vec3(0,1.5f,0),wp_flag,LobbyTeamColor(owner),progress);
                continue;
            }
            if (int(locals[j].id)==f.seat) continue;
            bool friendly=viewer==f.last_team;
            if (!friendly && Setting("enemy_marker")==0) continue;
            int idx=SeatIndex(seats,f.seat);
            if (idx<0 || !Up(seats[idx])) continue;
            vec3 pos=ReadCharacterID(seats[idx].avatar_id).rigged_object().GetIKChainPos("head",1)+vec3(0,.55f,0);
            Waypoint(locals[j].screen,pos,wp_flag_runner,LobbyTeamColor(f.last_team),0,
                     f.seat,0,0,friendly ? 1.3f : .9f);
        }
    }
}
