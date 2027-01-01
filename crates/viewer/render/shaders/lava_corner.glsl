layout(location = 0) in vec3 a_position;
layout(location = 1) in vec4 a_normal;
layout(location = 2) in vec4 a_tangent;
layout(location = 3) in vec4 a_bitangent;
layout(location = 4) in vec2 a_uv;
layout(location = 5) in vec3 a_speeds;
layout(location = 6) in float a_flags;
VSInputInlandWater corner() {
    return VSInputInlandWater(a_position, a_normal, a_tangent, a_bitangent, a_uv,
                              a_speeds, int(a_flags));
}
