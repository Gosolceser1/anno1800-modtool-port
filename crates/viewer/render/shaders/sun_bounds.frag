#version 330 core
#define TILE 16
#define PARTS 4
#define NOTHING 99999999.0
#define ZERO_IS_NOTHING false
uniform sampler2D u_depth;      // the solid scene
uniform sampler2D u_after;      // with the see-through parts: cDepthTexAfterTransparent
uniform mat4 u_to_view;         // cMtxProjInv
uniform float u_empty;
// SampleDepth; the game counts the rows from the top. *at* is one of its pixels.
float depth_at(ivec2 at, ivec2 size) {
    if ((at.x & 1) == 1 && (at.y & 1) == 1) {
        at -= 1;                // the game's copy has every second pixel
        return texelFetch(u_after, ivec2(at.x, size.y - 1 - at.y), 0).r;
    }
    return texelFetch(u_depth, ivec2(at.x, size.y - 1 - at.y), 0).r;
}
vec3 seen_at(ivec2 at, ivec2 size, float depth) {
    vec2 screen = vec2(at) / vec2(size);
    screen.y = 1.0 - screen.y;
    vec4 point = u_to_view * vec4(vec3(screen, depth) * 2.0 - 1.0, 1.0);
    return point.xyz / point.w;
}

uniform mat4 u_to_world;        // cMtxViewInv
uniform mat4 u_view;
uniform mat4 u_sun_view;
uniform vec3 u_eye;             // cCamPosition
uniform sampler2D u_ends;       // sun_ends.frag
vec4 g_ends;
uniform float u_overlap, u_plane_limit;
uniform int u_volume;           // the part that holds all of the view, or -1
uniform vec2 u_sky;             // it is not the only one: lines from x upwards reach y ahead
layout(location = 0) out vec4 o_found[PARTS * 2];
vec3 g_low[PARTS], g_high[PARTS];       // the high ends negated
void insert_volume(vec3 light) {
    g_low[u_volume] = min(g_low[u_volume], light);
    g_high[u_volume] = min(g_high[u_volume], -light);
}
void insert(float ahead, vec3 light) {
    light.z = -light.z;                 // the game's light looks along +z
    if (u_volume >= 0 && ahead < g_ends[u_volume]) insert_volume(light);
    for (int i = 0; i < PARTS; ++i) {
        if (ahead < g_ends[i]) {
            g_low[i] = min(g_low[i], light);
            g_high[i] = min(g_high[i], -light);
            if (i > 0 && ahead < g_ends[i - 1] * u_overlap) {
                g_low[i - 1] = min(g_low[i - 1], light);
                g_high[i - 1] = min(g_high[i - 1], -light);
            }
            break;
        }
    }
}
void main() {
    ivec2 size = textureSize(u_depth, 0), first = ivec2(gl_FragCoord.xy) * TILE;
    g_ends = texelFetch(u_ends, ivec2(0), 0);
    for (int i = 0; i < PARTS; ++i) { g_low[i] = vec3(NOTHING); g_high[i] = vec3(NOTHING); }
    for (int y = 0; y < TILE; ++y) for (int x = 0; x < TILE; ++x) {
        ivec2 at = first + ivec2(x, y);
        if (at.x >= size.x || at.y >= size.y) continue;
        float depth = depth_at(at, size);
        bool nothing = depth >= u_empty;
        vec3 seen = seen_at(at, size, nothing ? 0.0 : depth);
        vec3 world = (u_to_world * vec4(seen, 1.0)).xyz;
        // The water level, seen along the same line.
        vec3 back = normalize(u_eye - world);
        bool hit = back.y >= u_plane_limit;
        vec3 water = hit ? world - world.y / back.y * back : vec3(0.0);
        float water_ahead = -(u_view * vec4(water, 1.0)).z;
        vec3 water_light = (u_sun_view * vec4(water, 1.0)).xyz;
        if (nothing) {
            if (hit) {
                insert(water_ahead, water_light);
            } else if (u_volume > 0 && -back.y > u_sky.x) {
                vec4 end = u_to_world * vec4(seen * (u_sky.y / -seen.z), 1.0);
                vec3 light = (u_sun_view * end).xyz;
                insert_volume(vec3(light.xy, -light.z));
            }
            continue;
        }
        insert(-seen.z, (u_sun_view * vec4(world, 1.0)).xyz);
        if (hit && water_ahead < -seen.z) insert(water_ahead, water_light);
    }
    for (int i = 0; i < PARTS; ++i) {
        o_found[i] = vec4(g_low[i], 0.0);
        o_found[PARTS + i] = vec4(g_high[i], 0.0);
    }
}
