#version 330 core
uniform sampler2D u_scene;
uniform sampler2D u_glow;   // rgb: additive light, a: water
uniform sampler2D u_edges;
uniform float u_white_point;
uniform float u_peak;
uniform ivec2 u_size;
out vec4 frag;
ivec2 game_offset(ivec2 offset) { return ivec2(offset.x, -offset.y); }
@COLOR@
// Scene light at a neighbour; *covered* drops to 0 beside the backdrop.
vec3 light_at(ivec2 offset, inout float covered) {
    ivec2 p = ivec2(gl_FragCoord.xy) + game_offset(offset);
    if (any(lessThan(p, ivec2(0))) || any(greaterThanEqual(p, u_size))) {
        covered = 0.0;
        return vec3(0.0);
    }
    vec4 scene = texelFetch(u_scene, p, 0);
    covered = min(covered, scene.a);
    return clamp(to_normalized_2020(scene.rgb + texelFetch(u_glow, p, 0).rgb), 0.0, 1.0);
}
vec2 edges_at(ivec2 offset) {
    ivec2 p = clamp(ivec2(gl_FragCoord.xy) + game_offset(offset), ivec2(0), u_size - 1);
    return texelFetch(u_edges, p, 0).xy;
}
void main() {
    ivec2 here = ivec2(gl_FragCoord.xy);
    vec4 source = texelFetch(u_scene, here, 0);
    vec4 glow = texelFetch(u_glow, here, 0);
    frag = source;
    float covered = 1.0;
    vec3 b = light_at(ivec2(0, -1), covered);
    vec3 d = light_at(ivec2(-1, 0), covered);
    vec3 e = light_at(ivec2(0, 0), covered);
    vec3 f = light_at(ivec2(1, 0), covered);
    vec3 h = light_at(ivec2(0, 1), covered);
    if (covered < 0.999 || glow.a > 0.0) return;

    float lowest = min(min(min(d.g, e.g), min(f.g, b.g)), h.g);
    float highest = max(max(max(d.g, e.g), max(f.g, b.g)), h.g);
    float amount = clamp(min(lowest, 1.0 - highest) * APrxLoRcpF1(highest), 0.0, 1.0);
    float weight = APrxLoSqrtF1(amount) * u_peak;
    vec3 sharp = clamp(((b + d + f + h) * weight + e) * APrxMedRcpF1(1.0 + 4.0 * weight),
                       0.0, 1.0);

    vec2 contrasts = 0.25 * (edges_at(ivec2(0, 0)) + edges_at(ivec2(1, 0))
                             + edges_at(ivec2(0, 1)) + edges_at(ivec2(1, 1)));
    float keep = clamp(contrasts.x + contrasts.y, 0.0, 1.0);
    vec3 light = source.rgb + glow.rgb;
    frag.rgb = mix(from_normalized_2020(sharp), light, keep) - glow.rgb;
}
