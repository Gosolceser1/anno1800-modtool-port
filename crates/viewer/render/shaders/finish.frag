
#version @VERSION@ core
#define MULTISAMPLED_COLOR @MULTISAMPLED_COLOR@
#define MULTISAMPLED_DEPTH @MULTISAMPLED_DEPTH@
#define ONCE_A_PIXEL @ONCE_A_PIXEL@     // the average of all samples, without their depth
in vec2 v_uv;
#if MULTISAMPLED_COLOR
uniform sampler2DMS u_scene;
uniform sampler2DMS u_glow;
#define COLOR_SAMPLE gl_SampleID
#else
uniform sampler2D u_scene;
uniform sampler2D u_glow;
#define COLOR_SAMPLE 0
#endif
#if MULTISAMPLED_DEPTH
uniform sampler2DMS u_depth;
#define DEPTH_SAMPLE gl_SampleID
#else
uniform sampler2D u_depth;
#define DEPTH_SAMPLE 0
#endif
uniform vec3 u_background;
uniform int u_game_light;
uniform float u_exposure;
uniform int u_samples;           // of the colour textures, 1 without edge smoothing
out vec4 frag;

// Blender AgX view transform approximation (linear Rec.709 -> display sRGB)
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

// Of the dot in work, for what the scene hides: the background is the viewer's own.
vec3 g_noise = vec3(0.0);
// `game_tonemap`, from the shaders of the game (curves.rs).
@CURVES@

@GRADE@

uniform int u_bloom_game;        // 0: none, 1: Anno 117, 2: Anno 1800
uniform sampler2D u_bloom_first;
uniform sampler2D u_bloom_second; // 1800: the wider blur; 117: the lens flare
uniform sampler2D u_bloom_dirt;  // 117
uniform vec3 u_bloom_factors;    // 1800: scene, first, second; 117: bloom, flare, dirt
vec3 bloom_light(vec2 uv) {
    if (u_bloom_game == 2) {
        vec2 at = uv + vec2(-0.5, 0.5) / vec2(textureSize(u_bloom_first, 0));
        return u_bloom_factors.y * texture(u_bloom_first, at).rgb
             + u_bloom_factors.z * texture(u_bloom_second, at).rgb;
    }
    if (u_bloom_game == 1) {
        vec3 dirt = textureLod(u_bloom_dirt, vec2(uv.x, 1.0 - uv.y), 0.0).rgb;
        return mix(vec3(1.0), dirt, u_bloom_factors.z)
             * (u_bloom_factors.x * texture(u_bloom_first, uv).rgb
                + u_bloom_factors.y * texture(u_bloom_second, uv).rgb);
    }
    return vec3(0.0);
}


uniform sampler2D u_noise;
uniform float u_noise_strength;  // 0: no noise
uniform int u_frame_height;
// FixBanding of both games; they count the rows from the top. Anno 1800 adds it to the colour of
// the screen, Anno 117 to the light before that.
vec3 banding(ivec2 here) {
    if (u_noise_strength == 0.0) return vec3(0.0);
    ivec2 at = ivec2(here.x, u_frame_height - 1 - here.y) % textureSize(u_noise, 0);
    return vec3((texelFetch(u_noise, at, 0).r * 2.0 - 1.0) * u_noise_strength);
}

@GROUND@
// *bloom*: Anno 117 adds it to the graded colour, Anno 1800 to the raw light.
vec3 display_of(vec3 c, vec3 bloom) {
    return u_game_light == 1 ? game_tonemap(color_grade(c) + bloom)
         : u_game_light == 2 ? game_tonemap(c * (u_bloom_game == 2 ? u_bloom_factors.x : 1.0)
                                                + bloom)
         : agx_tonemap_srgb(c);
}
vec3 bloom_here() {
#if MULTISAMPLED_COLOR
    return bloom_light(gl_FragCoord.xy / vec2(textureSize(u_scene)));
#else
    return bloom_light(gl_FragCoord.xy / vec2(textureSize(u_scene, 0)));
#endif
}
// The viewer's background with the ground on it. *cover*: how much of it the scene hides.
vec3 backdrop(float cover) {
    if (cover >= 1.0) return u_background;
    return with_ground(u_background);
}
vec3 linear(vec3 shown) { return pow(shown, vec3(2.2)); }
// What a sample shows: all of its light, that which only adds (flames, the halo of a lamp, the flare
// of the sun) too, and as much of the background behind it as it leaves free, both in linear display
// light, as Blender's viewport shows a frame with alpha (overlay_background.bsl.hh,
// gpu_shader_display_transform_frag.glsl). *left*: how much of it the background is, 0 to 1.
vec3 over_background(vec3 light, float a, vec3 noise, out float left) {
    vec3 bloom = u_game_light == 0 ? vec3(0.0) : bloom_here();
    if (u_game_light == 1) {
        g_noise = noise * a;
        noise = vec3(0.0);
    }
    vec3 shown = clamp(display_of(light, bloom) + noise * a, 0.0, 1.0);
    g_noise = vec3(0.0);
    left = 0.0;
    if (a >= 1.0) return shown;
    // The game's black is not always 0, and the background has none of it.
    vec3 black = u_game_light == 0 ? vec3(0.0) : linear(display_of(vec3(0.0), vec3(0.0)));
    vec3 behind = linear(backdrop(a)) * (1.0 - a);
    vec3 both = max(linear(shown) - black * (1.0 - a), vec3(0.0)) + behind;
    left = dot(behind, vec3(1.0)) / max(dot(both, vec3(1.0)), 1e-6);
    vec3 found = clamp(pow(both, vec3(1.0 / 2.2)), 0.0, 1.0);
    float rim = a > 0.0 ? ground_of_region() : 0.0;
    if (rim <= 0.0) return found;
    // Where the ground of a region ends it goes straight over into the background. The curve and the table of a game
    // give a light that is dimmed first another hue: a yellow band. So they get all of its light, and the share comes
    // after them. OURS: what is some times brighter than that ground can be (a flame before it) stays as it was.
    vec3 full = clamp(display_of(light / a, bloom) + noise, 0.0, 1.0);
    if (u_game_light == 2 && u_graded == 1) {
        full = color_grade_1800(full);
        found = mix(color_grade_1800(found), found, left);
        left = 1.0;                     // `graded_1800` leaves it as it is
    }
    vec3 ground = linear(full) * a;
    float more = dot(max(linear(shown) - black, vec3(0.0)), vec3(1.0)) / max(dot(ground, vec3(1.0)), 1e-6);
    rim *= 1.0 - smoothstep(3.0, 6.0, more);
    return mix(found, clamp(pow(ground + behind, vec3(1.0 / 2.2)), 0.0, 1.0), rim);
}
// Anno 1800 looks the averaged, tone mapped colour up in its table
// (default.pfx: posteffect_colorgrade.fx after BloomCombineAA). The background
// is the viewer's and stays as it is.
vec3 graded_1800(ivec2 here) {
    vec3 sum = vec3(0.0), shown = vec3(0.0), noise = banding(here);
    float free = 0.0, left = 0.0;
    vec4 scene = vec4(0.0);
    vec3 glow = vec3(0.0);
    for (int i = 0; i < u_samples; ++i) {
        vec4 next = texelFetch(u_scene, here, i);
        vec3 next_glow = texelFetch(u_glow, here, i).rgb;
        // Beside the edges all samples are the same.
        if (i == 0 || next != scene || next_glow != glow) {
            scene = next;
            glow = next_glow;
            shown = over_background(scene.rgb + glow, clamp(scene.a, 0.0, 1.0), noise, left);
        }
        sum += shown;
        free += left;
    }
    shown = sum / float(u_samples);
    return mix(color_grade_1800(shown), shown, free / float(u_samples));
}
// The colour of one sample.
vec3 color_of(vec4 scene, vec3 glow, ivec2 here) {
    float left;
    return over_background(scene.rgb + glow, clamp(scene.a, 0.0, 1.0), banding(here), left);
}
void main() {
    ivec2 here = ivec2(gl_FragCoord.xy);
#if !ONCE_A_PIXEL
    gl_FragDepth = texelFetch(u_depth, here, DEPTH_SAMPLE).r;
#endif
    if (u_game_light == 2 && u_graded == 1) {
        frag = vec4(clamp(graded_1800(here), 0.0, 1.0), 1.0);
        return;
    }
#if ONCE_A_PIXEL && MULTISAMPLED_COLOR
    vec3 sum = vec3(0.0), color = vec3(0.0), glow = vec3(0.0);
    vec4 scene = vec4(0.0);
    for (int i = 0; i < u_samples; ++i) {
        vec4 next = texelFetch(u_scene, here, i);
        vec3 next_glow = texelFetch(u_glow, here, i).rgb;
        if (i == 0 || next != scene || next_glow != glow) {
            scene = next;
            glow = next_glow;
            // In steps of 255, as a picture of samples keeps them before they are averaged.
            color = round(color_of(scene, glow, here) * 255.0);
        }
        sum += color;
    }
    frag = vec4(sum / (255.0 * float(u_samples)), 1.0);
#else
    frag = vec4(color_of(texelFetch(u_scene, here, COLOR_SAMPLE),
                         texelFetch(u_glow, here, COLOR_SAMPLE).rgb, here), 1.0);
#endif
}
