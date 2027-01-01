#version 330 core
// ssr.fx csTemporalResolve: amd_ffx_denoiser_reflections_resolve_temporal.fxh. What the pictures before have found
// stays for the most part, where the same water was seen.
uniform sampler2D u_mask;
uniform sampler2D u_mask_depth;
uniform sampler2D u_mask_before;
uniform sampler2D u_smooth;
uniform sampler2D u_ways;           // how far each ray went
uniform sampler2D u_before;
uniform int u_has_before;
uniform mat4 u_proj_before;
uniform mat4 u_view_before;
uniform float u_rough_limit;
uniform sampler2D u_went;           // how far what moves by itself did, as movement.frag has it
uniform int u_has_went;             // never for water (ssr.fx LoadHistoryUV: isGbuf)
uniform int u_downscale;
//CAMERA
//DEPTH
layout(location = 0) out vec4 o_color;
layout(location = 1) out vec4 o_varies;     // this pixel wants a ray of its own the next time
vec4 fetched(sampler2D own, ivec2 at) {     // nothing is beyond the edge
    return at == clamp(at, ivec2(0), textureSize(own, 0) - 1) ? texelFetch(own, at, 0) : vec4(0.0);
}
float light_of(vec3 own) { return max(dot(own, vec3(@LIGHT_R@, @LIGHT_G@, @LIGHT_B@)), @LIGHT_LEAST@); }
void main() {
    ivec2 texel = ivec2(gl_FragCoord.xy);
    vec4 own = texelFetch(u_smooth, texel, 0);
    vec4 water = texelFetch(u_mask, texel, 0);
    float depth = texelFetch(u_mask_depth, texel, 0).r;
    o_color = own;
    o_varies = vec4(0.0);
    if (depth >= 1.0 || water.a >= u_rough_limit) return;
    vec4 sum = vec4(0.0), squares = vec4(0.0);
    for (int x = -1; x <= 1; ++x)
        for (int y = -1; y <= 1; ++y) {
            vec4 one = fetched(u_smooth, texel + ivec2(x, y));
            sum += one;
            squares += one * one;
        }
    vec4 spread = sqrt(max((squares - sum * sum / 9.0) / 8.0, 0.0)) * @SPREAD@;
    vec2 size = vec2(textureSize(u_mask, 0));
    vec3 at = view_at(gl_FragCoord.xy / size, distance_at(depth));
    if (water.a <= @FOLLOWS_HIT@) {         // straight on behind the water: where the mirrored thing seems to be
        float far = length(at);
        at *= (far + texelFetch(u_ways, texel, 0).r) / far;
    }
    vec3 place = transpose(mat3(u_view)) * (at - u_view[3].xyz);
    vec4 clip = u_proj_before * (u_view_before * vec4(place, 1.0));
    vec2 there = clip.xy / clip.w * 0.5 + 0.5;
    if (u_has_went == 1 && water.a > @FOLLOWS_HIT@) {
        ivec2 whole = texel << u_downscale;
        vec4 went = texelFetch(u_went, whole, 0);
        if (went.w > 0.0) there = (vec2(whole) + 0.5) / vec2(textureSize(u_went, 0)) + went.xy * 0.5;
    }
    float weight = 0.0;
    vec4 kept = vec4(0.0);
    if (u_has_before == 1 && all(greaterThan(there, vec2(0.0))) && all(lessThan(there, vec2(1.0)))) {
        ivec2 from = ivec2(size * there);
        vec4 last = fetched(u_mask_before, from);
        vec4 extent = spread + @SPREAD_LEAST@;
        vec4 off = fetched(u_before, from) - own;
        vec4 share = abs(off / extent);
        float most = max(max(share.x, share.y), max(share.z, share.w));
        kept = own + (most > 1.0 ? off / most : off);
        float alike = dot(normalize(water.xyz * 2.0 - 1.0), normalize(last.xyz * 2.0 - 1.0));
        weight = clamp(@KEEPS@ * pow(clamp(@NORMAL_SCALE@ * alike, 0.0, 1.0), @NORMAL_TIME@)
                     * (1.0 - smoothstep(@ROUGH_LEAST@, @ROUGH_MOST@, abs(water.a - last.a))), 0.0, 1.0);
    }
    vec4 mixed = mix(own, kept, weight);
    if (any(isnan(mixed))) discard;
    o_color = mixed;
    float before = light_of(fetched(u_before, texel).rgb), now = light_of(mixed.rgb);
    o_varies = vec4(abs(before - now) / max(before, now) > @VARIES@ ? 1.0 : 0.0);
}
