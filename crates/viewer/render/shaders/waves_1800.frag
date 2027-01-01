#version 330 core
uniform sampler2DArray u_heights;   // cSmallWaveDisplacementMapY, one layer a slice
uniform float u_wave_time;          // cWaveTime
out vec4 o_slope;
void main() {
    ivec3 size = textureSize(u_heights, 0);
    ivec2 texel = ivec2(gl_FragCoord.xy);
    // The volume is sampled linearly in time and wraps.
    float at = fract(u_wave_time) * float(size.z) - 0.5;
    int first = int(floor(at));
    ivec2 slices = (ivec2(first, first + 1) + size.z) % size.z;
    float share = at - float(first);
    float height[4];
    ivec2 steps[4] = ivec2[4](ivec2(-1, 0), ivec2(1, 0), ivec2(0, -1), ivec2(0, 1));
    for (int i = 0; i < 4; ++i) {
        ivec2 there = (texel + steps[i] + size.xy) % size.xy;
        height[i] = mix(texelFetch(u_heights, ivec3(there, slices.x), 0).r,
                        texelFetch(u_heights, ivec3(there, slices.y), 0).r, share);
    }
    o_slope = vec4(height[0] - height[1], height[2] - height[3], 0.0, 0.0);
}
