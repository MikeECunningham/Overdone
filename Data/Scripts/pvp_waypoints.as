// Rules are evaluated per viewer. Only the icon and tint reach the local
// renderer, never freeform captions from the network.
bool ShowWaypoint(const string &in kind, int owner, int viewer) {
    return PvPRule((owner == 0 || owner == viewer ? "markers_friendly_" : "markers_enemy_") + kind) != 0;
}
