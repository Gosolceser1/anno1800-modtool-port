#version 330 core
#define TILE 16
#define PARTS 4
#define NOTHING 99999999.0
#define ZERO_IS_NOTHING false
uniform sampler2D u_from[1];
layout(location = 0) out vec4 o_found[1];
void main() {
    ivec2 size = textureSize(u_from[0], 0), first = ivec2(gl_FragCoord.xy) * TILE;
    vec4 low[1];
    for (int i = 0; i < 1; ++i) low[i] = vec4(NOTHING);
    for (int y = 0; y < TILE; ++y) for (int x = 0; x < TILE; ++x) {
        ivec2 at = first + ivec2(x, y);
        if (at.x >= size.x || at.y >= size.y) continue;
        low[0] = min(low[0], texelFetch(u_from[0], at, 0));
        }
    for (int i = 0; i < 1; ++i) o_found[i] = low[i];
}
