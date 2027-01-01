#version 330 core
#define MULTISAMPLED @MULTISAMPLED@
#if MULTISAMPLED
uniform sampler2DMS u_scene;
uniform sampler2DMS u_glow;
#else
uniform sampler2D u_scene;
uniform sampler2D u_glow;
#endif
uniform float u_white_point;
uniform float u_edge_threshold;
uniform ivec2 u_size;
out vec4 frag;
ivec2 game_offset(ivec2 offset) { return ivec2(offset.x, -offset.y); }
@COLOR@
// smaa.fx reads the frame before it is smoothed: one sample of it here.
float luma_at(ivec2 offset) {
    ivec2 p = clamp(ivec2(gl_FragCoord.xy) + game_offset(offset), ivec2(0), u_size - 1);
    vec3 color = texelFetch(u_scene, p, 0).rgb + texelFetch(u_glow, p, 0).rgb;
    return brightness_2020(pq_curve(to_normalized_2020(color)));
}
void main() {
    float center = luma_at(ivec2(0, 0));
    float left1 = luma_at(ivec2(-1, 0));
    float top1 = luma_at(ivec2(0, -1));
    vec2 contrast = abs(vec2(center) - vec2(left1, top1));
    float direct = max(max(contrast.x, contrast.y),
                       max(abs(center - luma_at(ivec2(0, 1))),
                           abs(center - luma_at(ivec2(1, 0)))));
    vec2 largest = max(vec2(direct), vec2(abs(left1 - luma_at(ivec2(-2, 0))),
                                          abs(top1 - luma_at(ivec2(0, -2)))));
    bvec2 candidate = greaterThan(contrast, vec2(u_edge_threshold));
    bvec2 dominant = greaterThan(contrast, 0.5 * largest);
    bool edge = (candidate.x && dominant.x) || (candidate.y && dominant.y);
    frag = edge ? vec4(contrast, 0.0, 0.0) : vec4(0.0);
}
