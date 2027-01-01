#version 330 core
// Streams, one ribbon for each particle: app/gl_particle_lines.py. particles.rs puts the game's
// own lines behind the first one. The pixels are those of particles.frag.
layout(location = 0) in vec4 i_part;    // start, life, span, first tick
layout(location = 1) in vec2 i_extra;   // lerp, particle index
uniform mat4 u_proj;
uniform mat4 u_view;
uniform sampler2D u_ticks;
uniform float u_frame;
uniform int u_count;
uniform mat4 u_model;
uniform float u_size;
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
uniform vec3 u_right;
uniform vec3 u_up;
uniform vec3 u_facing;
uniform vec4 u_tint;
uniform int u_trail;         // 1: along the places where the owner was (LineType 2)
uniform float u_late;
uniform vec2 u_tail;
uniform vec2 u_contrast;
uniform vec2 u_along;
uniform float u_dark;
uniform float u_occludes;     // SELF_OCCLUSION_INFLUENCE
uniform int u_pieces;
uniform float u_brightest;
uniform float u_bend;
uniform int u_occlude;
uniform vec3 u_center;
uniform vec3 u_extents;
uniform vec3 u_sun;
uniform vec4 u_stream[64];   // of each material: step, tiling, boost; then its part of the picture
out float v_width;
out float v_depth;
out vec3 v_world;
out vec2 v_line;             // along (not wrapped) and across the picture
flat out vec4 v_crop;
out vec4 v_color;
out vec3 v_normal;
out float v_occlusion;
flat out vec4 v_quat;
const int CORNERS[6] = int[6](0, 1, 3, 0, 3, 2);   // 2 x end + side
struct Point { vec3 centre; vec3 ahead; bool stands; float width; vec4 color; float along; float age; };
float g_step;
vec4 g_material;
vec4 tick(int t, int part) {
    int i = t * 4 + part;
    return texelFetch(u_ticks, ivec2(i % 1024, i / 1024), 0);
}
void column(int k, out vec3 place, out vec4 scale, out vec4 color) {
    int away = k - int(i_part.x);
    away -= int(floor(float(away) / float(u_count))) * u_count;     // % takes no negative
    int life = int(i_part.y + 0.5), first = int(i_part.w + 0.5);
    if (away < life) {
        place = tick(first + away, 0).xyz;
        scale = tick(first + away, 2);
        color = tick(first + away, 3);
        return;
    }
    // Outside its life it is at the nearer end of its way and has no size.
    place = tick(u_count - away >= away - (life - 1) ? first + life - 1 : first, 0).xyz;
    scale = vec4(0.0);
    color = vec4(0.0);
}
void between(float frame, out vec3 place, out vec4 scale, out vec4 color) {
    vec3 p; vec4 s, c;
    int k = int(floor(frame));
    float w = frame - floor(frame);
    column(k, place, scale, color);
    column(k + 1, p, s, c);
    place += (p - place) * w;
    scale += (s - scale) * w;
    color += (c - color) * w;
}
void colour(inout Point point, vec4 color, float left) {
    point.color = vec4(max(color.rgb * u_tint.rgb * g_material.z, 0.0),
                       clamp(color.a * u_tint.a, 0.0, 1.0) * left);
}
void way(inout Point point, vec3 behind) {
    vec3 d = point.centre - behind;
    float n = length(d);
    point.stands = !(n > 0.0);
    point.ahead = point.stands ? vec3(0.0) : d / n;
}
vec3 beside(vec3 place, vec3 offset) { return place + vec3(u_side * offset.x, offset.yz); }
Point trailing(int piece) {
    Point point; vec3 place, before; vec4 scale, color, s, c;
    float count = float(u_count);
    float newest_f = clamp(u_frame / count - u_late, 0.0, 1.0) * count;
    int newest = int(newest_f);
    float part = clamp(newest_f - float(newest), 0.0, 1.0), total = float(u_pieces) + 1.0;
    int slot = (newest - (piece - 1) + u_count) % u_count;
    int last = (slot - 1 + u_count) % u_count;
    point.age = piece == 0 ? 0.0 : (float(piece - 1) + part) / total;
    between(point.age * (count - 1.0), place, scale, color);
    between((float(piece) + part) / total * (count - 1.0), before, s, c);
    point.centre = beside(piece == 0 ? u_model[3].xyz : place_at(slot), place);
    vec3 behind = beside(place_at(last), before);
    if (behind == point.centre && piece != 0) behind = beside(point.centre, vec3(-1.0, 0.0, 0.0));
    way(point, behind);
    point.width = scale.x * u_size * is_born(slot)
        * texelFetch(u_places, ivec2(slot, 1), 0).x;
    point.along = point.age;
    colour(point, color, clamp(float(u_pieces - piece), 0.0, 1.0)
                         * clamp(u_tail.x - point.age * u_tail.y, 0.0, 1.0));
    return point;
}
Point marching(int piece) {
    Point point; vec3 place, before; vec4 scale, color, s, c;
    float frames = float(u_count), age = u_frame / frames;
    float base = floor(age / g_step) * g_step;
    float now = piece == 0 ? age : base - float(piece - 1) * g_step;
    between(now * frames, place, scale, color);
    between((base - float(piece) * g_step) * frames, before, s, c);
    float along = clamp(abs(age - now) / (float(u_pieces - 1) * g_step), 0.0, 1.0);
    point.age = along;
    point.centre = (g_model * vec4(place, 1.0)).xyz;
    way(point, (g_model * vec4(before, 1.0)).xyz);
    point.width = scale.x * g_size;
    point.along = -along * g_material.y;
    float left = along <= u_brightest ? clamp(along / u_brightest, 0.0, 1.0)
                                      : clamp((1.0 - along) / (1.0 - u_brightest), 0.0, 1.0);
    point.color = vec4(max(color.rgb * u_tint.rgb * g_material.z, 0.0),
                       clamp(color.a * u_tint.a, 0.0, 1.0) * left);
    return point;
}
void main() {
    gl_Position = vec4(2.0, 2.0, 2.0, 1.0);   // outside the clip volume
    v_line = vec2(0.0); v_crop = vec4(0.0); v_color = vec4(0.0); v_normal = u_facing;
    v_occlusion = 0.0; v_quat = vec4(0.0, 0.0, 0.0, 1.0);
    v_width = 0.0; v_depth = 0.0; v_world = vec3(0.0);
    // The material that the particle's own size names now (0 when it is dead).
    vec3 p; vec4 now, c;
    between(u_frame, p, now, c);
    int material = clamp(int(now.w + 0.5), 0, 31);
    g_material = u_stream[material * 2];
    v_crop = u_stream[material * 2 + 1];
    g_step = g_material.x;
    if (u_trail == 0 && !(g_step > 0.0)) return;
    float age = mod(u_frame - (1.0 - i_extra.x) - i_part.x + float(u_count), float(u_count));
    find_emitter(int(i_part.x), u_count, i_extra.x);
    int piece = gl_VertexID / 6, corner = CORNERS[gl_VertexID % 6];
    Point here, other;
    if (u_trail == 1) {
        here = trailing(piece + corner / 2);
        other = trailing(piece + 1 - corner / 2);
    } else {
        here = marching(piece + corner / 2);
        other = marching(piece + 1 - corner / 2);
    }
    if (here.stands || other.stands) return;
    // GetVertexDataForLineSegment
    float side = corner % 2 == 0 ? -1.0 : 1.0;
    vec3 across = (u_right * dot(here.ahead, u_up) - u_up * dot(here.ahead, u_right)) * side;
    vec3 world = here.centre + across * here.width;
    v_normal = normalize(mix(u_facing, across, u_bend));
    v_line = vec2(here.along, 0.5 - side * 0.5);
    v_color = here.color;
    if (u_occlude == 1 && u_trail == 1) {
        float front = clamp((dot(u_sun, here.ahead) * 0.5 + 0.5) * 0.5 + 0.5, 0.0, 1.0);
        front = clamp(front * u_contrast.x - u_contrast.y, 0.0, 1.0);
        float share = clamp(here.age * u_along.x - u_along.y, 0.0, 1.0);
        v_occlusion = clamp(mix(1.0 - front, front, share) * u_occludes * u_dark, 0.0, 1.0);
    } else if (u_occlude == 1) {
        vec3 centre = (g_model * vec4(u_center, 1.0)).xyz;
        vec3 reach = max(abs((g_model * vec4(u_extents, 0.0)).xyz), vec3(1e-9));
        v_occlusion = clamp(dot((centre - world) / reach, u_sun) * 0.5 + 0.5, 0.0, 1.0) * u_occludes;
    }
    v_world = world;
    v_width = here.width;
    vec4 seen = u_view * vec4(world, 1.0);
    gl_Position = u_proj * seen;
    v_depth = -seen.z;
}
