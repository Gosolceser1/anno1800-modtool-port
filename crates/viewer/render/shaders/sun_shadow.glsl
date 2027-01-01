// The shadow of the sun and of Anno 1800's clouds on a place of the world, for what is drawn beside the scene
// shader: smoke, cracks and the dust that lies. sun_shadow.rs puts it where a shader says @SUN_SHADOW@.
uniform mat4 u_light_vp;
uniform sampler2DShadow u_shadow_map;  // compared and filtered by the hardware
uniform float u_shadow_radius;
uniform int u_shadow_samples;
uniform float u_shadow_bias;        // functions_shadow.fxh zBias of this map
uniform vec2 u_shadow_poisson[16];  // cShadowSampleOffsets
uniform int u_shadow_poisson_count; // 0: studio, the golden-angle disc

// functions_shadow.fxh GetCascadedShadowTexCoord.
uniform int u_sun_parts;            // cUsedShadowPartitions; 0: the single box of u_light_vp
uniform mat4 u_sun_view;            // cMtxLightView (looks along -z)
uniform vec4 u_sun_ahead;           // a point's distance ahead of the camera
layout(std140) uniform SunFound {   // worked out on the card (sun_fit.frag)
    vec4 u_sun_place[4];            // a part's left, top, and one over its size
    vec4 u_sun_range[4];            // depth range, zBias, where the part ends
    mat4 u_sun_into[4];             // the way of the world into a part of the map
};
uniform vec4 u_sun_piece[4];       // cShadowPartitionDivision
uniform float u_sun_overlap;        // SHADOW_CASCADE_OVERLAP_FACTOR
uniform int u_sun_mixed;            // from this part on, no mix with the one before
uniform uvec4 u_sun_noise[64];     // cBlueNoiseTex, four texels in a number
uniform ivec3 u_sun_noise_size;     // its width and height, and the picture's height
float sun_noise() {
    ivec2 at = ivec2(int(gl_FragCoord.x), u_sun_noise_size.z - 1 - int(gl_FragCoord.y));
    at %= u_sun_noise_size.xy;
    int texel = at.y * u_sun_noise_size.x + at.x;
    return float((u_sun_noise[texel >> 4][(texel >> 2) & 3] >> uint((texel & 3) * 8)) & 255u)
         / 255.0;
}
// False: beyond the last part, where the sun always shines.
bool sun_part(vec3 world, out vec3 at) {
    float ahead = dot(u_sun_ahead, vec4(world, 1.0));
    int part = 4;
    for (int j = 4 - 1; j >= 0; --j) {
        if (ahead < u_sun_range[j].w) part = j;
    }
    if (part > 0 && part < u_sun_mixed) {   // where two parts overlap, pixels take one or the other
        float start = u_sun_range[part - 1].w, end = start * u_sun_overlap;
        if (ahead < end && clamp((ahead - start) / (end - start), 0.0, 1.0) < sun_noise()) --part;
    }
    at = vec3(0.0);
    if (part >= u_sun_parts) return false;
    vec3 light = (u_sun_view * vec4(world, 1.0)).xyz;
    vec4 place = u_sun_place[part], piece = u_sun_piece[part], range = u_sun_range[part];
    at.x = (light.x - place.x) * place.z;
    at.y = (place.y - light.y) * place.w;   // the map's first row is the top one
    at.xy = at.xy * piece.zw + piece.xy;
    at.z = clamp((-light.z - range.x) / (range.y - range.x), 0.0, 1.0) - range.z;
    return true;
}

uniform int u_cloud_on;         // 1: the light's clouds move over the scene
uniform sampler2D u_cloud_map;  // cCloudTex
uniform vec4 u_cloud_scales;    // texture units a metre of its two reads, their weights
uniform vec4 u_cloud_form;      // lerp share, cInvertCloudShadows, exponent, bright gain
uniform vec4 u_cloud_moved;     // cCloudShadowsDeltas
// functions_shadow.fxh: x is what the sun's shadow is at most (GetShadow), y the
// factor of its light (CalculateInverseCloudShadowFac).
vec2 cloud_shadow(vec3 world) {
    if (u_cloud_on == 0) return vec2(1.0);
    vec2 at = world.xz * vec2(-1.0, 1.0);    // the package root mirrors X
    float noise = textureLod(u_cloud_map, at * u_cloud_scales.x - u_cloud_moved.xy, 0.0).a
                    * u_cloud_scales.z
                + textureLod(u_cloud_map, at * u_cloud_scales.y - u_cloud_moved.zw, 0.0).a
                    * u_cloud_scales.w;
    float value = clamp(pow(abs(u_cloud_form.y - clamp(mix(1.0, noise, u_cloud_form.x), 0.0, 1.0)),
                            u_cloud_form.z), 0.0, 1.0);
    return vec2(value + 1.0 - u_cloud_form.y, 1.0 + value * u_cloud_form.w);
}

// Where *world* lies in the sun's map, with the bias taken off its depth.
// False: outside of it, where the sun shines.
bool sun_place(vec3 world, out vec3 proj) {
    if (u_sun_parts > 0) return sun_part(world, proj);
    vec4 light_pos = u_light_vp * vec4(world, 1.0);
    proj = light_pos.xyz / max(light_pos.w, 1e-6);
    proj = proj * 0.5 + 0.5;
    if (proj.z > 1.0 || proj.x < 0.0 || proj.x > 1.0 || proj.y < 0.0 || proj.y > 1.0) {
        return false;
    }
    proj.z -= u_shadow_bias;
    return true;
}

// functions_shadow.fxh SampleShadowmap: the centre and N - 1 table samples.
// Studio shading, and a game whose table was not read, use a rotated disc.
// A non-positive radius means the shadow target is unavailable: fully lit.
float shadow_pcf(vec3 world, float radius_texels) {
    vec3 proj;
    if (radius_texels <= 0.0 || !sun_place(world, proj)) {
        return 1.0;
    }
    vec2 texel = 1.0 / vec2(textureSize(u_shadow_map, 0));
    if (u_shadow_poisson_count > 0) {
        float sum = texture(u_shadow_map, proj);
        int rows = min(u_shadow_samples - 1, u_shadow_poisson_count);
        for (int i = 0; i < rows; ++i) {
            sum += texture(u_shadow_map, vec3(
                proj.xy + u_shadow_poisson[i] * radius_texels * texel, proj.z));
        }
        return sum / float(rows + 1);
    }
    float angle = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453)
                * 6.2831853;
    int taps = clamp(u_shadow_samples, 1, 12);
    float lit = 0.0;
    for (int i = 0; i < 12; ++i) {
        if (i >= taps) break;
        float fi = float(i);
        float r = sqrt((fi + 0.5) / float(taps)) * radius_texels;
        float a = angle + fi * 2.39996323;
        lit += texture(u_shadow_map, vec3(proj.xy + vec2(cos(a), sin(a)) * r * texel, proj.z));
    }
    return lit / float(taps);
}
