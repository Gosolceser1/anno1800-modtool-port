in vec3 v_apart;
in float v_color_leaf;
uniform vec2 u_edge_alpha;      // prop_alpha_1800.Tests.edge
uniform vec4 u_to_eye;          // the eye's place, or with w = 0 the way to it
layout(location = 0) out vec3 normal;
void main() {
    if (v_ghost > 0.5 || other_chunk() || beside_hole(v_world) < 0.0 || not_yet(v_world)) discard;
    vec3 face = cross(dFdx(v_world), dFdy(v_world));
    if (u_mode == 1) {
        float alpha = texture(u_tex, v_uv).a * u_factor.a;
        if (alpha < u_alpha_cutoff) discard;
        if (u_edge_alpha.x > 0.0 && v_color_leaf > 0.0
            && alpha * pow(abs(dot(normalize(face), normalize(u_to_eye.xyz - v_world * u_to_eye.w))),
                           u_edge_alpha.y * v_color_leaf) < u_edge_alpha.x) discard;
    }
    normal = clamp(normalize(face) * 0.5 + 0.5, 0.0, 1.0);
}
