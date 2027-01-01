#version 330 core
in vec3 v_world, v_normal;
in float v_there, v_bends, v_mist;
uniform mat4 u_view;
uniform sampler2D u_picture;
out vec4 frag;
uniform vec3 u_sh[9], u_sun_dir, u_sun_col;

vec3 sky_light(vec3 n) {
    return max(u_sh[0] + u_sh[1] * n.y + u_sh[2] * n.z + u_sh[3] * n.x + u_sh[4] * (n.x * n.z)
             + u_sh[5] * (n.y * n.z) + u_sh[6] * (3.0 * n.y * n.y - 1.0)
             + u_sh[7] * (n.x * n.y) + u_sh[8] * (n.x * n.x - n.z * n.z), vec3(0.0));
}

void main() {
    if (v_there <= 0.0) discard;
    vec3 normal = normalize(v_normal);
    vec3 seen = mat3(u_view) * normal;
    if (seen.z <= 0.0) discard;                 // the far side of the glass
    vec3 light = sky_light(normal) + 0.3 * u_sun_col * max(dot(normal, normalize(u_sun_dir)), 0.0);
    if (v_mist > 0.0) {                         // thick in its middle, no rim
        float thick = v_mist * seen.z * seen.z;
        frag = texelFetch(u_picture, ivec2(gl_FragCoord.xy), 0) * (1.0 - thick)
             + vec4(light, 1.0) * thick;
        return;
    }
    vec2 size = vec2(textureSize(u_picture, 0));
    // Most between the middle and the rim, nothing at the rim: no hard line there.
    vec2 off = -seen.xy * seen.z * 1.2 * v_bends * v_there * vec2(size.y / size.x, 1.0);
    vec4 behind = texture(u_picture, gl_FragCoord.xy / size + off);
    float rim = pow(1.0 - seen.z, 2.0) * smoothstep(0.0, 0.25, seen.z);
    float shines = v_there * (0.06 + 0.9 * rim);
    frag = behind * (1.0 - shines) + vec4(light, 1.0) * shines;
}
