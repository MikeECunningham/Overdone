#version 150
// Overgrowth Online, crxhvrd. Adapted for Overdone and Lichenthrope.
// SPDX-License-Identifier: Apache-2.0
#extension GL_ARB_shading_language_420pack : enable
uniform vec3 sun_dir;
uniform float sky_seed;

#include "natural_sky.glsl"

in vec3 direction;

#pragma bind_out_color
out vec4 out_color;

void main() {
    vec3 sky = natural_sky(normalize(direction), normalize(sun_dir), sky_seed);
    out_color = vec4(sky, sky_clear);  // (read only where the sky itself is drawn, envobject.frag)
}
