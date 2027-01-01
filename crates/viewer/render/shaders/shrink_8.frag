#version 330 core
#define TILE 16
#define PARTS 4
#define NOTHING 99999999.0
#define ZERO_IS_NOTHING false
uniform sampler2D u_from[8];
layout(location = 0) out vec4 o_found[8];
void main() {
    ivec2 size = textureSize(u_from[0], 0), first = ivec2(gl_FragCoord.xy) * TILE;
    vec4 low[8];
    for (int i = 0; i < 8; ++i) low[i] = vec4(NOTHING);
    for (int y = 0; y < TILE; ++y) for (int x = 0; x < TILE; ++x) {
        ivec2 at = first + ivec2(x, y);
        if (at.x >= size.x || at.y >= size.y) continue;
        low[0] = min(low[0], texelFetch(u_from[0], at, 0));
        low[1] = min(low[1], texelFetch(u_from[1], at, 0));
        low[2] = min(low[2], texelFetch(u_from[2], at, 0));
        low[3] = min(low[3], texelFetch(u_from[3], at, 0));
        low[4] = min(low[4], texelFetch(u_from[4], at, 0));
        low[5] = min(low[5], texelFetch(u_from[5], at, 0));
        low[6] = min(low[6], texelFetch(u_from[6], at, 0));
        low[7] = min(low[7], texelFetch(u_from[7], at, 0));
        }
    for (int i = 0; i < 8; ++i) o_found[i] = low[i];
}
