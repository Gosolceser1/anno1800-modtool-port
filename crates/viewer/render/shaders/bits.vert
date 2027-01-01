#version 330 core
// The bits that fall from the burning hole: app/gl_burn_bits.py.
layout(location = 0) in vec3 a_at;
layout(location = 1) in vec2 a_uv;
layout(location = 2) in vec3 a_normal;
layout(location = 3) in vec2 a_part;        // 1 inside the wall, 1 at the rim
layout(location = 4) in vec3 a_place;
layout(location = 5) in vec3 a_axis;
layout(location = 6) in vec3 a_push;
layout(location = 7) in vec4 a_times;       // spin, starts, falls, rests
layout(location = 8) in vec2 a_rest;        // floor, size
uniform mat4 u_proj, u_view;
uniform float u_now, u_gravity;
out vec2 v_uv;
out vec3 v_normal, v_at;
out vec2 v_part;
out float v_age;                            // 0 to 1: how much of it has crumbled
vec3 turned(vec3 way, float angle) {
    return way * cos(angle) + cross(a_axis, way) * sin(angle)
         + a_axis * dot(a_axis, way) * (1.0 - cos(angle));
}
void main() {
    float since = u_now - a_times.y;
    float air = min(since, a_times.z), rest = max(since - a_times.z, 0.0);
    v_uv = a_uv;
    v_part = a_part;
    v_at = (a_place + a_at) / a_rest.y;
    v_age = rest / a_times.w;
    if (since < 0.0 || v_age >= 1.0) {      // still in the wall, or gone
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        return;
    }
    // It comes loose slowly and hops once where it lands.
    float angle = a_times.x * air * min(1.0, 0.4 + air);
    float hop = u_gravity * a_times.z * 0.18;
    vec3 middle = a_place + a_push * air;
    middle.y -= 0.5 * u_gravity * air * air;
    middle.y += max(hop * rest - 0.5 * u_gravity * rest * rest, 0.0);
    middle.y = max(middle.y, a_rest.x + 0.3 * a_rest.y);
    v_normal = turned(a_normal, angle);
    gl_Position = u_proj * u_view * vec4(middle + turned(a_at, angle), 1.0);
}
