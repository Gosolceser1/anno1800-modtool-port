#version 330 core
uniform sampler2D u_pyramid;        // only the level before is readable
uniform int u_level;
out vec4 o_nearest;
void main() {
    ivec2 last = textureSize(u_pyramid, u_level) - 1;
    float nearest = 0.0;
    for (int y = 0; y < 2; ++y)
        for (int x = 0; x < 2; ++x)
            nearest = max(nearest, texelFetch(
                u_pyramid, min(ivec2(gl_FragCoord.xy) * 2 + ivec2(x, y), last), u_level).r);
    o_nearest = vec4(nearest);
}
