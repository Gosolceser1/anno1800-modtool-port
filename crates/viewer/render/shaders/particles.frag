#version 330 core
// The particles of both games: app/gl_particles.py, whose notes name the shipped shader of each
// step. particles.rs puts the game's own lines (GAME_117) behind the first one.
in vec2 v_uv;
in vec4 v_color;
in vec3 v_next;
in vec3 v_normal;
in float v_occlusion;
flat in vec4 v_quat;
uniform sampler2D u_tex;
uniform int u_additive;
uniform int u_stored;     // 1: the target holds colours as a screen has them, not light
uniform int u_lit;
uniform vec3 u_ambient;   // cLgtAmbient
uniform vec3 u_diffuse;   // cLgtDiffuse
uniform vec3 u_sun;       // world direction toward the sun (-cLgtDirection)
uniform int u_occlude;
// The numbers of the game's shader (particle_rules.rs Shares).
uniform float u_clear;
uniform vec2 u_shares;       // AMBIENT_FACTOR, DIFFUSE_FACTOR
uniform float u_falls;       // the power of nDotL
uniform float u_gamma;       // GammaToLinear
uniform float u_night_left;   // particle_playback.night_share
uniform int u_shadowed;       // particle_shadow.falls_on
uniform float u_shadow_influence;
in vec3 v_world;
layout(location = 0) out vec4 frag;
layout(location = 1) out vec4 cover;     // black, for gl_hdr.draw_covering

in float v_width;
in float v_depth;
uniform sampler2D u_behind;    // the scene's depth
uniform int u_soft;
uniform vec2 u_soft_edge;      // share of the width, most metres
uniform vec4 u_from_depth;     // of the projection: [2][2], [3][2], [2][3], [3][3]
uniform float u_behind_step;   // pixels of the scene for one that is drawn (gl_thin_layer)
float soft_edge() {
    if (u_soft == 0) return 1.0;
    float there = texelFetch(u_behind, ivec2(gl_FragCoord.xy * u_behind_step), 0).r
                * 2.0 - 1.0;
    float scene = (there * u_from_depth.w - u_from_depth.y)
                / (there * u_from_depth.z - u_from_depth.x);
    return clamp((scene - v_depth) / min(u_soft_edge.y, u_soft_edge.x * v_width), 0.0, 1.0);
}
@SUN_SHADOW@
uniform int u_dust_shades;
uniform sampler2D u_dust_map;
uniform mat4 u_dust_from_world;

// dust_shade.before: how much dust lies between the sun and this place.
float dust_before(sampler2D map, vec3 at) {
    if (any(lessThan(at.xy, vec2(0.0))) || any(greaterThan(at.xy, vec2(1.0)))) return 0.0;
    vec3 found = textureLod(map, at.xy, 0.0).rgb;
    if (found.x < 0.001) return 0.0;
    float mean = found.y / found.x;
    float spread = sqrt(max(found.z / found.x - mean * mean, 1e-5));
    return found.x / (1.0 + exp(-1.7 * (at.z - mean) / spread));
}

float dust_leaves(vec3 world) {
    if (u_dust_shades == 0) return 1.0;
    float dust = dust_before(u_dust_map, (u_dust_from_world * vec4(world, 1.0)).xyz);
    return mix(exp(-1.1 * dust), exp(-0.16 * dust), 0.55);
}

// What the dust, the shadow and Anno 1800's clouds leave of the sun (particle_shadow.sun_left).
float sun_left() {
    float dust = dust_leaves(v_world);
    if (u_shadowed == 0) return dust;
    vec2 clouds = cloud_shadow(v_world);
    float shadow = min(shadow_pcf(v_world, u_shadow_radius), clouds.x);
    return dust * mix(1.0 - u_shadow_influence, 1.0, shadow) * clouds.y;
}
// As finish.frag: Blender AgX view transform approximation (linear Rec.709 -> display sRGB)
vec3 agx_default_contrast(vec3 x) {
    vec3 x2 = x * x;
    vec3 x4 = x2 * x2;
    return + 15.5     * x4 * x2
           - 40.14    * x4 * x
           + 31.96    * x4
           - 6.868    * x2 * x
           + 0.4298   * x2
           + 0.1191   * x
           - 0.00232;
}

vec3 agx_tonemap_srgb(vec3 val) {
    const mat3 agx_mat = mat3(
        0.842479062253094, 0.0423282422610123, 0.0423756549057051,
        0.0784335999999992, 0.878468636469772, 0.0784336,
        0.0792237451477643, 0.0791661274605434, 0.879142973793104);
    const mat3 agx_mat_inv = mat3(
        1.19687900512017, -0.0528968517574562, -0.0529716355144438,
        -0.0980208811401368, 1.15190312990417, -0.0980434501171241,
        -0.0990297440797205, -0.0989611768448433, 1.15107367264116);
    val = agx_mat * max(val, vec3(1e-6));
    val = clamp((log2(val) + 12.47393) / 16.5, 0.0, 1.0);
    val = agx_default_contrast(val);
    val = clamp(agx_mat_inv * val, 0.0, 1.0);
    return val;
}

uniform int u_movie;             // 0: a still sprite

uniform int u_bumped;
uniform sampler2D u_normal_map;
in vec3 v_tangent;
in vec3 v_bitangent;
#ifdef GAME_117
vec3 stored_normal(vec2 at) { return textureGrad(u_normal_map, at, dFdx(v_uv), dFdy(v_uv)).xyz; }
#else
vec3 stored_normal(vec2 at) {
    return (u_movie != 0 ? textureLod(u_normal_map, at, 0.0) : texture(u_normal_map, at)).xyz;
}
#endif
// now, next: the places the two frames of a flipbook are read at.
vec3 sprite_normal(vec2 now, vec2 next) {
    if (u_bumped == 0) return normalize(v_normal);
    vec3 local = stored_normal(now);
    if (u_movie != 0) {
        local.xy = mix(local, stored_normal(next), v_next.z).xy * 2.0 - 1.0;
        local.z = sqrt(1.0 - clamp(dot(local.xy, local.xy), 0.0, 1.0));
    } else {
        local = local * 2.0 - 1.0;
    }
    local = normalize(local);
    // The corners run clockwise, the front in Direct3D and the back here.
    vec3 down = gl_FrontFacing ? -v_bitangent : v_bitangent;
    return normalize(local.x * v_tangent + local.y * down + local.z * v_normal);
}

#ifdef GAME_117
uniform sampler2D u_motion;
uniform float u_motion_by;       // MovieMotionMultiplier
uniform vec3 u_grid;             // flipbook columns, rows, frames
uniform int u_lamp_count;        // particle_lamps_117.strongest
uniform vec4 u_lamp_place[32];     // place, reach; particle_lamps.rs ROOM
uniform vec4 u_lamp_colour[32];    // colour, the lamp's own radius
uniform vec4 u_lamp_back[32];      // SpotLight::Direction, Phi
uniform vec4 u_lamp_delta[32];     // Delta; 0: it shines to all sides
uniform mat4 u_view;
uniform sampler2D u_albedo_ramp;
uniform sampler2D u_emissive_ramp;
uniform sampler2D u_rtbk;
uniform sampler2D u_lbtf;
uniform int u_maps;              // 1 albedo ramp, 2 emissive ramp, 4 6-way light maps, 8 motion
uniform float u_emissive_intensity;
uniform float u_least_glow;
#ifdef MOVES_DEPTH
uniform float u_depth_scale;     // DepthScale, metres
#endif
uniform float u_ramp_level;
uniform float u_least_way;
uniform float u_night_glow;      // cNightGlowBrightness
uniform float u_unexposed;       // particle_117.exposure_bypass
vec4 linear(vec4 t) { return vec4(pow(t.rgb, vec3(u_gamma)), t.a); }
// ApplyMotionVectors (particle_117.flowed): the places the two frames are read at.
void flow(inout vec2 now, inout vec2 next) {
    vec2 tiles = u_grid.xy;
    vec2 step1 = (texture(u_motion, now).xy * 2.0 - 1.0) * vec2(1.0, -1.0) * u_motion_by / tiles;
    vec2 step2 = (texture(u_motion, next).xy * 2.0 - 1.0) * vec2(1.0, -1.0) * u_motion_by / tiles;
    vec2 low1 = floor(now * tiles) / tiles, high1 = ceil(now * tiles) / tiles;
    vec2 low2 = floor(next * tiles) / tiles, high2 = ceil(next * tiles) / tiles;
    now = clamp(now - step1 * v_next.z, low1, high1);
    next = clamp(next + step2 * (1.0 - v_next.z), low2, high2);
}
vec4 texel(sampler2D tex, vec2 at) { return linear(textureGrad(tex, at, dFdx(v_uv), dFdy(v_uv))); }
vec4 frames(sampler2D tex, vec2 now, vec2 next) {
    return mix(texel(tex, now), texel(tex, next), v_next.z);
}
// functions_light.fxh GetPointLightAttenuation (particle_lamps_117.attenuation).
float reaches(float range, float radius, float away) {
    float r2 = radius * radius, d2 = away * away;
    return 2.0 / (r2 + d2 + away * sqrt(d2 + r2)) * clamp(1.0 - d2 / (range * range), 0.0, 1.0);
}
vec3 rotate(vec4 q, vec3 v) {
    vec3 t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}
// particle_117.six_way_factor; D3D view space has z into the screen.
float six_way(vec3 to_light, vec3 rtbk, vec3 lbtf) {
    vec3 d = mat3(u_view) * to_light;
    d.z = -d.z;
    if (length(d) < u_least_way) return 0.0;
    d = normalize(d).xzy;
    d = normalize(rotate(vec4(-v_quat.xyz, v_quat.w), d)).xzy;
    vec3 w = vec3(d.x >= 0.0 ? rtbk.x : lbtf.x, d.y >= 0.0 ? rtbk.y : lbtf.y,
                  d.z >= 0.0 ? rtbk.z : lbtf.z);
    return dot(d * d, w);
}
void main() {
    // SampleMovieTexture: the two frames mix in premultiplied alpha.
    vec2 now = v_uv, next = v_next.xy;
    if ((u_maps & 8) != 0) flow(now, next);
    vec4 t1 = texel(u_tex, now);
    vec4 tex = t1;
    if (v_next.z > 0.0) {
        vec4 t2 = texel(u_tex, next);
        tex = mix(vec4(t1.rgb * t1.a, t1.a), vec4(t2.rgb * t2.a, t2.a), v_next.z);
        if (tex.a > 0.0) tex.rgb /= tex.a;
    }
    vec3 stored = sqrt(tex.rgb);   // FastLinearToGamma: where the ramps are read
    vec4 glow = vec4(0.0);
    if ((u_maps & 2) != 0) {
        glow = linear(textureLod(u_emissive_ramp, vec2(stored.g, 0.5), u_ramp_level));
        glow.a *= clamp((glow.a - u_least_glow) / (1.0 - u_least_glow), 0.0, 1.0) * u_emissive_intensity;
    }
    if ((u_maps & 1) != 0)
        tex.rgb = linear(textureLod(u_albedo_ramp, vec2(stored.r, 0.5), u_ramp_level)).rgb;
    vec4 c = v_color * tex;
    if (c.a < u_clear) discard;
#ifdef MOVES_DEPTH
    // particle_bindless.fx 1941-1944: the soft edge below still takes the place before.
    float away = v_depth + u_depth_scale * (frames(u_lbtf, now, next).a - 0.5);
    if (away <= 0.0) discard;
    float deep = (u_from_depth.y - away * u_from_depth.x) / (u_from_depth.w - away * u_from_depth.z);
    gl_FragDepth = clamp(deep * 0.5 + 0.5, 0.0, 1.0);
#endif
    c.a *= soft_edge();
    vec3 light = vec3(u_night_glow);
    if (u_additive == 0) {
        float sunny = sun_left();
        vec3 ambient = vec3(1.0), diffuse = vec3(sunny);
        if (u_lit == 1) {
            ambient = u_ambient;
            diffuse = u_diffuse * sunny;
            if ((u_maps & 4) != 0) {
                vec3 rtbk = frames(u_rtbk, now, next).rgb, lbtf = frames(u_lbtf, now, next).rgb;
                diffuse *= six_way(u_sun, rtbk, lbtf);
                ambient *= dot(rtbk, vec3(1.0)) + dot(lbtf, vec3(1.0));
                for (int i = 0; i < u_lamp_count; ++i) {
                    vec3 way = u_lamp_place[i].xyz - v_world;
                    float away = max(length(way), 1e-6), cone = 1.0;
                    if (u_lamp_delta[i].x != 0.0) {
                        cone = dot(way / away, u_lamp_back[i].xyz) - u_lamp_back[i].w;
                        cone = clamp(cone * u_lamp_delta[i].x, 0.0, 1.0);
                    }
                    diffuse += u_lamp_colour[i].rgb
                             * reaches(u_lamp_place[i].w, u_lamp_colour[i].w, away)
                             * cone * cone * six_way(way / away, rtbk, lbtf);
                }
            } else {
                diffuse *= pow(abs(dot(sprite_normal(now, next), u_sun) * 0.5 + 0.5), u_falls);
            }
        }
        if (u_occlude == 1) diffuse *= clamp(1.0 - v_occlusion, 0.0, 1.0);
        light = ambient * u_shares.x + diffuse * u_shares.y;
    }
    frag = vec4((c.rgb * light + glow.rgb * glow.a) * u_unexposed, c.a);
    if (u_stored == 1) frag.rgb = agx_tonemap_srgb(frag.rgb);
    cover = vec4(u_additive == 1 ? 0.0 : 1.0, 0.0, 0.0, c.a);
}
#else
uniform float u_sun_share;
// functions_particle.fxh SampleMovieTexture reads a flipbook's first level only.
vec4 picture(vec2 at) {
    return u_movie != 0 ? textureLod(u_tex, at, 0.0) : texture(u_tex, at);
}
void main() {
    // SampleMovieTexture: a flipbook mixes this frame and the next by the
    // particle's fractional frame.
    vec4 tex = picture(v_uv);
    if (v_next.z > 0.0) tex = mix(tex, picture(v_next.xy), v_next.z);
    tex.rgb = pow(tex.rgb, vec3(u_gamma));   // functions.fxh GammaToLinear
    vec4 c = v_color * tex;
    // particle.fx: large areas of a particle texture have alpha 0.
    if (c.a < u_clear) discard;
    c.a *= soft_edge();
    // Additive sprites have no ambient / diffuse split (particle.fx).
    vec3 light = vec3(u_shares.x + u_shares.y);
    if (u_additive == 0) {
        vec3 ambient = vec3(1.0), diffuse = vec3(1.0);
        if (u_lit == 1) {
            // Modified nDotL: sprites facing away from the sun look less flat.
            float ndl = pow(clamp(dot(sprite_normal(v_uv, v_next.xy), u_sun) * 0.5 + 0.5, 0.0, 1.0), u_falls);
            ambient = u_ambient;
            diffuse = mix(vec3(1.0), u_diffuse, u_sun_share) * ndl;
        }
        diffuse *= sun_left();
        if (u_occlude == 1) diffuse *= clamp(1.0 - v_occlusion, 0.0, 1.0);
        light = ambient * u_shares.x + diffuse * u_shares.y;
    }
    frag = vec4(c.rgb * light * u_night_left, c.a);
    if (u_stored == 1) frag.rgb = agx_tonemap_srgb(frag.rgb);
    cover = vec4(u_additive == 1 ? 0.0 : 1.0, 0.0, 0.0, c.a);
}
#endif
