#version 330 core
// The shade that the dust throws on the scene and on the ground: app/gl_dust_shade.py.
uniform sampler2D u_behind;      // the scene's depth
uniform sampler2D u_dust_map;
uniform vec4 u_from_depth;       // of the projection: [2][2], [3][2], [2][3], [3][3]
uniform vec4 u_lens;             // of the projection: [0][0], [1][1], [2][0], [2][1]
uniform mat4 u_dust_from_world;
uniform mat3 u_turn;             // from the camera's directions to the world's
uniform vec3 u_eye;
uniform vec2 u_ground;           // its height, 1: it is seen where there is no scene
uniform float u_darkest;
layout(location = 0) out vec4 frag;

// How much dust lies between the sun and this place, as in particles.frag.
float dust_before(sampler2D map, vec3 at) {
    if (any(lessThan(at.xy, vec2(0.0))) || any(greaterThan(at.xy, vec2(1.0)))) return 0.0;
    vec3 found = textureLod(map, at.xy, 0.0).rgb;
    if (found.x < 0.001) return 0.0;
    float mean = found.y / found.x;
    float spread = sqrt(max(found.z / found.x - mean * mean, 1e-5));
    return found.x / (1.0 + exp(-1.7 * (at.z - mean) / spread));
}

void main() {
    vec2 size = vec2(textureSize(u_behind, 0));
    float depth = texelFetch(u_behind, ivec2(gl_FragCoord.xy), 0).r;
    vec2 at = gl_FragCoord.xy / size * 2.0 - 1.0;
    vec3 way = u_turn * vec3((at + u_lens.zw) / u_lens.xy, -1.0);     // for one metre ahead
    float far;
    if (depth < 1.0) {
        float there = depth * 2.0 - 1.0;
        far = (there * u_from_depth.w - u_from_depth.y) / (there * u_from_depth.z - u_from_depth.x);
    } else {
        far = way.y < 0.0 ? (u_ground.x - u_eye.y) / way.y : 0.0;
        if (u_ground.y == 0.0 || far <= 0.0) discard;
    }
    float dust = dust_before(u_dust_map, (u_dust_from_world * vec4(u_eye + way * far, 1.0)).xyz);
    float dark = u_darkest * (1.0 - exp(-0.55 * dust));
    if (dark < 0.002) discard;
    frag = vec4(0.0, 0.0, 0.0, dark);
}
