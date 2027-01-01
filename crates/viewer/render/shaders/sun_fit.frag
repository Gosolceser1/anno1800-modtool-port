#version 330 core
// The block SunFound of scene.frag, a texel for each vec4: split.rs `around` and `projection`.
#define PARTS 4
uniform sampler2D u_from[PARTS * 2];    // the low corners, and the high ones negated
uniform sampler2D u_ends;
uniform mat4 u_light;                   // the view of the sun, looking along -z
uniform int u_count;
uniform vec3 u_more_low, u_more_high;   // what the last part holds besides
uniform float u_margin;
uniform vec2 u_bias;                    // factor and power of the mean size
layout(location = 0) out vec4 o_found;
vec3 corner(int which) {                // an index into samplers has to be a constant
    if (which == 0) return texelFetch(u_from[0], ivec2(0), 0).xyz;
    if (which == 1) return texelFetch(u_from[1], ivec2(0), 0).xyz;
    if (which == 2) return texelFetch(u_from[2], ivec2(0), 0).xyz;
    if (which == 3) return texelFetch(u_from[3], ivec2(0), 0).xyz;
    if (which == 4) return texelFetch(u_from[4], ivec2(0), 0).xyz;
    if (which == 5) return texelFetch(u_from[5], ivec2(0), 0).xyz;
    if (which == 6) return texelFetch(u_from[6], ivec2(0), 0).xyz;
    return texelFetch(u_from[7], ivec2(0), 0).xyz;
}
void main() {
    int at = int(gl_FragCoord.x);
    int part = at < 2 * PARTS ? at % PARTS : (at - 2 * PARTS) / 4;
    vec3 low = corner(part), high = -corner(PARTS + part);
    if (part == u_count - 1) {
        low = min(low, u_more_low);
        high = max(high, u_more_high);
    }
    low = floor(low);
    high = ceil(high);
    bool shows = part < u_count && high.x > low.x && high.y > low.y && high.z >= low.z;
    low.z -= u_margin;
    high.z += u_margin;
    vec3 size = high - low, sum = high + low;
    if (at < PARTS) {
        o_found = shows ? vec4(low.x, high.y, 1.0 / size.xy) : vec4(0.0);
    } else if (at < 2 * PARTS) {
        float end = texelFetch(u_ends, ivec2(0), 0)[part];
        float bias = u_bias.x * pow((size.x + size.y) * 0.5, u_bias.y);
        // Nothing of the picture lies in it: lit, as nothing is nearer.
        o_found = shows ? vec4(low.z, high.z, bias, end) : vec4(0.0, 1.0, 1.0, end);
    } else {
        vec4 way = u_light[at % 4];     // PARTS is 4: the columns begin at a multiple
        vec3 scale = vec3(2.0, -2.0, -2.0) / size, middle = vec3(-sum.x, sum.y, -sum.z) / size;
        o_found = shows ? vec4(scale * way.xyz + middle * way.w, way.w)
                        : vec4(way.w * 5.0, 0.0, 0.0, way.w);   // beside the map
    }
}
