
#version 330 core
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec2 a_uv;
layout(location = 2) in vec4 a_joints;
layout(location = 3) in vec4 a_weights;
layout(location = 4) in vec3 a_normal;
uniform float u_uv_scroll;  // cTexScrollSpeed * sequence seconds
uniform mat4 u_proj;
uniform mat4 u_view;
uniform mat4 u_light_vp;
uniform sampler2D u_bone_tex;   // bone palette: 4 RGBA32F texels per mat4 column, 256 bones a row
uniform int u_bone_count;

layout(location = 10) in vec4 a_joints1;   // sets 1..3 (gl_influences)
layout(location = 11) in vec4 a_weights1;
layout(location = 12) in vec4 a_joints2;
layout(location = 13) in vec4 a_weights2;
layout(location = 14) in vec4 a_joints3;
layout(location = 15) in vec4 a_weights3;
vec2 influence(int k) {
    int at = k % 4;
    if (k < 4) return vec2(a_joints[at], a_weights[at]);
    if (k < 8) return vec2(a_joints1[at], a_weights1[at]);
    if (k < 12) return vec2(a_joints2[at], a_weights2[at]);
    return vec2(a_joints3[at], a_weights3[at]);
}

layout(location = 5) in vec4 a_wind0;   // plant centre x, z (game space), object-space y, foliage mask
layout(location = 6) in vec4 a_wind1;   // plant scale y, mode, X mirror sign, cWindColorBoost
layout(location = 7) in vec4 a_wind2;   // PROP_TINT_ENABLED colour (rgb; 1 without), unused
layout(location = 8) in vec4 a_wind3;   // 1800: how far trunk and leaves bend
uniform int u_wind_on;                  // 1: Anno 1800 plants sway
uniform float u_wind_time;              // cTimer.x: viewer playback seconds
uniform vec3 u_wind;                    // cWindDirection.xy, cWindStrength
uniform vec4 u_wind_eye;                // CamPosition in game space, FOV.w (FOVDistanceScale)
uniform vec3 u_wind_fade;               // none from here on, whole up to; share of a show's wind
uniform vec2 u_wind_way;                // cAccumulatedWind
uniform sampler2D u_wind_noise;         // cNoiseTex2 (noise01)
uniform int u_wind_has_noise;
float g_wind_boost = 1.0;
// Fragment tint of prop_plant.fx:578: where the interpolated foliage mask
// (.a) is > 0, albedo *= cDiffuseColor * prop tint (.rgb); .a = 1 off plants.
invariant gl_Position;     // the depth that is drawn first and the light have the same

out vec4 v_wind_tint;
// Raw C4b vertex data (model_base.fxh:129-143): R = trunk/leaf mask, A =
// tree per-vertex AO / material blend / wind-ripple weight.  Carried in
// a_wind3.zw for 117 materials (corner_floats); unused by 1800 modes.
out float v_color_leaf;
out float v_color_alpha;
out float v_wind_mirror;
out vec2 v_logo;             // cloth of Anno 1800: its place on the logo of the owner
out vec2 v_wind_centre;
uniform int u_ripple_on;                // WIND_RIPPLES_ENABLED
uniform sampler2D u_wind_ripple;        // cWindRippleTex
uniform float u_ripple_tiling;          // cWindRippleTiling
uniform float u_ripple_speed;           // cWindRippleSpeed
uniform float u_ripple_mesh_intensity;  // cWindRippleMeshIntensity
uniform float u_ripple_normal_intensity; // cWindRippleNormalIntensity
uniform int u_ripple_vertex_color;      // 117 VERTEX_COLOR_WIND_RIPPLES_ENABLED
uniform vec2 u_ripple_scroll;           // cloth only (cloth_ripples)


uniform vec4 u_waves[4];           // Wave: x, z, gone, strong
uniform int u_wave_count;
uniform float u_wave_size;              // the model's diagonal

vec3 g_wind = vec3(0.0);
void feel_waves(vec2 place) {
    g_wind = u_wind;
    if (u_wave_count == 0) return;
    vec2 blows = u_wind.xy * u_wind.z;
    for (int number = 0; number < u_wave_count; number++) {
        vec4 wave = u_waves[number];
        vec2 away = place - wave.xy;
        float far = length(away);
        float since = wave.z - far / (2.2 * u_wave_size);
        if (since <= 0.0 || far <= 1e-6) continue;
        float reach = far / (0.45 * u_wave_size);
        blows += away / far * wave.w * min(1.0, since / 0.05) * (1.0 - since / 0.4)
            * exp(-since / 0.4) / (1.0 + reach * reach);
    }
    float strong = length(blows);
    g_wind = strong > 1e-6 ? vec3(blows / strong, strong) : vec3(u_wind.xy, 0.0);
}


uniform vec4 u_flaps[8];           // Flap: x, z, gone, strong
uniform int u_flap_count;
uniform float u_flap_size;              // the model's diagonal
uniform vec3 u_flap_storm;              // which way it blows, x and z, and how fully
vec3 banner_flaps(vec4 sheet, vec2 way, float down) {
    if (down <= 0.0 || (u_flap_count == 0 && u_flap_storm.z <= 0.0)) return vec3(0.0);
    float angle = 0.0;
    for (int number = 0; number < u_flap_count; number++) {
        vec4 blow = u_flaps[number];
        vec2 away = sheet.xy - blow.xy;
        float far = length(away) / u_flap_size;
        float since = blow.z - far / 2.2 - 0.16 * down;
        if (since <= 0.0) continue;
        float reach = far / 0.6;
        float side = dot(away, way) < 0.0 ? -1.0 : 1.0;
        angle += side * 1.15 * blow.w / (1.0 + reach * reach)
            * (sin(9.4248 * since)
               + 0.3 * down * sin(29.5310 * since));
    }
    if (u_flap_storm.z > 0.0) {
        float seconds = u_wind_time - 0.16 * down + dot(sheet.xy, vec2(0.37, 0.61));
        float across = dot(u_flap_storm.xy, way);
        angle += 0.75 * u_flap_storm.z * ((across < 0.0 ? -1.0 : 1.0)
            * (0.35 + 0.65 * abs(across)) * (0.7 + 0.3 * sin(5.3 * seconds))
            + 0.3 * down * sin(17.0 * seconds));
    }
    angle = 1.35 * angle / (abs(angle) + 1.35);     // never a kink at a limit
    if (sheet.w > 0.5) angle = abs(angle);      // it slaps against the wall
    angle *= 0.4 + 0.6 * down;
    float out_of_it = sheet.z * down * sin(angle);
    return vec3(way.x * out_of_it, sheet.z * down * (1.0 - cos(angle)), way.y * out_of_it);
}

float wind_rand(float seed1, float seed2) {
    return fract(sin(dot(vec2(seed1, seed2), vec2(12.9898, 78.233))) * 43758.5453);
}

// functions.fxh:728 ComputeWind (game space).
vec3 compute_wind(vec3 p, float pos_os_y, vec2 centre, vec3 normal, float leaf, float trunk) {
    float t = u_wind_time;
    vec2 dir = g_wind.xy;
    float intensity = pow(clamp(pos_os_y / 3.5, 0.0, 1.0), 1.5);
    float r = wind_rand(centre.x, centre.y) * centre.x * centre.y;
    vec2 local_dir = normalize(dir + vec2(fract(r) - 0.5));
    float strength = g_wind.z + pow(clamp(sin(t * 0.4 + p.x * -dir.x * 0.01
                                                + p.z * -dir.y * 0.01), 0.0, 1.0), 1.5) * 4.0;
    vec3 q = p + normal * (leaf * sin(t * 10.0 + r + (p.x + p.y + p.z) * 10.0) * strength * 0.01);
    vec2 swing = local_dir * (trunk * sin(t + r * 0.1) * intensity * max(0.5, strength) * 0.15);
    vec2 lean = local_dir * (trunk * intensity * strength * 0.15);
    q.xz += swing + lean;
    q.y -= length(swing + lean) * 0.15;
    return q;
}

vec4 wind_noise(vec2 uv) {
    return u_wind_has_noise == 1 ? textureLod(u_wind_noise, uv, 0.0) : vec4(0.5);
}

// functions_prop.fxh:230 ComputeFieldWind (game space); sets g_wind_boost.
vec3 compute_field_wind(vec3 p, float scale_y, float pos_os_y, float color_boost) {
    float t = u_wind_time;
    vec2 displacement = vec2(0.0);
    float height = pow(clamp(pos_os_y / 3.5, 0.0, 1.0), 1.5);
    vec2 line_dir = normalize(vec2(1.0, 1.0));
    float pos_value = p.x * line_dir.x + p.z * line_dir.y;
    float line_offset = wind_noise(p.xz * 0.01).a * 2.0 - 1.0;
    vec2 noise_sample = wind_noise(vec2(t * 0.1, 0.0)).ga * 0.5 + 1.0;
    float line_variation = 7.0 * noise_sample.y;
    float size = 10.0 * noise_sample.x;
    float cur = mod(abs(pos_value + line_offset * line_variation - 4.0 * t), 16.0);
    float bounce_centre = size * 0.25;
    float bounce_size = size * 0.25;
    float back_centre = size * 0.5;
    float back_size = size * 0.4;
    if (cur < back_centre + back_size) {
        float local_strength = wind_noise(p.xz * 0.25).g;
        float bounce = clamp((abs(cur - bounce_centre) - bounce_size) / -bounce_size, 0.0, 1.0);
        bounce = bounce * bounce * (3.0 - 2.0 * bounce);
        float back = clamp((abs(cur - back_centre) - back_size) / -back_size, 0.0, 1.0);
        back = back * back * (3.0 - 2.0 * back);
        vec2 total = height * 5.0 * g_wind.xy * g_wind.z;
        displacement += (bounce * total - back * total * 0.5) * local_strength;
    }
    displacement += height * g_wind.xy * sin(t * 7.0) * g_wind.z * 0.15;
    displacement *= clamp(max(scale_y, 0.01), 0.0, 1.0);
    float travel = length(displacement);
    g_wind_boost = 1.0 + travel * color_boost;
    return vec3(p.x + displacement.x, p.y - travel * 0.15, p.z + displacement.y);
}

// functions_environment.fxh ApplyWindRipplesVS in game space.
vec3 wind_ripple_move(vec3 p, float pos_os_y, float vertex_alpha) {
    float strength = g_wind.z * (u_ripple_vertex_color == 1 ? vertex_alpha : 1.0);
    vec2 ripple0 = p.xz * u_ripple_tiling + u_ripple_speed * -u_wind_way * 0.05;
    vec2 ripple1 = p.xz * u_ripple_tiling + u_ripple_speed * -u_wind_way * -0.015;
    vec4 s0 = textureLod(u_wind_ripple, ripple0 * 0.5, 2.0);
    vec4 s1 = textureLod(u_wind_ripple, ripple1 * 0.5, 2.0);
    float offset = (s0.g * 2.0 - 1.0) * (s1.g * 2.0 - 1.0);
    offset *= clamp(pos_os_y / 0.3, 0.0, 1.0);
    vec3 wind_dir_ws = vec3(g_wind.x, 0.0, g_wind.y);
    p += wind_dir_ws * offset * u_ripple_mesh_intensity * min(strength, 1.5);
    return p;
}


uniform sampler2D u_wind_gust;          // cWindTex (wind_texture.dds, R)
uniform int u_wind_has_gust;

vec4 wind_gust_tex(vec2 uv) {
    return u_wind_has_gust == 1 ? textureLod(u_wind_gust, uv, 0.0) : vec4(0.5);
}

// functions.fxh:1046 TeaRand (one TEA round).
uint wind117_tea(uint v0, uint v1) {
    v0 += ((v1 << 4u) + 0xa341316cu) ^ (v1 + 0x9e3779b9u) ^ ((v1 >> 5u) + 0xc8013ea4u);
    v1 += ((v0 << 4u) + 0xad90777du) ^ (v0 + 0x9e3779b9u) ^ ((v0 >> 5u) + 0x7e95761eu);
    return v1;
}

// normalize() that returns 0 for a zero vector (HLSL gives NaN there).
vec3 wind117_unit(vec3 v) {
    float l = length(v);
    return l > 0.0 ? v / l : vec3(0.0);
}

vec2 wind117_unit2(vec2 v) {
    float l = length(v);
    return l > 0.0 ? v / l : vec2(0.0);
}

// functions_wind.fxh:61 WindGustStrength: 0.9..1.1 (1 without textures).
float wind117_gust(vec3 p, vec2 acc) {
    vec2 lf = (p.xz - acc * 0.9) / 53.0;
    vec2 sx = (p.xz + acc * 0.16) / 13.0;
    vec2 sy = (p.xz * 0.97 + acc * 0.16 * 1.13) / 13.0;
    vec2 offset = vec2(wind_noise(sx).g, wind_noise(sy).b) * 2.0;
    lf += offset / 53.0;
    float sample_lf = wind_gust_tex(lf).r * 2.0 - 1.0;
    float sample_vlf = wind_noise(p.xz / 500.0 + acc * 0.01).g * 2.0 - 1.0;
    return 1.0 + 0.1 * clamp(2.0 * sample_lf * sample_vlf, 0.0, 1.0);
}

// ComputeWind (functions_wind.fxh:214) in game space, then the wildfire lerp.
// a = (height exponent, -, -, colour boost) from a_wind1; b / c the rest of
// Wind [ModelPlant] (corner_floats). Sets g_wind_boost.
vec3 wind117_move(vec3 rest, float pos_os_y, vec2 centre, float leaf, vec4 a, vec4 b, vec4 c) {
    float t = u_wind_time;
    vec2 dir = g_wind.xy;
    // GetWindDistanceFactor; the wind of a show blows everywhere.
    float far = length(u_wind_eye.xyz - rest) * u_wind_eye.w;
    float near = u_wind_fade.x == u_wind_fade.y ? 1.0
        : clamp((far - u_wind_fade.x) / (u_wind_fade.y - u_wind_fade.x), 0.0, 1.0);
    float strength = g_wind.z * mix(near, 1.0, u_wind_fade.z);
    vec3 trunk = vec3(centre.x, rest.y - pos_os_y, centre.y);
    float gust = wind117_gust(rest, u_wind_way);
    g_wind_boost = 1.0 + (gust - 1.0) * a.w * strength * 0.5;
    vec3 p = rest;
    // LeafRippleSpeedTree
    float seed = float(wind117_tea(uint(int((p.x + p.y) * 100.0)), uint(int(p.z * 100.0)))) / 10000.0;
    float ripple = 0.01 * c.y * sin((t + seed) * 10.0 * c.x);
    p += wind117_unit(p - trunk) * ripple * leaf;
    // BranchWind
    float keep = length(p.xz - trunk.xz);
    float osc = sin(t) + sin(0.689 * t) * sin(t);
    p += wind117_unit(vec3(dir.x, 0.0, dir.y)) * (osc * gust * strength * leaf * b.w);
    p.xz = wind117_unit2(p.xz - trunk.xz) * keep + trunk.xz;
    // GlobalWindSpeedTree
    float length_ws = length(p - trunk);
    float height = p.y - trunk.y;
    float adherence = b.z;
    float bend = pow(abs(max(0.0, height - (1.0 / adherence) * 0.25) * adherence), a.x);
    vec2 waves = sin(6.28318530718 * b.y * vec2(trunk.x + t, trunk.z + t * 0.8));
    float move = (b.x * (waves.x + waves.y * waves.y) + 0.1 / adherence) * bend;
    p.xz += wind117_unit2(dir) * clamp(gust * strength * 0.25, 0.0, 1.0) * move;
    p = wind117_unit(p - trunk) * length_ws + trunk;
    return mix(p, rest, 0.3);
}

// functions_vegetation.fxh:68 ComputeRiverMovement in game space.
vec3 wind117_river(vec3 p, vec2 river, float mask, float frequency, float amount) {
    float t = u_wind_time;
    float offset = dot(vec3(river.x, 0.0, river.y), p) * frequency;
    vec2 waves = sin(vec2(t + offset, t * 0.8127687481 + offset) * frequency);
    float side = (waves.x + waves.y * waves.y) * amount * mask;
    return p + vec3(river.y, 0.0, -river.x) * side;
}

// Viewer-space position of a vertex after the game's wind.
vec3 plant_wind(vec3 position, vec3 normal) {
    int mode = int(a_wind1.y + 0.5);
    if (mode == 7) {            // no plant: the piece data of vertex_animation_117
        v_wind_tint = vec4(1.0);
        v_color_leaf = 0.0;
        v_color_alpha = 1.0;
        v_wind_mirror = 0.0;
        v_wind_centre = vec2(0.0);
        v_logo = vec2(0.0);
        return position;
    }
    bool c4b_mode = mode >= 4 || mode == 6;
    // The 1800 plant tint is 1800 only: 117 modes keep cDiffuseColor as is.
    v_wind_tint = (mode == 0 || mode >= 4) ? vec4(1.0) : vec4(a_wind2.rgb, a_wind0.w);
    v_color_leaf = c4b_mode ? a_wind3.z : a_wind0.w;
    v_color_alpha = c4b_mode ? a_wind3.w : 1.0;
    v_wind_mirror = a_wind1.z;
    v_wind_centre = a_wind0.xy;
    v_logo = mode == 6 || mode == 8 ? a_wind3.xy : vec2(0.0);
    if (mode == 0 || mode == 8) {   // 8: no wind, only the colours of the corner
        return position;
    }
    float mirror = a_wind1.z;
    vec3 p = vec3(position.x * mirror, position.y, position.z);
    vec3 n = vec3(normal.x * mirror, normal.y, normal.z);
    // A plant leans as one; fields and ripples have no centre.
    feel_waves(mode == 3 || mode >= 5 ? p.xz : a_wind0.xy);
    if (u_ripple_on == 1) {
        p = wind_ripple_move(p, a_wind0.z, v_color_alpha);
    }
    if (mode == 6) {
        if (u_ripple_on == 1)           // of a Show effect, not the game's
            p += banner_flaps(vec4(a_wind0.xy, a_wind2.z, a_wind1.w), a_wind2.xy, a_wind2.w)
                * (u_ripple_vertex_color == 1 ? v_color_alpha : 1.0);
        return vec3(p.x * mirror, p.y, p.z);
    }
    if (u_wind_on == 0) {
        return position;
    }
    float scale_y = a_wind1.x;
    vec3 q;
    if (mode == 5) {
        q = wind117_river(p, a_wind0.xy, a_wind0.z, a_wind2.x, a_wind2.y);
    } else if (mode == 4) {
        q = wind117_move(p, a_wind0.z, a_wind0.xy, a_wind0.w, a_wind1, a_wind2, a_wind3);
    } else if (mode == 3) {
        q = compute_field_wind(p, scale_y, a_wind0.z, a_wind1.w);
    } else if (mode == 2) {
        q = compute_wind(p, a_wind0.z, a_wind0.xy, vec3(g_wind.x, 0.0, g_wind.y),
                         a_wind3.y * scale_y * a_wind0.z,
                         a_wind3.x * scale_y);
    } else {
        q = compute_wind(p, a_wind0.z, a_wind0.xy, n,
                         a_wind3.y * scale_y * a_wind0.w, a_wind3.x * scale_y);
    }
    return vec3(q.x * mirror, q.y, q.z);
}

uniform int u_pieces_on;                // this material's pieces fly
uniform vec4 u_piece_ranges;            // position min, max; pivot min, max
uniform vec4 u_piece_frames;            // key frames, speed, looped, smooth
uniform vec3 u_piece_signs;             // FixCoordinateSystem of a vector
uniform vec3 u_piece_turns;             // the same of a quaternion's xyz
uniform sampler2D u_piece_position;     // cVtxAnimPosTex
uniform sampler2D u_piece_rotation;     // cVtxAnimRotTex
uniform float u_piece_repeat;           // seconds; 0: once
vec3 piece_turned(vec4 q, vec3 v) {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}
void piece_at(vec2 uv, vec3 at_origin, vec3 normal, out vec3 position, out vec3 turned) {
    vec3 place = textureLod(u_piece_position, uv, 0.0).xyz;
    place = (place * (u_piece_ranges.y - u_piece_ranges.x) + u_piece_ranges.x) * u_piece_signs;
    vec4 q = textureLod(u_piece_rotation, uv, 0.0) * 2.0 - 1.0;
    q.xyz *= u_piece_turns;
    position = piece_turned(q, at_origin) + place;
    turned = piece_turned(q, normal);
}
void fly(inout vec3 position, inout vec3 normal) {
    if (u_pieces_on == 0 || int(a_wind1.y + 0.5) != 7) return;
    vec4 back = vec4(-a_wind0.xyz, a_wind0.w);
    vec3 own = piece_turned(back, position - a_wind2.xyz) / a_wind3.xyz;
    vec3 own_normal = normalize(piece_turned(back, normal) * a_wind3.xyz);
    float frames = u_piece_frames.x;
    float one = 1.0 / frames;
    float seconds = u_piece_repeat > 0.0 ? mod(u_wind_time, u_piece_repeat) : u_wind_time;
    float now = u_piece_frames.y * seconds;
    float next = now + one;
    if (u_piece_frames.z > 0.5) {
        now = fract(now);
        next = fract(next);
    } else {
        now = min(now, 1.0 - one);
        next = min(next, 1.0 - one);
    }
    float between = u_piece_frames.w > 0.5 ? fract(now * frames) : 0.0;
    now = floor(now * frames) / frames;
    next = floor(next * frames) / frames;
    vec3 pivot = vec3(a_wind1.w, a_wind2.w, a_wind3.w);
    pivot = (pivot * (u_piece_ranges.w - u_piece_ranges.z) + u_piece_ranges.z) * u_piece_signs;
    vec2 uv = vec2(a_wind1.x, a_wind1.z);
    vec3 p0, p1, n0, n1;
    piece_at(uv + vec2(0.0, now), own - pivot, own_normal, p0, n0);
    piece_at(uv + vec2(0.0, next), own - pivot, own_normal, p1, n1);
    vec3 moved = mix(p0, p1, between);
    vec3 moved_normal = mix(n0, n1, between);
    position = piece_turned(a_wind0, moved * a_wind3.xyz) + a_wind2.xyz;
    normal = normalize(piece_turned(a_wind0, moved_normal / a_wind3.xyz));
}

// The instance's bones (shared_geometry), ground share, piece of the exploded view.
layout(location = 9) in vec4 a_shifts;     // w: the place of the copy (model_places)
uniform float u_ground_offset;          // how far the ground was moved since the package was made
uniform int u_pieces_apart;             // the exploded view is open (gl_exploded)
uniform sampler2D u_piece_moves;
out vec3 v_apart;                       // how far it took this corner
flat out int v_piece;                   // from 1; 0: no piece (the grid and other lines)
flat out float v_ghost;                 // the share of the piece that is not drawn
flat out ivec4 v_cell;                  // of a broken piece: see shards.GLSL
flat out int v_cells;
out vec3 v_in_cells;
flat out float v_cracked;               // 0 to 1: how far cracks run over a piece that still holds
uniform vec4 u_slice;                   // what stays of the picture: xyz * point + w >= 0
uniform vec4 u_floor;                   // y: 1 where what has moved is not drawn under the height x
out float gl_ClipDistance[8];           // 4, 5: the story of a wall that is cut; 6: the slice; 7: u_floor
vec4 g_turned = vec4(0.0, 0.0, 0.0, 1.0);        // how the piece is turned (tumbling)
vec3 turned_apart(vec3 way) {           // a normal, once on_ground knows the piece
    return way + 2.0 * cross(g_turned.xyz, cross(g_turned.xyz, way) + g_turned.w * way);
}
uniform vec4 u_plan;            // a building as the games plan it (planned.rs): look, time, foot, half its height
uniform vec4 u_plan_more;       // half its longest side, clock, how bright what has no light is
// ConstructionDeform of ghost.fx (both games): what is being built sinks and comes up again.
vec3 as_planned(vec3 at) {
    if (u_plan.x < 1.5 || u_plan.x > 3.5 || at.y <= u_plan.z) return at;
    float up = clamp((at.y - u_plan.z) / (u_plan.w * 1.8), 0.0, 1.0);
    float swing = abs(fract(clamp(u_plan.y * 2.0, 0.0, 1.0) - 0.5) * 2.0 - 1.0);
    return at - vec3(0.0, swing * swing * 0.4 * (0.25 + u_plan_more.x * 0.25) * up, 0.0);
}
vec3 g_moved = vec3(0.0), g_pivot = vec3(0.0);  // how its piece goes, once on_ground knows it
vec3 on_ground(vec3 position) {
    v_apart = vec3(0.0);
    v_piece = 0;
    v_ghost = 0.0;
    v_cell = ivec4(0);
    v_cells = 0;
    v_in_cells = vec3(0.0);
    v_cracked = 0.0;
    bool stays = false;
    gl_ClipDistance[4] = gl_ClipDistance[5] = 1.0;
    if (u_pieces_apart != 0) {
        int piece = int(a_shifts.z + 0.5);
        ivec2 at = ivec2(2 * (piece % 512), piece / 512);
        vec4 move = texelFetch(u_piece_moves, at, 0);
        vec4 story = texelFetch(u_piece_moves, at + ivec2(1, 0), 0);    // lowest, highest, piece, turn
        v_apart = g_moved = move.xyz;
        v_ghost = move.w;
        v_piece = int(story.z + 0.5);
        gl_ClipDistance[4] = position.y - story.x;
        gl_ClipDistance[5] = story.y - position.y;
        stays = story.w < 0.0;              // the ground itself: u_floor does not cut it
        if (abs(story.w) > 0.5) {
            int turn = int(abs(story.w) + 0.5);
            ivec2 row = ivec2(2 * (turn % 512), turn / 512);
            g_turned = texelFetch(u_piece_moves, row, 0);
            vec4 pivot = texelFetch(u_piece_moves, row + ivec2(1, 0), 0);
            g_pivot = pivot.xyz;
            vec3 arm = position - pivot.xyz;
            v_apart += turned_apart(arm) - arm;
            if (pivot.w > 0.5) {                // broken: which chunk is drawn, of what grid
                int chunk = int(pivot.w + 0.5) % 16, grid = int(pivot.w + 0.5) / 16;
                row = ivec2(2 * (grid % 512), grid / 512);
                vec4 low = texelFetch(u_piece_moves, row, 0);
                vec4 wide = texelFetch(u_piece_moves, row + ivec2(1, 0), 0);
                ivec3 count = (ivec3(wide.w + 0.5) >> ivec3(0, 4, 8)) & 15;
                v_cracked = float(int(wide.w + 0.5) >> 12) / 255.0;
                // Its chunks are all in one place still: the first draws the whole piece, without gaps.
                if (v_cracked > 0.0 && chunk > 0) gl_ClipDistance[4] = -1.0;
                v_cell = ivec4(chunk + 1, int(low.w + 0.5), count.xy);
                v_cells = count.x * count.y * count.z;
                v_in_cells = (position - low.xyz) / wide.xyz;
            }
        }
    }
    vec3 at = position + vec3(0.0, u_ground_offset * a_shifts.y, 0.0) + v_apart;
    at = as_planned(at);
    gl_ClipDistance[6] = dot(u_slice, vec4(at, 1.0));
    // What still stands, like a wall of the foundation, only from the depth z below it.
    float under = v_apart != vec3(0.0) ? 0.0 : u_floor.z;
    gl_ClipDistance[7] = u_floor.y > 0.0 && !stays ? at.y - u_floor.x + under : 1.0;
    return at;
}

uniform sampler2D u_places;
flat out vec4 v_place_dye;              // the copy's own clothing colours; w: it has some
flat out vec3 v_place_dye2;
// Put a posed corner at the place of its copy.
void to_place(float number, inout vec3 position, inout vec3 normal) {
    v_place_dye = vec4(0.0);
    v_place_dye2 = vec3(0.0);
    int place = int(number + 0.5) - 2;
    if (place < 0) return;
    ivec2 at = ivec2((place % 256) * 5, place / 256);
    vec4 x = texelFetch(u_places, at, 0);
    vec4 y = texelFetch(u_places, at + ivec2(1, 0), 0);
    vec4 z = texelFetch(u_places, at + ivec2(2, 0), 0);
    v_place_dye = texelFetch(u_places, at + ivec2(3, 0), 0);
    v_place_dye2 = texelFetch(u_places, at + ivec2(4, 0), 0).rgb;
    vec4 posed = vec4(position, 1.0);
    position = vec3(dot(x, posed), dot(y, posed), dot(z, posed));
    normal = vec3(dot(x.xyz, normal), dot(y.xyz, normal), dot(z.xyz, normal));
    float size = length(normal);
    if (size > 0.0) normal /= size;
}

mat4 bone(int slot) {
    ivec2 at = ivec2((slot % 256) * 4, slot / 256);
    return mat4(texelFetch(u_bone_tex, at, 0),
                texelFetch(u_bone_tex, at + ivec2(1, 0), 0),
                texelFetch(u_bone_tex, at + ivec2(2, 0), 0),
                texelFetch(u_bone_tex, at + ivec2(3, 0), 0));
}

uniform vec3 u_nearer;      // toward the camera: metres, least look down, most of the way (Material::nearer)
// ApplyDepthBias and ApplyCameraAngleDepthBias of functions.fxh: only the depth is that of a nearer place.
vec4 pulled(vec4 clip, vec3 seen) {
    if (u_nearer.x <= 0.0) return clip;
    bool is_parallel = u_proj[3][3] > 0.5;
    float way = length(seen);
    vec3 back = is_parallel ? vec3(0.0, 0.0, 1.0) : -seen / max(way, 1e-6);
    float by = u_nearer.x;
    if (u_nearer.y > 0.0) by /= max(u_nearer.y, dot(mat3(u_view) * vec3(0.0, 1.0, 0.0), back));
    // Anno 1800 has no such limit; half the way is ours there: its own camera never comes so near.
    if (!is_parallel) by = min(by, (u_nearer.z > 0.0 ? u_nearer.z : 0.5) * way);
    vec4 near = u_proj * vec4(seen + back * by, 1.0);
    clip.z = max(near.z / near.w, -1.0) * clip.w;       // not before the picture begins: ours too
    return clip;
}
vec4 set_back(vec4 clip, vec3 normal, vec3 to_eye) {
    if (dot(normal, to_eye) < 0.0) clip.z += 4e-06 * clip.w;
    return clip;
}

out vec2 v_uv;
out vec3 v_pos;
out vec3 v_world;
out vec3 v_sky_middle;
uniform vec4 u_sky_box;     // 1800 cEnvironmentBoundingBox: middle, half a side
// Where the middle of that box is: it goes with the piece.
vec3 sky_middle(vec3 at) { return g_moved + g_pivot + turned_apart(at - g_pivot); }
out vec3 v_normal;
out vec3 v_view_dir;
out float v_wind_boost;
out float v_opacity;
out vec3 v_colored;             // the colour that a state gives a part
#ifdef WATER
@WATER_NUMBERS@
// vsBase of model_water.fx, against flicker where two waters lie on each other. The games add a little to the number that
// the depth is made of: Anno 1800 puts the water that much further away, Anno 117, whose depth runs the other way, nearer.
vec4 nudged(vec4 clip, vec3 at, vec3 seen) {
    float dice = fract(-at.x * WATER_NUDGE_X + at.z * WATER_NUDGE_Z);
    vec4 there = u_proj * vec4(seen * (1.0 + WATER_NUDGE * dice), 1.0);
    clip.z = there.z / there.w * clip.w;
    return clip;
}
#endif
void main() {
    vec3 rest = a_pos, rest_normal = a_normal;
    fly(rest, rest_normal);
    vec3 skinned = vec3(0.0);
    vec3 skinned_normal = vec3(0.0);
    float total = 0.0;
    v_opacity = 1.0;
    v_colored = vec3(1.0);
    for (int k = 0; k < 16; ++k) {
        float weight = influence(k).y;
        if (weight <= 0.0) {
            if (k >= 4) break;
            continue;
        }
        int slot = int(influence(k).x + a_shifts.x + 0.5);
        if (slot < 0 || slot >= u_bone_count) {
            continue;
        }
        skinned += (bone(slot) * vec4(rest, 1.0)).xyz * weight;
        skinned_normal += mat3(bone(slot)) * rest_normal * weight;
        v_opacity = 1.0 - bone(slot)[0].w;  // see set_bones
        // Anno 1800 GetObjectColor (model_base.fxh:98); fading.rs packs what is less than white.
        float two = bone(slot)[1].w;
        vec3 color = 1.0 - vec3(mod(two, 16.0), floor(two / 16.0), bone(slot)[2].w) / 15.0;
        v_colored = color * color;
        total += weight;
    }
    // model_common.fxh:181 normalizes after the world matrix. Units are placed
    // at half size: unnormalized, their normals read as missing and drew flat.
    v_normal = total > 0.0 ? skinned_normal : rest_normal;
    float normal_length = length(v_normal);
    if (normal_length > 0.0) v_normal /= normal_length;
    vec3 posed = total > 0.0 ? skinned / total : rest;
    to_place(a_shifts.w, posed, v_normal);
    vec3 position = on_ground(plant_wind(posed, v_normal));
    v_normal = turned_apart(v_normal);
    v_wind_boost = g_wind_boost;
    vec4 view_pos = u_view * vec4(position, 1.0);
    v_pos = view_pos.xyz;
    // Toward the eye: constant for an orthographic camera (u_proj[3][3] == 1),
    // from the point to the eye for a perspective one.
    v_view_dir = u_proj[3][3] > 0.5 ? vec3(0.0, 0.0, 1.0) : -view_pos.xyz;
    v_world = position;
    // The box does not turn with a copy (GetCubemapDirection adds its middle in the world).
    vec3 stands = vec3(0.0), none = vec3(0.0);
    to_place(a_shifts.w, stands, none);
    v_sky_middle = sky_middle(stands + u_sky_box.xyz);
    v_uv = a_uv + vec2(u_uv_scroll, 0.0);
    vec4 clip = u_proj * view_pos;
#ifdef WATER
    if (u_proj[3][3] < 0.5) clip = nudged(clip, position, v_pos);
#endif
    gl_Position = pulled(set_back(clip, mat3(u_view) * v_normal, v_view_dir), v_pos);
}
