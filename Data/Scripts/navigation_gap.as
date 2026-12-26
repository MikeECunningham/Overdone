// A climb or jump can link two otherwise walkable paths. A partial Detour
// route ends at the near lip. Walk back from the goal to find the far lip
// and step into its polygon so that landing short still leaves some room.
bool LandingBeyondGap(vec3 lip, vec3 from, vec3 goal, vec3 &out landing) {
    NavPath back = GetPath(goal, from);
    int last = back.NumPoints() - 1;
    if (back.success || last < 1) return false;
    vec3 edge = back.GetPoint(last);
    vec3 inside = back.GetPoint(last - 1);
    float gap = xz_distance_squared(lip, edge);
    float rise = edge.y - lip.y;
    if (gap < 0.01f || gap > 20.0f * 20.0f || rise > 6.0f || rise < -13.0f) return false;
    // The stock climbing controller needs a wall within reach. A long
    // crossing cannot spend the same jump gaining several metres too.
    if ((rise > 3.0f && gap > 3.0f * 3.0f) || (rise > 1.5f && gap > 11.0f * 11.0f)) return false;
    vec3 a = lip, b = edge;
    a.y = b.y = max(a.y, b.y) + 1.5f;
    if (distance_squared(col.GetRayCollision(a, b), b) > 0.01f) return false;
    float span = sqrt(xz_distance_squared(edge, inside));
    if (span < 0.1f) return false;
    landing = mix(edge, inside, min(1.0f, 1.6f / span));
    return true;
}
