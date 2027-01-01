#version 330 core
uniform sampler2D u_depth;
//CAMERA
//DEPTH
out vec4 o_nearest;
float at(ivec2 texel) {
    float depth = texelFetch(u_depth, texel, 0).r;
    return depth < 1.0 ? near_first(distance_at(depth)) : 0.0;
}
float without_holes(ivec2 texel, ivec2 size) {      // SampleDepthFixHoles
    float least = 999999.0;
    if (texel.x > 0) least = min(least, at(texel - ivec2(1, 0)));
    if (texel.y > 0) least = min(least, at(texel - ivec2(0, 1)));
    if (texel.x < size.x - 1) least = min(least, at(texel + ivec2(1, 0)));
    if (texel.y < size.y - 1) least = min(least, at(texel + ivec2(0, 1)));
    return max(at(texel), least);
}
void main() {
    ivec2 size = textureSize(u_depth, 0);
    float nearest = 0.0;
    for (int y = 0; y < 2; ++y)
        for (int x = 0; x < 2; ++x)
            nearest = max(nearest, without_holes(
                min(ivec2(gl_FragCoord.xy) * 2 + ivec2(x, y), size - 1), size));
    o_nearest = vec4(nearest);
}
