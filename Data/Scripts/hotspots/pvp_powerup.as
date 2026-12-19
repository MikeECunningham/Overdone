// Authoring and display only. The host resolves pickup and recharge.
string GetTypeString() { return "pvp_powerup"; }
void Init() { hotspot.SetCollisionEnabled(false); }
void SetParameters() {
    params.AddInt("PvP powerup", 0);
    params.AddFloat("Pickup radius", 1.6f);
    params.AddFloat("Recharge seconds", 45.0f);
}
void ShowPickup(bool editor) {
    int type = params.GetInt("PvP powerup");
    string name = type == 1 ? "Haste" : type == 2 ? "Guard" : "Custom";
    vec3 color = type == 1 ? vec3(1,.7f,.12f) : type == 2 ? vec3(.22f,.86f,1) : vec3(.85f,.32f,1);
    vec3 pos = ReadObjectFromID(hotspot.GetID()).GetTranslation();
    if (editor) {
        DebugDrawWireSphere(pos,min(20.0f,max(.5f,params.GetFloat("Pickup radius"))),color,_delete_on_draw);
        name += "  (0 Custom, 1 Haste, 2 Guard)";
    }
    DebugDrawWireSphere(pos+vec3(0,.7f,0),.2f,color,_delete_on_draw);
    DebugDrawWireCylinder(pos+vec3(0,.05f,0),.46f,.1f,color,_delete_on_draw);
    DebugDrawText(pos+vec3(0,1.2f,0),name,.55f,false,_delete_on_draw);
}
void Draw() {
    if (!EditorModeActive() && PvPActive()) ShowPickup(false);
}
void DrawEditor() { ShowPickup(true); }
