#version 330 core
layout(location = 0) in vec4 i_place;    // across, up, away, half of the width across
layout(location = 1) in vec4 i_more;     // half of the width up, of the depth, how thick
out vec2 v_corner;
flat out vec3 v_sums;
void main() {
    v_corner = vec2(float(gl_VertexID & 1), float(gl_VertexID >> 1)) * 2.0 - 1.0;
    vec2 at = i_place.xy + v_corner * vec2(i_place.w, i_more.x);
    float far = i_place.z;
    v_sums = i_more.z * vec3(1.0, far, far * far + 0.2 * i_more.y * i_more.y);
    gl_Position = vec4(at * 2.0 - 1.0, 0.0, 1.0);
}
