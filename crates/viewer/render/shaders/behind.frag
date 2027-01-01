#version 330 core
in vec2 v_ndc;
uniform sampler2D u_picture;
uniform sampler2D u_blurred; // gl_studio_blur's levels, strength included
uniform mat3 u_to_picture;   // world direction -> picture direction
uniform mat3 u_camera;       // camera axes in the world
uniform vec2 u_slope;        // view slope at the frame's edge; 0 in a parallel view
uniform vec3 u_sky[4];       // the sky by normal: 1, y, z, x
uniform float u_strength;
uniform float u_opacity;
uniform float u_blur;        // the Blur setting squared: a roughness
layout(location = 0) out vec4 frag;
@GROUND@

// eevee_defines.hh / eevee_lightprobe_sphere.bsl.hh
const float MIP_LEVELS = 5.0, MIP_MAX_ROUGHNESS = 0.7;
const float MIX_START_ROUGHNESS = 0.7, MIX_END_ROUGHNESS = 0.9;
float roughness_to_lod(float roughness) {
    float ratio = clamp(roughness / MIP_MAX_ROUGHNESS, 0.0, 1.0);
    return mix(ratio, sqrt(ratio), 0.4) * (MIP_LEVELS - 1.0);
}
float roughness_to_mix_fac(float roughness) {
    float f = clamp((roughness - MIX_START_ROUGHNESS)
                    / (MIX_END_ROUGHNESS - MIX_START_ROUGHNESS), 0.0, 1.0);
    return f * f;
}
void main() {
    const float PI = 3.14159265358979;
    vec3 ray = normalize(u_camera * vec3(v_ndc * u_slope, -1.0));
    vec3 d = normalize(u_to_picture * ray);
    vec2 uv = vec2(0.5 - atan(-d.z, d.x) / (2.0 * PI), asin(clamp(d.y, -1.0, 1.0)) / PI + 0.5);
    vec3 color = textureLod(u_picture, uv, 0.0).rgb * u_strength;
    if (u_blur > 0.0) {
        float lod = roughness_to_lod(u_blur);
        color = mix(color, textureLod(u_blurred, uv, max(1.0, lod)).rgb,
                    min(1.0, lod));
        vec3 sky = max(u_sky[0] + u_sky[1] * ray.y + u_sky[2] * ray.z + u_sky[3] * ray.x,
                       vec3(0.0));
        color = mix(color, sky, roughness_to_mix_fac(u_blur));
    }
    color = light_with_ground(min(color, vec3(65504.0)));   // the largest half float
    frag = vec4(color, 1.0) * u_opacity;   // colour already covered, as in EEVEE's film
}
