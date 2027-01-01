#version 330 core
uniform vec3 u_background;
out vec4 frag;
@GROUND@
void main() {
    frag = vec4(clamp(with_ground(u_background), 0.0, 1.0), 1.0);
}
