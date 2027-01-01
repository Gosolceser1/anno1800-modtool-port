#version 330 core
in vec2 v_uv;
uniform sampler2D u_mask;     // view position of the water, its step size (w)
uniform sampler2D u_depth;
uniform sampler2D u_scene;
uniform vec2 u_range;         // near and far distance of the game's camera
//CAMERA
layout(location = 0) out vec4 o_color;
layout(location = 1) out vec4 o_blur;       // blur strength, 1 on water
float game_depth(float ahead) {
    ahead = max(ahead, u_range.x);
    return u_range.y / (u_range.y - u_range.x) * (1.0 - u_range.x / ahead);
}
ivec2 full_texel(vec2 uv, ivec2 copied) {
    // The game looks into a copy of the last frame of the reduced size, made
    // of every second texel or so, from the *copied* first one on.
    vec2 small = vec2(textureSize(u_mask, 0));
    vec2 texel = min(floor(clamp(uv, 0.0, 1.0) * small), small - 1.0);
    return min(ivec2(texel / @SIZE_FACTOR@) + copied,
               textureSize(u_depth, 0) - 1);
}
vec4 trace(vec3 at, vec3 along, float step_size, float angle, float jitter, ivec2 copied,
           out float blur) {
    blur = 0.0;
    float start = @START@ + @JITTER@ * jitter * (1.0 - angle);
    at += start * step_size * along;
    for (int i = 1; i <= int(@STEPS@); ++i) {
        float reach = step_size * float(i) / @STEPS@;
        step_size *= @STEP_POWER@;
        at += along * reach;
        vec4 clip = u_proj * vec4(at, 1.0);
        vec2 uv = clamp(clip.xy / clip.w * 0.5 + 0.5, 0.0, 1.0);
        ivec2 texel = full_texel(uv, copied);
        float seen = texelFetch(u_depth, texel, 0).r;
        seen = seen < 1.0 ? game_depth(distance_at(seen)) : 1.0;
        float behind = pow(abs(game_depth(-at.z)), @DEPTH_POWER@) - pow(abs(seen), @DEPTH_POWER@);
        if (behind < @HIT@) continue;
        if (behind > @SKIP@) return vec4(0.0);
        if (behind > @BEHIND@ * angle) continue;
        vec3 color = scene_color(texelFetch(u_scene, texel, 0)).rgb;
        // csSSRCopyDefault keeps the hue of colours brighter than one.
        color /= max(1.0, max(color.r, max(color.g, color.b)));
        float used = clamp(float(i - 1) / @STEPS@, 0.0, 1.0);
        vec2 border = 1.0 - pow(pow(abs(uv * 2.0 - 1.0), vec2(@BORDER_POWER@)), vec2(@BORDER_FADE@));
        float strength = (1.0 - pow(used, @END_FADE@)) * min(border.x, border.y);
        blur = used * used;
        return vec4(color, clip.w < 0.0 ? 0.0 : strength);
    }
    return vec4(0.0);
}
void main() {
    vec4 water = texelFetch(u_mask, ivec2(gl_FragCoord.xy), 0);
    o_color = vec4(0.0);
    o_blur = vec4(0.0);
    if (water.w <= 0.0) return;
    vec3 up = normalize(mat3(u_view) * vec3(0.0, 1.0, 0.0));
    vec3 to_eye = flat_camera() ? vec3(0.0, 0.0, 1.0) : normalize(-water.xyz);
    float angle = pow(1.0 - min(@ANGLE_MAX@, abs(dot(to_eye, up))), @ANGLE_POWER@);
    ivec2 texel = ivec2(gl_FragCoord.xy);
    float jitter = float((texel.x & 1) | ((texel.y & 1) << 2));
    float blur = 0.0;
    float copies = 0.0;
    for (int y = 0; y <= int(@COPY_LAST_Y@); ++y)
        for (int x = 0; x <= int(@COPY_LAST_X@); ++x) {
            float strength;
            o_color += trace(water.xyz, reflect(-to_eye, up), @STEP_SIZE@ * water.w, angle,
                             jitter, ivec2(x, y), strength);
            blur += strength;
            copies += 1.0;
        }
    o_color /= copies;
    blur /= copies;
    o_color.a *= pow(@GLOSS@, 1.0 / @GLOSS_ROOT@);
    o_blur = vec4(mix(@BLUR_GLOSS@ * (1.0 - @GLOSS@) * blur, 0.0, @GLOSS@), 1.0, 0.0, 0.0);
}
