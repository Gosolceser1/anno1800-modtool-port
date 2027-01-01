#version 330 core
in vec2 v_uv;
uniform sampler2D u_mask;           // normal and roughness of the water
uniform sampler2D u_mask_depth;
uniform sampler2D u_depth;
uniform sampler2D u_pyramid;
uniform sampler2D u_scene;
uniform int u_downscale;            // cSSRDownscale
uniform float u_thickness;          // cSSRDepthThicknessScale
uniform float u_rough_limit;        // cSSRRoughnessThreshold
uniform float u_highest;            // hiZMaxLevel
//CAMERA
//DEPTH
uniform sampler2D u_noise;          // cBlueNoiseTexRG
uniform sampler2D u_changes;        // what the last picture says of each texel
uniform mat4 u_scene_way;           // from the world into the picture that shows the scene
uniform int u_count;                // cFrameCounter
uniform int u_rays;                 // cSSRSamplesPerQuad
uniform int u_varies;               // cSSRTemporalVarianceEnabled, and there is a last picture
layout(location = 0) out vec4 o_color;
layout(location = 1) out vec4 o_way;
const float FAR = 3.4028234e37;
const float PI = 3.14159265358979;
float load_depth(vec2 texel, int level) {
    level += u_downscale - 1;       // the pyramid starts at the game's level 1
    return texelFetch(u_pyramid, clamp(ivec2(texel), ivec2(0),
                                       textureSize(u_pyramid, level) - 1), level).r;
}
// FFX_SSSR_HierarchicalRaymarch with FFX_SSSR_AdvanceRay, inverted depth.
vec3 march(vec3 origin, vec3 along, vec2 size, out bool valid) {
    // The game gives up a ray with a component of exactly zero. Behind its
    // jittered camera that is chance; here every ray of still water runs
    // straight up the screen, so such a component counts as next to nothing.
    along = mix(along, vec3(1e-9), equal(along, vec3(0.0)));
    vec3 inverse_along = 1.0 / along;
    int first = int(@FIRST_LEVEL@);
    int level = first;
    vec2 cells = size * pow(0.5, float(level));
    vec2 cell = 1.0 / cells;
    vec2 beyond = @OVERSHOOT@ * exp2(float(first)) / size;
    beyond = vec2(along.x < 0.0 ? -beyond.x : beyond.x, along.y < 0.0 ? -beyond.y : beyond.y);
    vec2 side = vec2(along.x < 0.0 ? 0.0 : 1.0, along.y < 0.0 ? 0.0 : 1.0);
    vec2 edge = (floor(cells * origin.xy) + side) * cell + beyond;
    vec2 to_edge = edge * inverse_along.xy - origin.xy * inverse_along.xy;
    float t = min(to_edge.x, to_edge.y);
    vec3 at = origin + t * along;
    valid = true;
    for (int i = 0; i < int(@STEPS@) && level >= first; ++i) {
        vec2 here = cells * at.xy;
        float surface = load_depth(here, level);
        vec3 planes = vec3((floor(here) + side) * cell + beyond, surface);
        vec3 to_plane = planes * inverse_along - origin * inverse_along;
        to_plane.z = along.z < 0.0 ? to_plane.z : FAR;
        float nearest = min(min(to_plane.x, to_plane.y), to_plane.z);
        bool above = surface < at.z;
        // Far behind what the picture shows: the ray passes behind it.
        bool passes = level == first && surface > @BEHIND@ * at.z;
        if (!above && passes) nearest = min(to_plane.x, to_plane.y);
        t = (above || passes) ? nearest : t;
        at = origin + t * along;
        bool at_surface = floatBitsToUint(nearest) == floatBitsToUint(to_plane.z);
        int moved = (passes && !above) ? 0
                  : (at_surface && !passes) ? -1
                  : (above && !at_surface) ? 1 : (passes ? 0 : -1);
        if (moved == -1 || (moved == 1 && level <= int(u_highest))) {
            level += moved;
            cells *= moved == 1 ? 0.5 : 2.0;
            cell *= moved == 1 ? 2.0 : 0.5;
        }
        if (at.xy != clamp(at.xy, 0.0, 1.0)) { valid = false; break; }
    }
    return at;
}
// FFX_SSSR_ValidateHit
float confidence_of(vec3 hit, vec2 uv, vec2 size) {
    if (any(lessThan(hit.xy, vec2(0.0))) || any(greaterThan(hit.xy, vec2(1.0)))) return 0.0;
    if (all(lessThan(abs(hit.xy - uv) * exp2(float(u_downscale)), @NEAREST_HIT@ / size))) return 0.0;
    float surface = load_depth(floor(floor(size * hit.xy) / 2.0), 1);
    if (surface <= 0.0) return 0.0;
    float apart = distance(view_at(hit.xy, ahead_of(surface)), view_at(hit.xy, ahead_of(hit.z)));
    vec2 rim = @BORDER@ * vec2(size.y / size.x, 1.0);
    vec2 border = smoothstep(vec2(0.0), rim, hit.xy)
                * (1.0 - smoothstep(1.0 - rim, vec2(1.0), hit.xy));
    float sure = 1.0 - smoothstep(@THICKNESS_START@ * u_thickness, u_thickness, apart);
    return pow(border.x * border.y, @BORDER_POWER@) * sure * sure;
}
// SampleGGXVNDF (Heitz 2018), as functions_pbr_lighting.fxh has it.
vec3 rough_normal(vec3 eye, float alpha, vec2 u) {
    vec3 v = normalize(vec3(alpha * eye.xy, eye.z));
    float flat_length = dot(v.xy, v.xy);
    vec3 t1 = flat_length > 0.0 ? vec3(-v.y, v.x, 0.0) * inversesqrt(flat_length)
                                : vec3(1.0, 0.0, 0.0);
    vec3 t2 = cross(v, t1);
    float r = sqrt(u.x);
    float p1 = r * cos(2.0 * PI * u.y);
    float p2 = r * sin(2.0 * PI * u.y);
    float s = 0.5 * (1.0 + v.z);
    p2 = (1.0 - s) * sqrt(1.0 - p1 * p1) + s * p2;
    vec3 n = p1 * t1 + p2 * t2 + sqrt(max(0.0, 1.0 - p1 * p1 - p2 * p2)) * v;
    return normalize(vec3(alpha * n.xy, max(0.0, n.z)));
}
vec3 mirrored(vec3 along, vec3 normal, float roughness, vec2 u) {
    float k = length(normal.yz);
    vec3 side = abs(normal.z) > 0.0 ? vec3(0.0, -normal.z, normal.y) / k
                                    : vec3(normal.y, -normal.x, 0.0) / length(normal.xy);
    mat3 frame = mat3(side, cross(normal, side), normal);
    vec3 eye = -along * frame;
    return frame * reflect(-eye, rough_normal(eye, roughness * roughness, u));
}
// The water at a texel that nothing hides, if it is smooth enough to mirror.
bool water_at(ivec2 texel, out vec4 water, out float depth) {
    if (texel != clamp(texel, ivec2(0), textureSize(u_mask, 0) - 1)) return false;
    depth = texelFetch(u_mask_depth, texel, 0).r;
    if (depth >= 1.0) return false;
    ivec2 full = min(texel << u_downscale, textureSize(u_depth, 0) - 1);
    if (texelFetch(u_depth, full, 0).r < depth) return false;   // something stands before it
    water = texelFetch(u_mask, texel, 0);
    return water.a < u_rough_limit;
}
// FFX_DNSR_Reflections_IsBaseRay
bool is_first(ivec2 texel) {
    if (u_rays == 1) return ((texel.x | texel.y) & 1) == 0;
    return u_rays != 2 || (texel.x & 1) == (texel.y & 1);
}
// SampleBlueNoiseRG: another direction for every texel and every picture.
vec2 chance(ivec2 texel) {
    uvec2 at = uvec2(texel) + uint(u_count) * uvec2(@NOISE_ACROSS@, @NOISE_DOWN@);
    return texelFetch(u_noise, ivec2(at % uvec2(textureSize(u_noise, 0))), 0).rg;
}
void main() {
    ivec2 texel = ivec2(gl_FragCoord.xy);
    vec2 size = vec2(textureSize(u_mask, 0));
    o_color = vec4(0.0);
    o_way = vec4(0.0);
    vec4 water;
    float depth;
    if (!water_at(texel, water, depth)) return;
    // A texel without a ray of its own gets what the one beside it finds: here it follows that ray itself.
    bool varies = u_varies == 1 && texelFetch(u_changes, texel, 0).r > 0.5;
    if (water.a > @MIRROR@ && !is_first(texel) && !varies) {
        texel = u_rays == 1 ? texel & ~1 : ivec2(texel.x ^ 1, texel.y);
        if (!water_at(texel, water, depth)) return;
    }
    vec2 uv = (vec2(texel) + 0.5) / size;
    float roughness = water.a;
    float ahead = distance_at(depth);
    vec3 at = view_at(uv, ahead);
    vec3 along = flat_camera() ? vec3(0.0, 0.0, -1.0) : normalize(at);
    vec3 normal = normalize(mat3(u_view) * normalize(water.xyz * 2.0 - 1.0));
    vec3 next = at + mirrored(along, normal, roughness, clamp(chance(texel), @NOISE_LOW@, @NOISE_HIGH@));
    vec4 clip = u_proj * vec4(next, 1.0);
    if (clip.w <= 0.0) return;
    vec3 origin = vec3(uv, near_first(ahead));
    vec3 direction = vec3(clip.xy / clip.w * 0.5 + 0.5, near_first(-next.z)) - origin;
    origin += @LIFT@ * direction;
    bool valid;
    vec3 hit = march(origin, direction, size, valid);
    o_way = vec4(min(distance(view_at(hit.xy, ahead_of(hit.z)), view_at(origin.xy, ahead_of(origin.z))), 65504.0));
    float sure = valid ? confidence_of(hit, uv, size) : 0.0;
    if (sure <= 0.0) return;
    vec3 found = transpose(mat3(u_view)) * (view_at(hit.xy, ahead_of(hit.z)) - u_view[3].xyz);
    vec4 shown = u_scene_way * vec4(found, 1.0);
    vec3 color = scene_color(textureLod(u_scene, shown.xy / shown.w * 0.5 + 0.5, 0.0)).rgb;
    if (any(isnan(color))) return;
    color *= min(1.0, @BRIGHTEST@ / max(length(color), 1e-6));
    o_color = vec4(color, sure * clamp((u_rough_limit - roughness) / @ROUGH_FADE@, 0.0, 1.0));
}
