#version 330 core
flat in mat4 v_back;
in vec2 v_at;
uniform sampler2D u_depth, u_crack, u_dent;
uniform vec4 u_marks[6];            // x, z, room, turn
uniform vec2 u_looks[6];            // 1 for a dent; how much of it shows
uniform int u_count, u_linear_out;
uniform float u_ground, u_high, u_lies;
uniform vec4 u_dust;                // x, z, half its width and depth
uniform vec3 u_rgb, u_sh[9], u_sun_dir, u_sun_col;
out vec4 frag;
@SUN_SHADOW@
const float FLAT = 0.02;            // of the building's height: a mark lies on what is no higher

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

// What falls on the level ground from the sky (scene_light.GLSL for a normal straight up).
vec3 sky_light() {
    return max(u_sh[0] + u_sh[1] + 2.0 * u_sh[6], vec3(0.0));
}

vec3 place(float depth) {
    vec4 at = v_back * vec4(v_at, depth * 2.0 - 1.0, 1.0);
    return at.xyz / at.w;
}

float grain(vec2 at) {
    vec2 cell = floor(at), in_it = at - cell;
    in_it *= in_it * (3.0 - 2.0 * in_it);
    vec4 four = fract(sin(vec4(0.0, 1.0, 57.0, 58.0) + dot(cell, vec2(1.0, 57.0))) * 43758.5453);
    return mix(mix(four.x, four.y, in_it.x), mix(four.z, four.w, in_it.x), in_it.y);
}

void main() {
    float depth = texelFetch(u_depth, ivec2(gl_FragCoord.xy), 0).r;
    vec3 world = place(min(depth, 0.999999));
    vec3 across = cross(dFdx(world), dFdy(world));
    float faces = depth < 1.0 ? abs(across.y) / max(length(across), 1e-12) : 1.0;
    if (depth >= 1.0) {             // nothing there: the ground beside the building
        vec3 near = place(0.0), way = world - near;
        float share = (u_ground - near.y) / way.y;
        if (abs(way.y) < 1e-9 || share <= 0.0) discard;
        world = near + way * share;
    }
    float over = (world.y - u_ground) / u_high;
    if (over < -FLAT || over > 1.0) discard;
    vec4 all = vec4(0.0);           // times its cover
    if (over < FLAT) for (int i = 0; i < u_count; ++i) {
        float c = cos(u_marks[i].w), s = sin(u_marks[i].w);
        vec2 off = (world.xz - u_marks[i].xy) / u_marks[i].z;
        off = vec2(c * off.x - s * off.y, s * off.x + c * off.y);
        if (max(abs(off.x), abs(off.y)) >= 1.0) continue;
        if (depth >= 1.0 && u_looks[i].x < 0.5) continue;   // only what is there can crack
        vec2 uv = off * 0.5 + 0.5;
        vec4 seen = u_looks[i].x > 0.5 ? textureLod(u_dent, uv, 0.0) : textureLod(u_crack, uv, 0.0);
        float cover = seen.a * u_looks[i].y * smoothstep(0.5, 0.8, faces);  // not up a wall
        all = vec4(pow(seen.rgb, vec3(2.2)), 1.0) * cover + all * (1.0 - cover);
    }
    vec2 from = (world.xz - u_dust.xy) / u_dust.zw;
    float room = 1.0 - smoothstep(0.55, 1.0, length(from)
        + 0.35 * (grain(from * 9.0) - 0.5) + 0.2 * (grain(from * 31.0) - 0.5));
    float cover = u_lies * room * faces * faces * (0.7 + 0.3 * grain(from * 23.0));
    all = vec4(u_rgb, 1.0) * cover + all * (1.0 - cover);
    if (all.a < 0.004) discard;
    vec2 clouds = cloud_shadow(world);
    float shines = min(shadow_pcf(world, u_shadow_radius), clouds.x) * clouds.y;
    vec3 sun = u_sun_col * max(normalize(u_sun_dir).y, 0.0) * shines;
    vec3 lit = all.rgb / all.a * (sky_light() + sun);
    frag = vec4(u_linear_out == 1 ? lit : agx_tonemap_srgb(lit), all.a);
}
