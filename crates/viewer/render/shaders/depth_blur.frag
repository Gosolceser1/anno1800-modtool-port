#version 330 core
in vec2 v_ndc;
uniform sampler2D u_scene;
uniform sampler2D u_depth;
uniform mat4 u_inv_proj;
uniform mat4 u_proj;
uniform vec2 u_resolution;
uniform float u_focus;
uniform float u_focus_range;
uniform float u_dof_px;
uniform float u_ao_radius;
uniform float u_ao_strength;
uniform float u_ao_bias;
out vec4 frag;

const int AO_TAPS = 12;
const int DOF_TAPS = 12;
const float GOLDEN_ANGLE = 2.39996323;
const vec3 AO_KERNEL[12] = vec3[](
    vec3( 0.2024,  0.0813,  0.9759), vec3( 0.7121,  0.1960,  0.6741),
    vec3(-0.4039,  0.6482,  0.6453), vec3(-0.6428, -0.2210,  0.7335),
    vec3( 0.1582, -0.7099,  0.6866), vec3( 0.8628,  0.4641,  0.2014),
    vec3(-0.0141,  0.8563,  0.5163), vec3(-0.8951,  0.3275,  0.3029),
    vec3( 0.9396, -0.2349,  0.2477), vec3(-0.3304, -0.8892,  0.3186),
    vec3( 0.4613,  0.7189,  0.5206), vec3(-0.7043,  0.6615,  0.2577)
);

vec3 view_position(vec2 uv) {
    float depth = texture(u_depth, uv).r;
    vec4 ndc = vec4(uv * 2.0 - 1.0, depth * 2.0 - 1.0, 1.0);
    vec4 view = u_inv_proj * ndc;
    return view.xyz / max(view.w, 1e-6);
}

float circle_of_confusion(vec3 view_pos) {
    if (u_dof_px <= 0.0) {
        return 0.0;
    }
    float distance = max(-view_pos.z, 0.0);
    float coc = clamp(abs(distance - u_focus) / max(u_focus_range, 1e-4), 0.0, 1.0);
    // Quadratic ramp: the focus band stays crisp, only the extremes soften.
    return coc * coc;
}

float ambient_occlusion(vec3 center, vec3 normal) {
    if (u_ao_radius <= 0.0 || u_ao_strength <= 0.0) {
        return 1.0;
    }
    vec3 up = abs(normal.z) < 0.999 ? vec3(0.0, 0.0, 1.0) : vec3(1.0, 0.0, 0.0);
    vec3 tangent = normalize(cross(up, normal));
    vec3 bitangent = cross(normal, tangent);
    float occlusion = 0.0;
    for (int i = 0; i < AO_TAPS; ++i) {
        vec3 dir = AO_KERNEL[i];
        vec3 sample_dir = tangent * dir.x + bitangent * dir.y + normal * dir.z;
        vec3 sample_pos = center + sample_dir * u_ao_radius;
        vec4 clip = u_proj * vec4(sample_pos, 1.0);
        if (clip.w <= 0.0) {
            continue;
        }
        vec2 sample_uv = clip.xy / clip.w * 0.5 + 0.5;
        if (sample_uv.x < 0.0 || sample_uv.x > 1.0
                || sample_uv.y < 0.0 || sample_uv.y > 1.0) {
            continue;
        }
        float sample_z = view_position(sample_uv).z;
        float range = smoothstep(0.0, 1.0,
                                 u_ao_radius / max(abs(center.z - sample_z), 1e-4));
        occlusion += (sample_z >= sample_pos.z + u_ao_bias) ? range : 0.0;
    }
    float ao = 1.0 - (occlusion / float(AO_TAPS)) * u_ao_strength;
    return clamp(ao, 0.0, 1.0);
}

void main() {
    vec2 v_uv = v_ndc * 0.5 + 0.5;
    vec3 color = texture(u_scene, v_uv).rgb;
    float depth = texture(u_depth, v_uv).r;
    vec3 view_pos = view_position(v_uv);
    float coc = circle_of_confusion(view_pos);
    if (u_dof_px > 0.0 && coc > 0.002) {
        vec2 pixel = 1.0 / u_resolution;
        float radius = coc * u_dof_px;
        vec3 acc = color;
        float weight_sum = 1.0;
        for (int i = 0; i < DOF_TAPS; ++i) {
            float fi = float(i);
            float r = sqrt((fi + 0.5) / float(DOF_TAPS)) * radius;
            float a = fi * GOLDEN_ANGLE;
            vec2 offset = vec2(cos(a), sin(a)) * r * pixel;
            vec2 tap_uv = v_uv + offset;
            float tap_coc = circle_of_confusion(view_position(tap_uv));
            // Keep sharp foreground from bleeding into a blurred background.
            float weight = clamp(1.0 + (tap_coc - coc) * 2.0, 0.0, 1.0);
            acc += texture(u_scene, tap_uv).rgb * weight;
            weight_sum += weight;
        }
        color = acc / weight_sum;
    }
    // The cleared background has no surface: it must not receive AO.
    if (depth < 0.9999) {
        vec3 normal = normalize(cross(dFdx(view_pos), dFdy(view_pos)));
        color *= ambient_occlusion(view_pos, normal);
    }
    frag = vec4(color, 1.0);
}
