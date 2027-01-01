#version 330 core
uniform mat4 u_proj, u_view;
flat out mat4 v_back;
out vec2 v_at;
void main() {
    v_at = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2)) * 2.0 - 1.0;
    v_back = inverse(u_proj * u_view);
    gl_Position = vec4(v_at, 0.0, 1.0);
}
