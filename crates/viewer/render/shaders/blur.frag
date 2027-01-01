#version 330 core
in vec2 v_ndc;
uniform sampler2D u_source;
uniform float u_strength;
uniform vec2 u_limits;         // sun threshold (before the strength), clamp (after it)
uniform vec3 u_samples[196];    // directions around +Z
uniform int u_count;
uniform float u_m2;            // the cone's roughness to the fourth
layout(location = 0) out vec4 frag;

const float PI = 3.14159265358979;
vec3 at_most(vec3 color, float limit) {   // colorspace_brightness_clamp_max
    return color * min(1.0, limit / max(max(color.r, max(color.g, color.b)), 1e-9));
}
void main() {
    float around = -PI * v_ndc.x, up = 0.5 * PI * v_ndc.y;
    vec3 n = vec3(cos(up) * cos(around), sin(up), -cos(up) * sin(around));
    float s = n.z >= 0.0 ? 1.0 : -1.0;
    float a = -1.0 / (s + n.z), b = n.x * n.y * a;
    vec3 right = vec3(1.0 + s * n.x * n.x * a, s * b, -s * n.x);
    vec3 front = vec3(b, s + n.y * n.y * a, -n.y);
    vec3 total = vec3(0.0);
    float weights = 0.0;
    for (int i = 0; i < u_count; ++i) {
        vec3 d = right * u_samples[i].x + front * u_samples[i].y + n * u_samples[i].z;
        vec2 uv = vec2(0.5 - atan(-d.z, d.x) / (2.0 * PI),
                       asin(clamp(d.y, -1.0, 1.0)) / PI + 0.5);
        float weight = exp(2.0 * (sqrt((1.0 + u_samples[i].z) / 2.0) - 1.0) / u_m2);
        vec3 color = textureLod(u_source, uv, 0.0).rgb;
        total += at_most(at_most(color, u_limits.x) * u_strength, u_limits.y) * weight;
        weights += weight;
    }
    frag = vec4(total / weights, 1.0);
}
