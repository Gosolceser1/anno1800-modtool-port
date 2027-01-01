#version 330 core
uniform mat4 u_proj, u_view;
uniform vec3 u_field;       // its middle on x and z, half its width
uniform float u_ground;
out vec3 v_world;
void main() {
    vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1);
    vec2 place = u_field.xy + (corner * 2.0 - 1.0) * u_field.z;
    v_world = vec3(place.x, u_ground, place.y);
    gl_Position = u_proj * u_view * vec4(v_world, 1.0);
}
