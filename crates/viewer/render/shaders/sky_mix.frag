#version 330 core
// One side of one level of two skies, blended (functions_pbr_lighting.fxh:154 and :193 of Anno 1800 blend what they
// read of the two; both ways are the same, because reading between texels only adds shares of them).
in vec2 v_uv;
out vec4 frag;
uniform samplerCube u_first;
uniform samplerCube u_second;
uniform float u_share;
uniform float u_level;
uniform int u_side;

vec3 towards(vec2 at) { // the sides of a cube as OpenGL has them
    if (u_side == 0) return vec3(1.0, -at.y, -at.x);
    if (u_side == 1) return vec3(-1.0, -at.y, at.x);
    if (u_side == 2) return vec3(at.x, 1.0, at.y);
    if (u_side == 3) return vec3(at.x, -1.0, -at.y);
    if (u_side == 4) return vec3(at.x, -at.y, 1.0);
    return vec3(-at.x, -at.y, -1.0);
}

void main() {
    vec3 way = towards(v_uv * 2.0 - 1.0);
    frag = mix(textureLod(u_first, way, u_level), textureLod(u_second, way, u_level), u_share);
}
