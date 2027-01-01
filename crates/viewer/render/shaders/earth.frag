#version 330 core
in vec3 v_world;
uniform sampler2D u_earth;
uniform vec2 u_feet[8];
uniform int u_count, u_linear_out;
uniform float u_reach, u_tile, u_shown;
uniform vec3 u_sh[9], u_sun_dir, u_sun_col;
out vec4 frag;
@SUN_SHADOW@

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

void main() {
    vec3 earth = pow(texture(u_earth, v_world.xz / u_tile).rgb, vec3(2.2));
    float coarse = texture(u_earth, v_world.zx / (u_tile * 2.7) + 0.37).g;
    float around = 0.0;     // the patches melt into one
    for (int i = 0; i < u_count; ++i) {
        float away = distance(v_world.xz, u_feet[i]) / u_reach;
        around += pow(max(1.0 - away * away, 0.0), 2.0);
    }
    // It frays where the picture is dark: at its stones and cracks.
    float cover = smoothstep(0.10, 0.45, around + (coarse - 0.35) * 0.5 * step(0.001, around));
    if (cover <= 0.0) discard;
    vec2 clouds = cloud_shadow(v_world);
    float shines = min(shadow_pcf(v_world, u_shadow_radius), clouds.x) * clouds.y;
    vec3 sun = u_sun_col * max(normalize(u_sun_dir).y, 0.0) * shines;
    vec3 lit = earth * (sky_light() + sun);
    frag = vec4(u_linear_out == 1 ? lit : agx_tonemap_srgb(lit), cover * u_shown);
}
