//   Copyright 2022 Wolfire Games LLC
//
//   Licensed under the Apache License, Version 2.0 (the "License");
//   you may not use this file except in compliance with the License.
//   You may obtain a copy of the License at
//
//       http://www.apache.org/licenses/LICENSE-2.0
//
//   Unless required by applicable law or agreed to in writing, software
//   distributed under the License is distributed on an "AS IS" BASIS,
//   WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
//   See the License for the specific language governing permissions and
//   limitations under the License.
//
//-----------------------------------------------------------------------------
#version 150
#extension GL_ARB_shading_language_420pack : enable

#ifdef BILLBOARD_QUAD
// Generate the same strip as billboard.geom directly from the four vertex IDs.
uniform vec2 billboardDim;
uniform mat4 mv;
uniform mat4 p;
uniform float scale;
out vec2 uv;

void main() {
    uv = vec2(1 - (gl_VertexIndex & 1), gl_VertexIndex >> 1);
    vec2 offset = (uv - vec2(0.5)) * billboardDim * scale;
    vec4 origin = mv[3];
    #ifdef SCREENSPACE_SCALING
        gl_Position = p * origin;
        gl_Position.xy += offset * gl_Position.w;
    #else
        gl_Position = p * (origin + vec4(offset, 0, 0));
    #endif
    #ifdef FLIP_Y
        uv.y = 1.0 - uv.y;
    #endif
}
#else
in vec3 vert_attrib;
void main() {
    gl_Position = vec4(vert_attrib, 1.0);
}
#endif
