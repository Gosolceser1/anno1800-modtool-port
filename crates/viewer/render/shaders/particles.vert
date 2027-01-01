#version 330 core
// The particles of both games: app/gl_particles.py, whose notes name the shipped shader of each
// step. particles.rs puts the game's own lines (GAME_117) behind the first one.
layout(location = 0) in vec4 i_part;    // start, life, span, first tick
layout(location = 1) in vec2 i_extra;   // lerp, particle index
uniform mat4 u_proj;
uniform mat4 u_view;
uniform sampler2D u_ticks;
uniform float u_frame;    // Rdp.frame_position of this draw
uniform int u_count;      // Rdp.frame_count
uniform mat4 u_model;     // emitter world matrix
uniform float u_size;     // emitter scale facing quads keep

uniform sampler2D u_places;  // Trail: row 0 places and turns, row 1 alive
uniform int u_born;          // 1: the particle stays where its emitter was
uniform float u_side;        // particle_trail.mirrored
uniform vec3 u_shift;        // Trail.shift
uniform int u_marks[8];      // How::marks
// GetParticleAliveFac: what was born after its effect was switched off is not there.
float is_born(int slot) { return ((u_marks[(slot >> 5) & 7] >> (slot & 31)) & 1) == 1 ? 1.0 : 0.0; }
mat4 g_model;
float g_size;
vec3 place_at(int slot) { return texelFetch(u_places, ivec2(slot, 0), 0).xyz + u_shift; }
// particle_trail.Trail.matrix_at
void find_emitter(int start, int count, float lerp) {
    g_model = u_model;
    g_size = u_size * is_born(start);
    if (u_born == 0) return;
    float turned = texelFetch(u_places, ivec2(start, 0), 0).w;
    g_size *= texelFetch(u_places, ivec2(start, 1), 0).x;
    float c = cos(turned) * g_size, s = sin(turned) * g_size;
    g_model = mat4(vec4(u_side * c, 0.0, s, 0.0), vec4(0.0, g_size, 0.0, 0.0),
                   vec4(-u_side * s, 0.0, c, 0.0),
                   vec4(mix(place_at(start), place_at((start - 1 + count) % count), lerp), 1.0));
}
uniform int u_edge_fade;  // 0: a 117 material that switches the fade off
uniform int u_aligned;    // 1: the quad faces the camera
uniform vec2 u_offset;    // material CenterOffset
uniform vec3 u_right;     // camera axes in world space
uniform vec3 u_up;
uniform vec3 u_facing;
uniform vec4 u_tint;
uniform float u_boost;    // material ColorBoost
uniform vec4 u_crop;      // still rect
uniform int u_movie;      // particle_playback UV_STILL / UV_LOOPING / UV_LIFETIME
uniform float u_fps;
uniform vec3 u_grid;      // flipbook columns, rows, frames
uniform vec2 u_texel;
uniform float u_time;     // effect seconds
uniform int u_occlude;    // 1: PARTICLE_ENABLE_SELF_OCCLUSION (SpriteBatch.occluded, game light)
uniform vec3 u_center;    // Rdp.center, object space
uniform vec3 u_extents;   // Rdp.occlusion_extents
uniform float u_occludes; // SELF_OCCLUSION_INFLUENCE
uniform float u_round;    // SPHERE_NORMAL_CURVATURE
uniform vec3 u_sun;       // world direction toward the sun (-cLgtDirection)
uniform vec2 u_wind;      // particle_scene.wind_reach: x and z
uniform float u_pull;     // metres nearer to the camera (UseDepthBias)
uniform vec3 u_eye;
out float v_width;        // the particle's, for the soft edge
out float v_depth;        // metres in front of the camera
out vec3 v_world;
out vec2 v_uv;
out vec4 v_color;
out vec3 v_next;
out vec3 v_normal;
out float v_occlusion;
flat out vec4 v_quat;     // the particle's turn (117 6-way light)
const vec4 CORNERS[4] = vec4[4](vec4(-0.5, 0.5, 0.0, 0.0), vec4(0.5, 0.5, 1.0, 0.0),
                                vec4(0.5, -0.5, 1.0, 1.0), vec4(-0.5, -0.5, 0.0, 1.0));
const int TRIANGLES[6] = int[6](0, 1, 2, 0, 2, 3);

uniform int u_bumped;     // the material has a normal map
out vec3 v_tangent;
out vec3 v_bitangent;

uniform vec4 u_waves[4];           // Wave: x, z, gone, strong
uniform int u_wave_count;
uniform float u_wave_size;              // the model's diagonal

float wave_carried(float since) {
    float u = max(since, 0.0) / 0.4;
    return 0.4 * (u * exp(-u) + 0.4 * (1.0 - exp(-u)));
}
vec2 wave_drift(vec2 place, float age) {
    vec2 moved = vec2(0.0);
    for (int number = 0; number < u_wave_count; number++) {
        vec4 wave = u_waves[number];
        vec2 away = place - wave.xy;
        float far = length(away);
        float since = wave.z - far / (2.2 * u_wave_size);
        if (since <= 0.0 || far <= 1e-6) continue;
        float reach = far / (0.45 * u_wave_size);
        moved += away / far * wave.w * 0.11 * u_wave_size
            * (wave_carried(since) - wave_carried(since - age)) / (1.0 + reach * reach);
    }
    return moved;
}
uniform float u_frame_seconds;  // of one frame of a particle's life
uniform float u_blown_for;      // so many seconds of the wind of a blast it feels at most
#ifdef GAME_117
// particle_bindless.fx 758-803: ten steps from near to far, each with fewer and smaller particles.
uniform vec4 u_afar;  // near, far, share that is left, size there; far 0: none
uniform vec4 u_grows; // metres, size, metres, size (DistanceScale*)
uint wang_hash(uint seed) {  // functions_random.fxh
    seed = (seed ^ 61u) ^ (seed >> 16);
    seed *= 9u;
    seed = seed ^ (seed >> 4);
    seed *= 0x27d4eb2du;
    return seed ^ (seed >> 15);
}
float share(float own, float from, float to) {
    return from == to ? step(from, own) : clamp((own - from) / (to - from), 0.0, 1.0);
}
// The size of this particle; 0: it is left out.
float thinned(uint number) {
    if (!(u_afar.y > 0.0)) return 1.0;
    float away = length(u_eye - (g_model * vec4(u_center, 1.0)).xyz);
    float far = share(away, u_afar.x, u_afar.y);
    float place = (number == 0u ? 0.0 : float((1u + wang_hash(number)) % 255u));
    if (mix(1.0, u_afar.z, ceil(far * 10.0) / 10.0) * 255.0 < place) return 0.0;
    return mix(1.0, u_afar.w, floor(far * 10.0) / 10.0)
        * mix(u_grows.y, u_grows.w, share(away, u_grows.x, u_grows.z));
}
#endif
const vec4 HIDDEN = vec4(2.0, 2.0, 2.0, 1.0);   // outside the clip volume
vec4 tick(int t, int part) {
    int i = t * 4 + part;
    return texelFetch(u_ticks, ivec2(i % 1024, i / 1024), 0);
}
vec3 rotate(vec4 q, vec3 v) {
    vec3 t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}
vec3 unit(vec3 v, vec3 fallback) {
    float n = length(v);
    return n > 1e-9 ? v / n : fallback;
}
vec4 inset(vec4 rect, float k) {
    return vec4(rect.xy + u_texel * k, rect.zw - 2.0 * u_texel * k);
}
vec4 movie_rect(int k) {
    int count = int(u_grid.z + 0.5);
    int cols = int(u_grid.x + 0.5);
    k = k % count;
    vec2 size = vec2(1.0 / u_grid.x, 1.0 / u_grid.y);
    return inset(vec4(float(k % cols) * size.x, float(k / cols) * size.y, size), 0.5);
}
uniform float u_least_alpha;    // `Particles::hides_below`
void main() {
    gl_Position = HIDDEN;
    v_uv = vec2(0.0); v_color = vec4(0.0); v_next = vec3(0.0); v_normal = u_facing;
    v_occlusion = 0.0;
    v_quat = vec4(0.0, 0.0, 0.0, 1.0);
    v_width = 0.0; v_depth = 0.0; v_world = vec3(0.0);
    // ---- Rdp.frame: sample the particle's two ticks around this moment.
    float start = i_part.x, span = i_part.z;
    int life = int(i_part.y + 0.5), first = int(i_part.w + 0.5);
    float frames = float(u_count);
    float at = u_frame - (1.0 - i_extra.x);
    float alive = mod(at - start + frames, frames);
    if (alive >= span) return;
    find_emitter(int(start + 0.5), u_count, i_extra.x);
    if (!(g_size > 0.0)) return;
#ifdef GAME_117
    float thin = thinned(uint(i_extra.y + 0.5));
    if (!(thin > 0.0)) return;
#else
    const float thin = 1.0;
#endif
    float w = at - floor(at);
    int k0 = min(int(alive), life - 1);
    int k1 = (k0 + 1) % u_count;
    int a = first + k0;
    vec4 q0 = tick(a, 1), q1 = q0;
    vec3 p1 = tick(a, 0).xyz, s1 = vec3(0.0);
    vec4 c1 = vec4(0.0);
    if (k1 < life) {
        int b = k1 == k0 + 1 ? a + 1 : first + k1;
        q1 = tick(b, 1);
        if (dot(q0.xyz, q1.xyz) < 0.0) q1 = -q1;   // blend the short way
        p1 = tick(b, 0).xyz; s1 = tick(b, 2).xyz; c1 = tick(b, 3);
    }
    vec3 pos = mix(tick(a, 0).xyz, p1, w);
    vec4 q = mix(q0, q1, w);
    vec3 scale = mix(tick(a, 2).xyz, s1, w) * thin;
    vec4 color = mix(tick(a, 3), c1, w);
    // ---- _add_sprites: turn, edge fade, colour, alpha cull.
    float qn = length(q);
    q = qn > 1e-9 ? q / qn : vec4(0.0, 0.0, 0.0, 1.0);
    mat3 turn = mat3(g_model);
    vec3 toward = unit(u_eye - (g_model * vec4(pos, 1.0)).xyz, u_facing);
    vec3 normal = toward;
    float edge = 1.0;
    if (u_aligned == 0) {
        normal = unit(turn * rotate(q, vec3(0.0, 1.0, 0.0)), toward);
        float d = dot(normal, toward);
        if (d < 0.0) normal = -normal;                        // always on the camera's side
        if (u_edge_fade == 1) edge = min(8.0 * d * d, 1.0);   // particle.fx:188-195
    }
    float alpha = clamp(color.a * u_tint.a * edge, 0.0, 1.0);
    if (alpha < u_least_alpha) return;
    // ---- particle_uv: still crop or flipbook frame and the next one.
    vec4 rect = u_crop;
    vec3 next = vec3(u_crop.xy, 0.0);
    if (u_movie != 0) {
        float n = u_grid.z;
        float f = u_movie == 1 ? max(u_time * u_fps + i_extra.y * 0.27 * n, 0.0)
                               : clamp(alive / max(span, 1.0), 0.0, 1.0) * (1.0 - 1.0 / n) * n;
        int k = int(f);
        rect = movie_rect(k);
        next = vec3(movie_rect(k + 1).xy, f - float(k));
    }
    // ---- corner_vertices: place this corner.
    vec4 corner = CORNERS[TRIANGLES[gl_VertexID]];
#ifdef GAME_117
    // particle_117.corner_offset.
    vec3 local = rotate(q, vec3(corner.x, 0.0, corner.y));
    local.xy += u_offset;
    local *= scale;
    vec3 offset = u_aligned == 1 ? (u_right * local.x + u_up * local.z) * g_size
                : u_aligned == 2 ? (u_right * local.x + vec3(0.0, local.z, 0.0)) * g_size
                : turn * local;
    v_quat = q;
#else
    vec3 local = rotate(q, vec3(corner.x + u_offset.x, 0.0, corner.y + u_offset.y)) * scale;
    vec3 offset = u_aligned == 1 ? (u_right * local.x + u_up * local.z) * g_size : turn * local;
#endif
    vec3 world = (g_model * vec4(pos, 1.0)).xyz + offset;
    v_uv = rect.xy + corner.zw * rect.zw;
    v_next = vec3(next.xy + corner.zw * rect.zw, next.z);
    v_color = vec4(max(color.rgb * u_tint.rgb * u_boost, 0.0), alpha);
    // functions_particle.fxh CalculateNormalWSQuadParticle.
    v_normal = u_bumped == 1 ? normal
             : unit(mix(normal, unit(offset, normal), u_round), normal);

    v_tangent = vec3(0.0); v_bitangent = vec3(0.0);
    if (u_bumped == 1) {
        vec3 along = rotate(q, vec3(1.0, 0.0, 0.0));
        v_tangent = unit(u_aligned != 0
                         ? u_right * along.x + u_up * along.z - u_facing * along.y
                         : turn * along, u_right);
        v_bitangent = cross(v_tangent, normal);    // the viewer's world is mirrored
    }
    if (u_occlude == 1) {
        // functions_particle.fxh GetSelfOcclusion: darker where the
        // effect's centre lies toward the sun, by the extents' reach.
        vec3 centre = (g_model * vec4(u_center, 1.0)).xyz;
        vec3 reach = max(abs((g_model * vec4(u_extents, 0.0)).xyz), vec3(1e-9));
        v_occlusion = clamp(dot((centre - world) / reach, u_sun) * 0.5 + 0.5, 0.0, 1.0)
                      * u_occludes;
    }
    // particle_scene.wind_share; the game darkens by self-occlusion before.
    world.xz += u_wind * ((alive / span) * (alive / span) * span);
    if (u_wave_count > 0)       // all corners by the same way: it is moved, not bent
        world.xz += wave_drift((g_model * vec4(pos, 1.0)).xz, min(alive * u_frame_seconds, u_blown_for));
    v_world = world;
    v_width = scale.x * g_size;
    vec4 seen = u_view * vec4(world, 1.0);
    gl_Position = u_proj * seen;
    v_depth = -seen.z;
    if (u_pull > 0.0) {
        // Nearer than its pull the camera of the game never is; here it stays before the camera (the viewer's own).
        float pull = min(u_pull, 0.9 * distance(u_eye, world));
        seen = u_view * vec4(world + normalize(u_eye - world) * pull, 1.0);
        vec4 nearer = u_proj * seen;
        gl_Position.z = nearer.z / nearer.w * gl_Position.w;
        v_depth = -seen.z;
    }
}
