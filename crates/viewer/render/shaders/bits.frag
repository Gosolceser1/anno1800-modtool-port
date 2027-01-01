#version 330 core
in vec2 v_uv;
in vec3 v_normal, v_at;
in vec2 v_part;
in float v_age;
uniform sampler2D u_tex;
uniform vec4 u_factor;
uniform float u_cutoff;
uniform vec3 u_sun;
layout(location = 0) out vec4 frag;
layout(location = 1) out vec4 water_mark;   // the sharpening asks for the water
uniform vec4 u_burn;            // burn_edge.Burn (the third: 0 without a fire), exposure
float burn_hash(ivec3 at) {     // whole numbers: hash_of finds the same
    uvec3 n = uvec3(at);
    uint h = (n.x * 73856093u) ^ (n.y * 19349663u) ^ (n.z * 83492791u);
    h = (h ^ (h >> 13)) * 1540483477u;
    return float((h ^ (h >> 15)) & 0xFFFFFFu) / 16777216.0;
}
float burn_noise(vec3 at) {     // 0 to 1, smooth between whole numbers
    ivec3 cell = ivec3(floor(at));
    vec3 part = fract(at);
    part = part * part * (3.0 - 2.0 * part);
    vec4 low = vec4(burn_hash(cell), burn_hash(cell + ivec3(1, 0, 0)),
                    burn_hash(cell + ivec3(0, 1, 0)), burn_hash(cell + ivec3(1, 1, 0)));
    cell.z += 1;
    vec4 high = vec4(burn_hash(cell), burn_hash(cell + ivec3(1, 0, 0)),
                     burn_hash(cell + ivec3(0, 1, 0)), burn_hash(cell + ivec3(1, 1, 0)));
    vec4 both = mix(low, high, part.z);
    vec2 row = mix(both.xz, both.yw, part.x);
    return mix(row.x, row.y, part.y);
}
void main() {
    vec4 wall = texture(u_tex, v_uv) * u_factor;
    if (v_part.x < 0.5 && wall.a < u_cutoff) discard;
    float coarse = burn_noise(v_at * 2.3 + 64.0), fine = burn_noise(v_at * 7.0 + 64.0);
    float left = coarse * 0.6 + fine * 0.4 - v_age * 1.05 + 0.1 * (1.0 - v_part.y);
    if (v_age > 0.0 && left < 0.0) discard;
    float shade = 0.40 + 0.60 * max(dot(normalize(v_normal), normalize(u_sun)), 0.0);
    float black = clamp(max(v_part.x, smoothstep(0.25, 0.95, v_part.y + (coarse - 0.5) * 0.7))
                        + v_age, 0.0, 1.0);
    vec3 seen = mix(wall.rgb * 0.75, vec3(0.022, 0.018, 0.016) * (0.6 + fine), black * 0.95);
    seen *= shade;
    // Its rim and its cracks glow, and last what is about to crumble.
    float heat = (1.0 - v_age) * smoothstep(0.35, 0.75, coarse);
    float ember = heat * smoothstep(0.55, 1.0, v_part.y) * (0.4 + 0.6 * fine);
    if (v_age > 0.0) ember = max(ember, (1.0 - smoothstep(0.0, 0.12, left)) * (1.0 - v_age));
    seen += mix(vec3(0.55, 0.16, 0.03), vec3(1.0, 0.55, 0.14), ember) * ember;
    water_mark = vec4(0.0);
    frag = vec4(pow(seen, vec3(2.2)) / max(u_burn.w, 0.0001), 1.0);
}
