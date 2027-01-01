
uniform mat4 u_proj;
uniform mat4 u_view;
bool flat_camera() { return u_proj[2][3] == 0.0; }
float distance_at(float depth) {        // depth buffer 0..1 -> metres ahead
    float z = depth * 2.0 - 1.0;
    return -(u_proj[3][2] - z * u_proj[3][3]) / (z * u_proj[2][3] - u_proj[2][2]);
}
vec3 view_at(vec2 uv, float ahead) {    // picture 0..1 -> view space
    vec2 ndc = uv * 2.0 - 1.0;
    float w = u_proj[2][3] * -ahead + u_proj[3][3];
    vec2 shift = vec2(u_proj[2][0], u_proj[2][1]) * -ahead + vec2(u_proj[3][0], u_proj[3][1]);
    return vec3((ndc * w - shift) / vec2(u_proj[0][0], u_proj[1][1]), -ahead);
}
vec4 scene_color(vec4 kept) {           // the scene keeps coverage in alpha
    return kept.a > 0.0 ? vec4(kept.rgb / kept.a, 1.0) : vec4(0.0);
}
