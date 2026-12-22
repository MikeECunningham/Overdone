// Overgrowth Online, crxhvrd. Adapted for Overdone and Lichenthrope.
// SPDX-License-Identifier: Apache-2.0
// Overgrowth Online: a computed daylight sky for generated landscapes (#NATURAL): air and haze scattering the sun's
// light, small heaped clouds and thin high streaks. Drawn once per level into the sky's cubemap (Sky::RenderCubeMap),
// so the light, the haze, the reflections and the ray tracing all have it. Colours are linear, the horizon about 1.
const float kPi = 3.14159265;
const float kEarth = 6360e3, kAirTop = 6460e3;
const vec3 kRayleigh = vec3(5.802e-6, 13.558e-6, 33.1e-6);
const vec3 kOzone = vec3(0.650e-6, 1.881e-6, 0.085e-6);
const float kMie = 3.2e-6;        // (a clear day after rain)

float sky_hash(vec3 p) {
    uvec3 q = uvec3(ivec3(floor(p))) * uvec3(1597334673U, 3812015801U, 2798796415U);
    uint n = (q.x ^ q.y ^ q.z) * 1597334673U;
    n ^= n >> 15U;
    n *= 2246822519U;
    return float(n ^ (n >> 13U)) * (1.0 / 4294967295.0);
}

float sky_noise(vec3 x) {
    vec3 i = floor(x), f = fract(x);
    f = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    return mix(mix(mix(sky_hash(i), sky_hash(i + vec3(1, 0, 0)), f.x), mix(sky_hash(i + vec3(0, 1, 0)), sky_hash(i + vec3(1, 1, 0)), f.x), f.y),
               mix(mix(sky_hash(i + vec3(0, 0, 1)), sky_hash(i + vec3(1, 0, 1)), f.x), mix(sky_hash(i + vec3(0, 1, 1)), sky_hash(i + vec3(1, 1, 1)), f.x), f.y), f.z);
}

float sky_fbm(vec3 p, int octaves) {
    float a = 0.5, s = 0.0, t = 0.0;
    for (int i = 0; i < octaves; ++i) {
        s += a * sky_noise(p);
        t += a;
        p = p.yzx * 2.03 + 17.3;
        a *= 0.5;
    }
    return s / t;
}

float sky_to_sphere(vec3 o, vec3 d, float r) {  // the far crossing
    float b = dot(o, d), c = dot(o, o) - r * r, h = b * b - c;
    return h < 0.0 ? -1.0 : -b + sqrt(h);
}

vec3 sky_depth(vec3 o, vec3 d) {  // Rayleigh, Mie, ozone to the top of the air
    float len = sky_to_sphere(o, d, kAirTop), step_len = len / 10.0;
    vec3 s = vec3(0.0);
    for (int i = 0; i < 10; ++i) {
        float h = length(o + d * (float(i) + 0.5) * step_len) - kEarth;
        s += vec3(exp(-h / 8000.0), exp(-h / 1200.0), max(0.0, 1.0 - abs(h - 25000.0) / 15000.0)) * step_len;
    }
    return s;
}

vec3 sky_through(vec3 depth) {
    return exp(-(kRayleigh * depth.x + vec3(kMie * 1.11) * depth.y + kOzone * depth.z));
}

// The air's own light along `d` up to `far` metres, and how much of what is behind comes through
vec3 sky_air(vec3 d, vec3 sun, float far, out vec3 through) {
    vec3 o = vec3(0.0, kEarth + 300.0, 0.0);
    float len = min(far, sky_to_sphere(o, d, kAirTop));
    float mu = dot(d, sun), g = 0.78;
    float ray_phase = 3.0 / (16.0 * kPi) * (1.0 + mu * mu);
    float mie_phase = 3.0 / (8.0 * kPi) * ((1.0 - g * g) * (1.0 + mu * mu)) / ((2.0 + g * g) * pow(1.0 + g * g - 2.0 * g * mu, 1.5));
    vec3 depth = vec3(0.0), sum = vec3(0.0);
    float last = 0.0;
    for (int i = 0; i < 24; ++i) {
        float t = pow((float(i) + 1.0) / 24.0, 2.0) * len, step_len = t - last;
        vec3 p = o + d * (last + step_len * 0.5);
        last = t;
        float h = length(p) - kEarth;
        vec3 here = vec3(exp(-h / 8000.0), exp(-h / 1200.0), max(0.0, 1.0 - abs(h - 25000.0) / 15000.0)) * step_len;
        depth += here * 0.5;
        vec3 sunlit = sky_through(depth + sky_depth(p, sun));
        // (light scattered more than once, about as bright from every side)
        vec3 again = sky_through(depth) * 0.055 * (0.4 + 0.6 * max(sun.y, 0.0));
        sum += (kRayleigh * ray_phase * here.x + vec3(kMie * mie_phase) * here.y) * sunlit + (kRayleigh * here.x + vec3(kMie) * here.y) * again;
        depth += here * 0.5;
    }
    through = sky_through(depth);
    return sum;
}

const float kCloudLow = 1500.0, kCloudHigh = 2700.0;

float cloud_at(vec3 p, float seed, bool fine) {
    float h = clamp((p.y - kCloudLow) / (kCloudHigh - kCloudLow), 0.0, 1.0);
    vec3 q = vec3(p.x, 0.0, p.z);
    // where clouds stand at all, then each heap: flat below, rounded above
    float field = sky_fbm(q * 0.00016 + seed, 3);
    float heap = sky_fbm(vec3(p.x, p.y * 0.6, p.z) * 0.00085 + seed * 1.7, 4);
    float shape = heap + (field - 0.5) * 0.95 - 0.655;
    shape -= pow(h, 1.6) * 0.30 + (1.0 - smoothstep(0.0, 0.08, h)) * 0.35;
    if (shape <= -0.02) return 0.0;
    if (fine) {
        // (frayed: billows bitten out of the rim, finer ones out of those)
        float billow = abs(sky_fbm(p * 0.0042 + seed, 4) * 2.0 - 1.0);
        shape -= (1.0 - smoothstep(0.0, 0.20, shape)) * (0.06 + 0.22 * billow + 0.05 * sky_noise(p * 0.024));
    }
    return clamp(shape * 4.2, 0.0, 1.0);
}

float cloud_phase(float mu) {
    float a = 0.72, b = -0.20;
    float p = (1.0 - a * a) / pow(1.0 + a * a - 2.0 * a * mu, 1.5), q = (1.0 - b * b) / pow(1.0 + b * b - 2.0 * b * mu, 1.5);
    return mix(q, p, 0.45) / (4.0 * kPi);
}

float sky_clear = 1.0;  // how much of what lies behind the clouds is seen, after natural_sky: the sun's disc goes there

vec3 natural_sky(vec3 d, vec3 sun, float seed) {
    sky_clear = 1.0;
    const float kSun = 7.4;  // (with the film curve of the final step: the sky overhead as the reference has it)
    d = normalize(vec3(d.x, max(d.y, 0.0005), d.z));
    vec3 o = vec3(0.0, kEarth + 300.0, 0.0), through;
    vec3 sky = sky_air(d, sun, 1e9, through) * kSun;
    vec3 sun_here = sky_through(sky_depth(o + vec3(0.0, 2000.0, 0.0), sun)) * kSun;
    vec3 overhead_through, overhead = sky_air(vec3(0.0, 1.0, 0.0), sun, 1e9, overhead_through) * kSun;
    float mu = dot(d, sun);

    // thin ice streaks, 8 km up
    {
        float t = 8000.0 / (d.y + 0.035);
        vec2 at = d.xz * t * 0.00004;
        float turn = 0.6 + seed;
        at = mat2(cos(turn), -sin(turn), sin(turn), cos(turn)) * at;
        float bend = sky_fbm(vec3(at * 1.3, seed + 4.0), 3) - 0.5;
        float wisps = sky_fbm(vec3(at.x * 1.6 + bend * 0.8, at.y * 10.0 + bend * 2.2, seed), 6);
        float patches = smoothstep(0.42, 0.70, sky_fbm(vec3(at * 0.9, seed + 9.0), 3));
        float ice = smoothstep(0.42, 0.95, wisps) * patches * 0.75 * smoothstep(0.0, 0.10, d.y);
        vec3 lit = sun_here * (0.075 + 0.13 * cloud_phase(mu) * 4.0) + overhead * 0.6;
        sky = mix(sky, lit, ice);
        sky_clear *= 1.0 - 0.7 * ice;
    }

    // the heaps
    if (d.y > 0.012) {
        float start = kCloudLow / d.y, stop = kCloudHigh / d.y;
        if (start < 45000.0) {
            stop = min(stop, start + 9000.0);
            const int kSteps = 72;
            float step_len = (stop - start) / float(kSteps), t = start + step_len * sky_hash(d * 4096.0 + 3.0), clear = 1.0, seen = 0.0, weight = 0.0;
            vec3 light = vec3(0.0);
            float phase = cloud_phase(mu);
            for (int i = 0; i < kSteps && clear > 0.02; ++i, t += step_len) {
                vec3 p = d * t;
                float density = cloud_at(p, seed, true);
                if (density <= 0.0) continue;
                float shade = 0.0, reach = 45.0;
                vec3 s = p;
                for (int k = 0; k < 5; ++k) {
                    s += sun * reach;
                    shade += cloud_at(s, seed, k < 2) * reach;
                    reach *= 1.75;
                }
                float depth = shade * 0.022;
                float h = clamp((p.y - kCloudLow) / (kCloudHigh - kCloudLow), 0.0, 1.0);
                // (deep inside the light has been turned many times: it fades slowly and comes from every side)
                float direct = exp(-depth) * phase + exp(-depth * 0.25) * 0.045 + exp(-depth * 0.06) * 0.016;
                vec3 from_sky = overhead * mix(0.42, 0.80, h) + sun_here * vec3(0.0075, 0.0080, 0.0070) * (1.0 - h);
                float passed = exp(-density * 0.020 * step_len);
                light += clear * (1.0 - passed) * (sun_here * direct * 1.35 + from_sky);
                seen += t * clear * (1.0 - passed);
                weight += clear * (1.0 - passed);
                clear *= passed;
            }
            if (weight > 0.001) {
                vec3 air_through, air = sky_air(d, sun, seen / weight, air_through) * kSun;
                float far_fade = 1.0 - smoothstep(22000.0, 45000.0, start);
                sky = mix(sky, sky * clear + (light * air_through + air * (1.0 - clear)), far_fade);
                sky_clear *= mix(1.0, clear, far_fade);
            }
        }
    }
    return sky * vec3(1.08, 0.93, 1.02);  // (the reference's blue: a touch less green)
}
