float SiteSetting(ScriptParams@ p, string key, float fallback, float minimum) {
    if (p is null || !p.HasParam(key) || p.GetFloat(key) < 0) return fallback;
    return min(200.0f, max(minimum, p.GetFloat(key)));
}
Site@ NewSite(int team, int kind, vec3 pos, ScriptParams@ p) {
    Site@ s = Site();
    s.team = team; s.kind = kind; s.pos = pos;
    s.reach = SiteSetting(p, "Flag radius (-1 inherits)", Option("flag_radius", reach_options), 0.15f);
    s.field = SiteSetting(p, "Base protection (-1 inherits)", Option("base_radius", field_options), 0);
    s.zone = SiteSetting(p, "Capture radius (-1 inherits)", Option("capture_radius", zone_options), 0.15f);
    s.pillar = SiteSetting(p, "Pillar height (-1 inherits)", Option("pillar", pillar_options), 0);
    return s;
}
vec3 FloorAt(vec3 actor) {
    vec3 end = actor - vec3(0, 4, 0), floor = col.GetRayCollision(actor + vec3(0, 0.15f, 0), end);
    return floor == end ? actor : floor;
}
// Reserve all editor pedestals, including teams built later in this pass.
// A late team gets a new site without moving anyone already in the round.
array<vec3> automatic_bases;
void PlanBases() {
    array<vec3> occupied;
    array<int> placed;
    for(uint i = 0; i < sites.length(); ++i) {
        occupied.insertLast(sites[i].pos);
        if(placed.find(sites[i].team) < 0) placed.insertLast(sites[i].team);
    }
    array<int>@ markers = GetObjectIDsType(_hotspot_object);
    for(uint i = 0; i < markers.length(); ++i) {
        Object@ o = ReadObjectFromID(markers[i]);
        if(!o.GetEnabled() || !cast<Hotspot@>(o).HasFunction("int CTFPointKind()")) continue;
        int team = o.GetScriptParams().GetInt("Team");
        if(teams.find(team) < 0) continue;
        if(placed.find(team) < 0) placed.insertLast(team);
        occupied.insertLast(o.GetTranslation());
    }
    int missing = int(teams.length()) - int(placed.length());
    automatic_bases = CompetitiveBaseSites(home, missing, occupied);
    if(int(automatic_bases.length()) < missing)
        Log(warning, "CTF could not fit all bases safely. Add flag markers to this build.");
}
vec3 NextBase() {
    if(automatic_bases.isEmpty()) return FloorAt(home);
    vec3 p = automatic_bases[0];
    automatic_bases.removeAt(0);
    return p;
}
void RegisterSite(Site@ s) {
    if ((s.kind & 1) != 0) SetCTFSpawnBase(s.team, s.pos, s.field);
    else if (roles[teams.find(s.team)] == 1) SetCTFSpawnBase(s.team, s.pos, 0);
}
void BuildTeam(int index) {
    int team = teams[index], role = roles[index];
    int needed = role == 0 ? 1 : role == 1 ? 2 : 3;
    int first = int(sites.length()), present = 0;
    bool has_authored = false;
    vec3 anchor;
    array<int>@ markers = GetObjectIDsType(_hotspot_object);
    for (uint i = 0; i < markers.length(); ++i) {
        Object@ object = ReadObjectFromID(markers[i]);
        if (!object.GetEnabled()) continue;
        Hotspot@ marker = cast<Hotspot@>(object);
        if (!marker.HasFunction("int CTFPointKind()")) continue;
        ScriptParams@ p = object.GetScriptParams();
        if (p.GetInt("Team") != team) continue;
        vec3 pos = object.GetTranslation();
        if (!has_authored) { anchor = pos; has_authored = true; }
        int kind = marker.QueryIntFunction("int CTFPointKind()") & needed;
        if (kind == 0) continue;
        sites.insertLast(NewSite(team, kind, pos, p)); present |= kind;
    }
    if (present != needed) {
        // Role rotation can turn a previously defense-only marker into a capture
        // point without making level authors place a second invisible marker.
        if (sites.length() > uint(first)) sites[first].kind |= needed & ~present;
        else sites.insertLast(NewSite(team, needed & ~present, has_authored ? anchor : NextBase(), null));
    }
    for (uint i = first; i < sites.length(); ++i) if ((sites[i].kind & 1) != 0) {
        Standard@ flag = Standard(); flag.base = i;
        ResetFlag(flag); flags.insertLast(flag); break;
    }
}
void StartRound(const array<PlayerState> &in seats) {
    visuals_changed = true;
    current_round = CompetitiveRound();
    sites.resize(0); flags.resize(0); teams.resize(0); roles.resize(0);
    for (uint i = 0; i < seats.length(); ++i) {
        int team = Team(seats[i]);
        if (team > 0 && teams.find(team) < 0) teams.insertLast(team);
    }
    teams.sortAsc();
    for (uint i = 0; i < teams.length(); ++i)
        roles.insertLast(Setting("asymmetric") == 0 ? 2 : LobbyGetTeamSetting(mod_id + ".role", teams[i]));
    if (current_round > 1 && !roles.isEmpty() && Setting("asymmetric") != 0) {
        if (Setting("shuffle") != 0) {
            for (int i = int(roles.length())-1; i > 0; --i) {
                int j = rand() % (i+1), held = roles[i]; roles[i] = roles[j]; roles[j] = held;
            }
        } else for (int i = 0; i < (current_round-1) % int(roles.length()); ++i) {
            int first = roles[0]; roles.removeAt(0); roles.insertLast(first);
        }
    }
    PlanBases();
    for (uint i = 0; i < teams.length(); ++i) BuildTeam(i);
    sudden_elapsed = 0;
    remaining = PvPRule("time") > 0 ? PvPRule("time") : Option("defense_time", time_options);
}
bool AddLateTeams(const array<PlayerState> &in seats) {
    bool changed = false;
    for (uint i = 0; i < seats.length(); ++i) {
        int team = Team(seats[i]);
        if (team <= 0 || teams.find(team) >= 0) continue;
        teams.insertLast(team);
        roles.insertLast(Setting("asymmetric") == 0 ? 2 : LobbyGetTeamSetting(mod_id + ".role", team));
        for (uint j = 0; j < flags.length(); ++j) flags[j].last_bearers.insertLast(-1);
        PlanBases();
        uint first = sites.length(); BuildTeam(teams.length()-1);
        for (uint j = first; j < sites.length(); ++j) RegisterSite(sites[j]);
        visuals_changed = true; changed = true;
    }
    return changed;
}
