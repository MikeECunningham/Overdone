#version 150
// Overgrowth Online, crxhvrd. Adapted for Overdone and Lichenthrope.
// SPDX-License-Identifier: Apache-2.0
#extension GL_ARB_shading_language_420pack : enable
// Overgrowth Online: the computed sky's box, seen from its middle (natural_sky.frag)
uniform mat4 mvp_mat;

in vec3 vert_coord;
in vec2 tex_coord;

out vec3 direction;

void main() {
    gl_Position = mvp_mat * vec4(vert_coord, 1.0);
    direction = vert_coord;
}
