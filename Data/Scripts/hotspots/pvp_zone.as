// Optional designer-authored hill, territory, blade start, goal or bomb site.
string GetTypeString() { return "pvp_zone"; }
void Init() { hotspot.SetCollisionEnabled(false); }
void SetParameters() {
    params.AddInt("Team", 0);
    params.AddFloat("PvP zone radius",4);
}
void DrawEditor() {
    vec3 pos = ReadObjectFromID(hotspot.GetID()).GetTranslation();
    int team = params.GetInt("Team");
    vec3 color = team <= 0 ? vec3(0.3f,0.7f,1.0f) : LobbyTeamColor(team);
    DebugDrawWireCylinder(pos+vec3(0,.15f,0),max(.5f,params.GetFloat("PvP zone radius")),.3f,color,_delete_on_draw);
    string name = "Neutral objective";
    if (team>0) name = "Team " + team + " objective";
    DebugDrawText(pos+vec3(0,1,0),name,.7f,false,_delete_on_draw);
}
