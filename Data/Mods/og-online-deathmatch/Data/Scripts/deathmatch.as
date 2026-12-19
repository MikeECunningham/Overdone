// MatchScore handles deployment and scoring after the lobby assigns avatars.
#include "freeplay_roster.as"
#include "pvp_waypoints.as"

void Init(string level_name) {
    vec3 home;
    PrepareFreeplayRoster(home, "");
}

// The host supplies logical markers. Everything drawn here is local and
// collisionless, including the sword model while the real item is planted.
class ObjectiveMarker {
    vec3 pos, tint;
    string caption;
    float radius, progress;
    int shape, team, claimant=0, follow=-1;
    int ring = -1, disk = -1, socket = -1, blade = -1;
    void Hide(int &inout id) {
        if (id >= 0 && ObjectExists(id)) QueueDeleteObjectID(id);
        id = -1;
    }
    void Clear() { Hide(ring); Hide(disk); Hide(socket); Hide(blade); }
    void Model(int &inout id, const string &in name, float height, vec3 scale, vec3 color) {
        if (id < 0 || !ObjectExists(id)) id = CreateObject("Data/Objects/pvp/"+name+".xml",true);
        if (id < 0) return;
        Object@ o = ReadObjectFromID(id);
        o.SetTranslation(pos+vec3(0,height,0));
        o.SetScale(scale);
        o.SetTint(color);
        if (name=="planted") o.SetRotation(quaternion(vec4(1,0,0,1.5707963f)));
    }
    void Read(JSONValue row) {
        pos = vec3(row[0].asFloat(),row[1].asFloat(),row[2].asFloat());
        caption = row[3].asString();
        team = row[4].asInt();
        follow = row.size()>8 ? row[8].asInt() : -1;
        claimant = row.size()>9 ? row[9].asInt() : 0;
        tint = team <= 0 ? (LobbyGetMode()=="territories" ? vec3(.85f) : vec3(.24f,.78f,1)) : LobbyTeamColor(team);
        radius = row[5].asFloat(); progress = row[6].asFloat(); shape = row[7].asInt();
        if (radius > 0 && !GetConfigValueBool("no_decals")) {
            float width = 2*(radius+.16f);
            Model(ring,"ring",0,vec3(width,4,width),tint);
        } else Hide(ring);
        if (shape != 0) {
            Model(disk,"plinth",.1f,vec3(1.5f,1,1.5f),tint*.55f+vec3(.2f));
            Model(socket,"plinth",.23f,vec3(.73f,.52f,.73f),tint*1.8f);
        } else {Hide(disk); Hide(socket);}
        if (shape==2) Model(blade,"planted",.89f,vec3(1.4f),vec3(.24f,2.6f,6));
        else Hide(blade);
    }
    // Captions still identify the host's objective states and feed the score
    // strip. A changing fuse value never needs its own texture.
    WaypointIcon Icon(bool base, bool zone) const {
        if (shape == 2) return wp_planted;
        if (caption == "Arming") return wp_arming;
        if (caption == "Carrier") return wp_sword_runner;
        if (caption == "Heavenly Blade" || caption == "Take blade") return wp_sword;
        if (caption == "VIP") return wp_crown;
        if (LobbyGetMode() == "juggernaut" && follow >= 0) return wp_wolf;
        if (caption == "Contested") return wp_contested;
        if (caption == "Secured") return wp_locked;
        if (caption == "Hill") return wp_hill;
        if (caption == "Base") return wp_base;
        if (caption == "Destination") return wp_destination;
        if (caption == "Pedestal") return !base ? wp_plant : zone ? wp_base_plant : wp_base;
        return wp_territory;
    }
    void Render() {
        if (radius > 0) {
            if (ring < 0) DebugDrawWireCylinder(pos+vec3(0,.1f,0),radius,.2f,tint,_delete_on_update);
            int beam = DebugDrawColorRibbon(_delete_on_update);
            AddDebugDrawRibbonPoint(beam,pos,vec4(tint,.45f),.22f);
            AddDebugDrawRibbonPoint(beam,pos+vec3(0,5,0),vec4(tint,0),.1f);
        }
    }
}
array<ObjectiveMarker@> objectives;
float objective_poll;
string last_objectives;
void Update(int paused) {
    if (the_time >= objective_poll) {
        objective_poll = the_time + .1f;
        string fresh = CompetitiveMarkers();
        if (fresh != last_objectives) {
            last_objectives = fresh;
            JSON json;
            if (json.parseString(fresh)) {
                JSONValue rows = json.getRoot();
                while (objectives.length()>rows.size()) {
                    objectives[objectives.length()-1].Clear();
                    objectives.removeLast();
                }
                while (objectives.length()<rows.size()) objectives.insertLast(ObjectiveMarker());
                for (uint i=0; i<objectives.length(); ++i) objectives[i].Read(rows[int(i)]);
            }
        }
    }
    for (uint i=0; i<objectives.length(); ++i) objectives[i].Render();
}
void DrawGUI() {
    if (objectives.isEmpty()) return;
    array<LobbyPlayer>@ seats=LobbyPlayers();
    array<PlayerState>@ actors=GetPlayerStates();
    for (uint i=0; i<objectives.length(); ++i) {
        ObjectiveMarker@ m=objectives[i];
        vec3 point=m.pos+vec3(0,m.radius>0?1.6f:.3f,0);
        // Follow the locally interpolated avatar even between score packets.
        if (m.follow>=0) for (uint k=0; k<actors.length(); ++k) {
            int actor=actors[k].avatar_id;
            if (int(actors[k].id)!=m.follow || !MovementObjectExists(actor)) continue;
            point=ReadCharacterID(actor).position+vec3(0,1.3f,0);
            break;
        }
        const bool territory=LobbyGetMode()=="territories";
        const bool role=LobbyGetMode()=="juggernaut" && m.follow>=0;
        const bool blade=m.shape==2 || m.caption=="Carrier" || m.caption=="Arming" ||
                         m.caption=="Heavenly Blade" || m.caption=="Take blade";
        string kind = blade ? "blade" : m.caption=="Base" ? "base" : "zone";
        if (m.caption=="VIP" || role) kind="role";
        for (uint j=0; j<seats.length(); ++j) {
            if (!seats[j].local || seats[j].bot) continue;
            int viewer = (role || PvPRule("teams")==1) ? int(seats[j].id) : seats[j].team;
            bool base=m.caption=="Pedestal" && ShowWaypoint("base",m.team,viewer);
            bool show=ShowWaypoint(kind,m.team,viewer);
            if (!base && !show) continue;
            // Keep the owner's rim and stable score-card number during a
            // takeover. The advancing team's color belongs to the meter.
            Waypoint(seats[j].screen,point,m.Icon(base,show),m.tint,m.progress,
                     m.follow,territory ? int(i+1) : 0,m.claimant);
        }
    }
}
