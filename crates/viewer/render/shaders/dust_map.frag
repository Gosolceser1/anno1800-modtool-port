#version 330 core
in vec2 v_corner;
flat in vec3 v_sums;
out vec4 frag;
void main() {
    float left = max(0.0, 1.0 - dot(v_corner, v_corner));
    frag = vec4(v_sums * left * left, 0.0);
}
