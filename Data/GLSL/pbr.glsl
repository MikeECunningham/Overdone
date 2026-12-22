//-----------------------------------------------------------------------------
//           Name: pbr.glsl
//      Developer: Overgrowth Online (crxhvrd)
//    Description: Physically based light for every kind of material (envobject.frag #PBR): objects, rocks and bark in layers,
//                 the ground, plants, characters, items. On in levels whose "Custom Shader" has #PBR (the generated ones).
//                 Reflection: GGX, Smith's height-correlated masking, Schlick's Fresnel. The engine's lights are such that a
//                 white matte surface facing one is as bright as the light's colour: hence the pi below.
//        License: Apache-2.0, like the rest of the engine (see LICENSE)
//-----------------------------------------------------------------------------
#if !defined(PBR_GLSL)
#define PBR_GLSL

const float kPbrLeastRoughness = 0.045;

// What the light code below works with, filled in by the colour pass once a pixel
vec3 pbr_f0 = vec3(0.04);
float pbr_alpha2 = 1.0;
float pbr_edge = 1.0;  // what it reflects seen edge-on

// (a rough surface seen edge-on hides most of itself behind its own bumps: no bright rim on turf, bark, earth)
float PbrEdge(vec3 f0, float roughness) {
    return clamp(50.0 * f0.g, 0.0, 1.0) * max(1.0 - roughness, f0.g);
}

// One light's reflection, `l` toward it: what reaches the eye for a light of 1, its cosine in it
vec3 PbrSpecular(vec3 n, vec3 v, vec3 l) {
    vec3 h = normalize(v + l);
    float nl = clamp(dot(n, l), 0.0, 1.0), nv = max(dot(n, v), 0.0001), nh = clamp(dot(n, h), 0.0, 1.0), vh = clamp(dot(v, h), 0.0, 1.0);
    if (nl <= 0.0) {
        return vec3(0.0);
    }
    float a2 = pbr_alpha2, d = (nh * a2 - nh) * nh + 1.0;
    float spread = a2 / (d * d);  // (GGX; its 1 / pi against the light's pi)
    float seen = 0.5 / max(nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2), 0.00001);
    float f = 1.0 - vh;
    float f2 = f * f;
    vec3 fresnel = pbr_f0 + max(vec3(pbr_edge) - pbr_f0, vec3(0.0)) * (f2 * f2 * f);
    return fresnel * (spread * seen * nl);
}

// How much of the surroundings' light comes back, all directions together (Karis' fit); edge-on as pbr_edge says,
// set just before (so a cap put on it holds for the sky too, not only for the sun)
vec3 PbrSurroundings(vec3 f0, float roughness, float nv) {
    vec4 r = roughness * vec4(-1.0, -0.0275, -0.572, 0.022) + vec4(1.0, 0.0425, 1.04, -0.04);
    float a = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    vec2 ab = vec2(-1.04, 1.04) * a + r.zw;
    return f0 * ab.x + ab.y * pbr_edge;
}

// Light reflected into a crevice doesn't come out of it either (Lagarde)
float PbrSpecularOcclusion(float nv, float occlusion, float roughness) {
    return clamp(pow(nv + occlusion, exp2(-16.0 * roughness - 1.0)) - 1.0 + occlusion, 0.0, 1.0);
}

// Bumps smaller than a pixel: rougher from afar, not glittering (Tokuyoshi and Kaplanyan)
float PbrAlpha2(vec3 n, float roughness) {
    vec3 dx = dFdx(n), dy = dFdy(n);
    float a = max(roughness, kPbrLeastRoughness);
    a *= a;
    return clamp(a * a + min(0.5 * (dot(dx, dx) + dot(dy, dy)), 0.18), 0.0, 1.0);
}
#endif
