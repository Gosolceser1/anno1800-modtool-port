#version 330 core
#define TILE 16
#define PARTS 4
#define NOTHING 99999999.0
#define ZERO_IS_NOTHING false
uniform sampler2D u_depth;      // the solid scene
uniform sampler2D u_after;      // with the see-through parts: cDepthTexAfterTransparent
uniform mat4 u_to_view;         // cMtxProjInv
uniform float u_empty;
// SampleDepth; the game counts the rows from the top. *at* is one of its pixels.
float depth_at(ivec2 at, ivec2 size) {
    if ((at.x & 1) == 1 && (at.y & 1) == 1) {
        at -= 1;                // the game's copy has every second pixel
        return texelFetch(u_after, ivec2(at.x, size.y - 1 - at.y), 0).r;
    }
    return texelFetch(u_depth, ivec2(at.x, size.y - 1 - at.y), 0).r;
}
vec3 seen_at(ivec2 at, ivec2 size, float depth) {
    vec2 screen = vec2(at) / vec2(size);
    screen.y = 1.0 - screen.y;
    vec4 point = u_to_view * vec4(vec3(screen, depth) * 2.0 - 1.0, 1.0);
    return point.xyz / point.w;
}

uniform vec2 u_reach;           // cProjDesc: near and far
layout(location = 0) out vec4 o_found;
void main() {
    ivec2 size = textureSize(u_depth, 0), first = ivec2(gl_FragCoord.xy) * TILE;
    vec2 found = vec2(u_reach.y, -u_reach.x);
    for (int y = 0; y < TILE; ++y) for (int x = 0; x < TILE; ++x) {
        ivec2 at = first + ivec2(x, y);
        if (at.x >= size.x || at.y >= size.y) continue;
        float depth = depth_at(at, size);
        if (depth >= u_empty || (ZERO_IS_NOTHING && depth == 0.0)) continue;
        float ahead = -seen_at(at, size, depth).z;
        found = min(found, vec2(ahead, -ahead));
    }
    o_found = vec4(found, 0.0, 0.0);
}
