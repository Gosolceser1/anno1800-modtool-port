
#version 330 core
in vec2 v_uv;
uniform sampler2D u_tex;
uniform vec4 u_factor;
uniform int u_mode;
uniform float u_alpha_cutoff;
uniform bool u_by_texture;     // a shadow: only the texture tells where its holes are (psShadow, psLocalShadow)
in float v_opacity;
uniform vec2 u_dither;
uniform vec2 u_thin;
uniform float u_part_gone;     // how much of a part's shadow is not there
in vec3 v_world;
flat in float v_ghost;

flat in ivec4 v_cell;           // the chunk from 1, 0: not broken; the seed; cells to x and y
flat in int v_cells;
in vec3 v_in_cells;
float cell_chance(int chunk, int axis) {
    uint n = uint(v_cell.y) * 1973u + uint(chunk) * 9277u + uint(axis) * 26699u + 1u;
    n = (n << 13) ^ n;
    n = n * (n * n * 15731u + 789221u) + 1376312589u;
    return float(n >> 8 & 0xffffu) / 65535.0;
}
// Whether another chunk is nearer than the one that is drawn: it stops at the first of those.
// The finished picture asks the same in scene.frag, where the width of the crack counts too.
float chunk_away(vec3 at, int chunk, ivec3 of) {
    vec3 way = at - 0.5 - vec3(chunk % of.x, chunk / of.x % of.y, chunk / (of.x * of.y));
    for (int axis = 0; axis < 3; axis++)
        if (of[axis] == 1) way[axis] = 0.0;
        else way[axis] -= (2.0 * cell_chance(chunk, axis) - 1.0) * 0.34;
    return dot(way, way);
}
bool other_chunk() {
    if (v_cell.x == 0) return false;
    vec3 at = v_in_cells, p = v_in_cells * 9.0;
    at += 0.075 * sin(p.yzx * 1.7 + 2.0 * sin(p.zxy * 1.1)) + 0.03 * sin(p.zxy * 6.1 + p.yzx * 4.3);
    ivec3 of = ivec3(v_cell.zw, v_cells / (v_cell.z * v_cell.w));
    int own = v_cell.x - 1;
    float far = chunk_away(at, own, of);
    for (int chunk = 0; chunk < v_cells; chunk++) {
        if (chunk == own) continue;     // rounded otherwise it could be nearer than itself
        float other = chunk_away(at, chunk, of);
        if (chunk < own ? other <= far : other < far) return true;
    }
    return false;
}

const float SOOT_RISES = 2.2;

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
float burn_ragged(vec3 at) {    // -1 to 1
    vec3 where = at / u_burn.y + 64.0;
    return (burn_noise(where * 0.45) * 0.42 + burn_noise(where * 1.1) * 0.3 + burn_noise(where * 2.9) * 0.18 + burn_noise(where * 7.7) * 0.1) * 2.0 - 1.0;
}

const float SCAN_SHIFT = 64.37;

uniform vec4 u_scan;            // hologram.Scan.front (the third: 0 without one)
uniform vec4 u_scan_way;        // and its way
uniform int u_half_there;       // as in scene.frag
uniform vec4 u_scan_look;       // and look
float scan_along(vec3 at) {
    float later = 0.0;
    if (u_scan_look.y > 0.0) {
        vec3 cell = floor(at / u_scan_look.y + SCAN_SHIFT);
        later = (burn_hash(ivec3(cell)) - 0.5) * u_scan_look.z;
        at = (cell + 0.5 - SCAN_SHIFT) * u_scan_look.y;
    }
    return later + (u_scan_way.w > 0.0 ? distance(at, u_scan_way.xyz) : dot(at, u_scan_way.xyz));
}
bool not_yet(vec3 at) { return u_scan.z > 0.0 && scan_along(at) > u_scan.y; }
bool still_scan(vec3 at) { return u_scan.z > 0.0 && scan_along(at) > u_scan.x; }

uniform vec4 u_hole;            // its centre and radius (0: none, below 0: it alone is shown)
uniform vec4 u_loose[24];      // burn_loose.Loose: low end and radius (0: none), high end
float beside_loose(vec3 at) {
    float nearest = 1.0e9;
    for (int i = 0; i < 24 && u_loose[i].w > 0.0; i += 2) {
        vec3 way = u_loose[i + 1].xyz - u_loose[i].xyz, from = at - u_loose[i].xyz;
        float share = clamp(dot(from, way) / max(dot(way, way), 1.0e-12), 0.0, 1.0);
        nearest = min(nearest, length(from - way * share) - u_loose[i].w);
    }
    return nearest;
}
float beside_hole(vec3 at) {    // how far a point is inside what stays
    if (u_hole.w == 0.0) return 1.0;
    float outside = distance(at, u_hole.xyz) - abs(u_hole.w);
    // Further away the ragged edge cannot reach, and the noise costs.
    if (u_burn.z > 0.0 && abs(outside) < u_burn.x + u_burn.z * SOOT_RISES)
        outside += burn_ragged(at) * u_burn.x;
    if (u_loose[0].w > 0.0) outside = min(outside, beside_loose(at));
    return u_hole.w > 0.0 ? outside : -outside;
}

uniform vec4 u_plan;            // as in depth.vert
bool has_no_shadow(vec3 at) {   // a plan has none, an upgraded house one that grows (psUpgradeShadow)
    if (u_plan.x < 0.5 || u_plan.x > 2.5 && u_plan.x < 3.5) return false;
    float up = clamp((at.y - u_plan.z) / (u_plan.w * 1.8), 0.0, 1.0);
    return u_plan.x < 2.5 || clamp(u_plan.y, 0.0, 1.0) < pow(up, 0.6);
}

void main() {
    // Before any hole: behind a discard the slopes of a texture are undefined for the dots beside it.
    float seen = u_mode == 1 ? texture(u_tex, v_uv).a : 1.0;
    if (has_no_shadow(v_world)) discard;
    if (beside_hole(v_world) < 0.0 || not_yet(v_world) || other_chunk()) discard;
    // The shadow of a piece that fades in the exploded view gets thinner with it (the viewer's).
    if (v_ghost > 0.0 && v_ghost * 1.25 > fract(52.9829189 * fract(dot(
            gl_FragCoord.xy, vec2(0.06711056, 0.00583715))))) discard;
    // model_footer.fxh psShadow: DitheredClip for a see-through object.
    float there = v_opacity * (1.0 - u_part_gone) * (1.0 - u_thin.x) * (1.0 - u_thin.y);
    // The camera's own depth has nothing of what is mixed.
    if (u_half_there == 1 && !u_by_texture && there < 1.0) discard;
    if (there < 1.0 && there < fract(dot(gl_FragCoord.xy, u_dither))) discard;
    if (u_mode == 1) {
        float a = seen;
        if (!u_by_texture) a *= u_factor.a;
        if (a < u_alpha_cutoff) discard;
    }
}
