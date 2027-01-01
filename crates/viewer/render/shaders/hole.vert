#version 330 core
uniform mat4 u_proj, u_view;
uniform vec3 u_middle;
uniform float u_wide;           // half of how wide the hole itself is
out vec2 v_at;                  // from its middle, in its own half widths
const float REACHES = 5.0;      // so far it bends what is behind it, as in hole.frag
const vec2 CORNERS[4] = vec2[4](vec2(-1, -1), vec2(1, -1), vec2(-1, 1), vec2(1, 1));
void main() {
    v_at = CORNERS[gl_VertexID] * REACHES;
    vec4 seen = u_view * vec4(u_middle, 1.0);
    seen.xy += v_at * u_wide;   // it looks the same from all sides
    gl_Position = u_proj * seen;
}
