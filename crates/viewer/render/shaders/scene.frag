
#version 330 core
#extension GL_ARB_sample_shading : enable
in vec2 v_uv;
in vec3 v_pos;
in vec3 v_world;
in vec3 v_apart;       // what the exploded view added: patterns laid out in the world leave it out
in vec3 v_normal;
in vec3 v_sky_middle;  // of the box on which the mirrored sky stands
uniform vec4 u_sky_box; // 1800 cEnvironmentBoundingBox: middle, half a side (0: none)
in vec3 v_view_dir;
in float v_wind_boost;      // FARM_FIELD_WIND colorBoost (plant_wind_1800)
in vec4 v_wind_tint;        // plant tint: .a > 0 applies cDiffuseColor * .rgb (plant_wind_1800)
in float v_color_leaf;      // C4b R: 117 trunk/leaf mask (model_base.fxh:135-143)
in float v_color_alpha;     // C4b A: 117 plant per-vertex AO / blend / ripple weight
in float v_wind_mirror;     // viewer -> game X sign (Anno1800MirrorX packages)
uniform sampler2D u_tex;
uniform sampler2D u_normal_map;
uniform sampler2D u_mr_map;
uniform sampler2D u_ao_map;
uniform sampler2D u_dye_map;
uniform sampler2D u_logo_map;
uniform int u_logo;          // cloth of Anno 1800: 1 LOGO_ATLAS_ENABLED, 2 with INVERSE_LOGO_COLORING
in vec2 v_logo;
uniform sampler2D u_glow_map;
uniform int u_has_night_glow;
uniform sampler2D u_night_glow_map;
uniform int u_night_glow_channel;   // cNightGlowMap channel (one of R, G, B)
uniform vec3 u_window_color; // glowColors (1800), BASE_GLOW_COLOR (117)
uniform float u_night_glow_brightness; // cNightGlowBrightness
uniform float u_day_ratio;          // cDayNight.x: 1 day, 0 night
uniform int u_dye_channels;     // MULTI_DYE_CHANNEL_COUNT (1 or 2)
#ifdef GROUND
uniform int u_has_splat;
uniform sampler2D u_splat_map;
uniform sampler2D u_splat_r;
uniform sampler2D u_splat_g;
uniform sampler2D u_splat_b;
uniform sampler2D u_splat_a;
uniform sampler2D u_splat_n_r;  // SPLAT layer normal maps: XY + gloss alpha
uniform sampler2D u_splat_n_g;
uniform sampler2D u_splat_n_b;
uniform sampler2D u_splat_n_a;
uniform vec4 u_splat_normal_enabled; // 1 for each channel with a normal map
uniform int u_splat_mix_normal;      // cSplatMixNormal
uniform vec4 u_splat_enabled;   // 1 for each mask channel with a layer
uniform vec4 u_splat_tiling;    // cSplatTiling per channel
uniform int u_splat_world;      // cSplatWorldTiling: tile in world XZ, not UV
uniform int u_splat_mix;        // cSplatMixAlbedo: diffuse is a grey tint
#else
const int u_has_splat = 0;
#endif
uniform int u_debug_albedo;     // ANNO_VIEWER_DEBUG: 1 splat-albedo, 2 fade-alpha (measurement)
uniform int u_has_alpha_fade;   // ALPHA_TEXTURE_ENABLED: 1 smoothstep, 2 height-based
uniform int u_lays_ground;      // a picture on the ground leaves the depth of the ground (versions::DEPTH_END)
uniform sampler2D u_alpha_fade; // cAlphaTex (green channel)
uniform sampler2D u_height_fade; // cHeightMap (red channel)
uniform vec2 u_fade_range;      // cHeightmapLowestPoint, cHeightmapHighestPoint
uniform int u_has_parallax;     // HEIGHT_MAP_ENABLED + PARALLAX_MAPPING_ENABLED
uniform float u_parallax_scale; // cParallaxScale
uniform vec4 u_parallax_samples; // fewest, most view samples; the same for the sun
uniform vec2 u_parallax_fade;   // maxParallaxDistance, fade distance (parallax_rules)
uniform int u_normal_flip;      // 0 toward the camera, 1 as authored, 2 back faces turned
uniform int u_parallax_wrap;    // 117 samples heights wrapped, 1800 clamped
uniform vec4 u_uv_normal;       // row-major 2x2, ApplyUVTransformToNormalTS
uniform int u_uv_direction_on;  // decal_pbr.fx
// decal_pbr.fx, both fades at the border of a decal: 1 alpha based, 2 evenly, 3 by the height map.
uniform int u_edge;
uniform vec3 u_edge_numbers;    // 1: border, fade; 2 and 3: fade, threshold, falloff
uniform vec3 u_edge_stands;     // half width and depth, 1 across the grid
uniform vec4 u_edge_rows;       // back from the turned places to those of the square
uniform vec2 u_edge_shift;
// GetWorldSpaceTilingTexCoord: 1 along the grid, 2 along its diagonals; units of a picture; 1: a decal.
uniform ivec2 u_world_tiled;   // 1 along the grid, 2 across it; 1 for a decal
uniform float u_world_scale;
uniform vec2 u_sun_spot;        // ComputeSunLitSpot: how bright, and its power
uniform float u_decal_aspect;   // decal_pbr.fx input.Aspect, width / depth
uniform vec4 u_uv_direction;    // row-major 2x2, ApplyUVTransformToDirectionTS
uniform int u_parallax_self_shadow; // SELF_SHADOWING_ENABLED
uniform int u_material_blend;        // 117 MATERIAL_BLEND_ENABLED
uniform int u_material_blend_normal; // 117 MATERIAL_BLEND_NORMAL_MAP_ENABLED
uniform float u_material_blend_modifier; // cMaterialBlendModifier
uniform int u_material_blend_height; // HEIGHT_MAP_ENABLED height blend
uniform sampler2D u_second_diffuse;  // c2ndModelDiffTex
uniform sampler2D u_second_normal;   // c2ndModelNormalTex
uniform int u_ripple_on;             // 1 WIND_RIPPLES_ENABLED, 2 cloth RIPPLES_ENABLED
uniform sampler2D u_wind_ripple;     // cWindRippleTex
uniform float u_ripple_tiling;       // cWindRippleTiling
uniform float u_ripple_speed;        // cWindRippleSpeed
uniform float u_ripple_normal_intensity; // cWindRippleNormalIntensity
uniform vec2 u_ripple_scroll;        // cloth: the two factors of cRippleSpeed
in vec2 v_wind_centre;               // cloth: its place, x and z in game space
uniform int u_ripple_vertex_color;   // 117 VERTEX_COLOR_WIND_RIPPLES_ENABLED
uniform float u_wind_time;           // cTimer.x
uniform vec3 u_wind;                 // cCurrWindDirection.xy, cCurrWindStrength
uniform vec2 u_wind_way;             // cAccumulatedWind
uniform int u_has_glow;
// One glow for all of it, and the gloss in the red of the picture in u_normal_map: looks.rs.
uniform float u_plain_glow;
uniform int u_gloss_in_red;
uniform vec4 u_factor;
uniform int u_mode;          // 0 opaque, 1 alpha mask, 2 blend

uniform vec2 u_dither;       // DitheredClip's pattern (functions.fxh)
uniform vec4 u_cloth_tears;  // of the material: torn_cloth.rs; zeros: no cloth
uniform int u_bends_light;      // such a decal, 1: is multiplied with what lies below (Renderer::draw_run), 2: gives its normal
uniform vec2 u_leaves_below;  // a decal of Anno 117: 1 keeps the normal, 1 keeps the colour of what lies below
uniform int u_has_holes;     // Anno 117: what is only partly seen gets holes; 2: cloth
uniform int u_half_there;     // Anno 1800 mixes what is half there: 1 the solid leave it out, 2 only that
uniform float u_half_gone;    // how much of this part is not there, where it is mixed
uniform float u_object_gone; // how much of the whole object is not there: Anno 117, from far away
uniform vec2 u_thin;         // how much of a steady object is not seen: mixed, by holes
uniform int u_cutout_on;        // the ground that belongs into the hole with that number (cutouts.rs); 0: other ground
uniform sampler2D u_cutout_mask;    // how much of each hole is open, by its number
bool in_open_hole() {
    if (u_cutout_on == 0) return false;
    // model_cutout.fx: what fades marks the ground in the pattern of DitheredClip.
    float open = texelFetch(u_cutout_mask, ivec2(u_cutout_on, 0), 0).r;
    return open > 0.0 && open >= fract(dot(gl_FragCoord.xy, u_dither));
}

uniform float u_alpha_cutoff;
uniform int u_pick;
uniform vec3 u_pick_color;
uniform vec3 u_light;
uniform vec3 u_sun_dir;
uniform vec3 u_sun_col;
uniform int u_game_light;     // 0 studio world, 1 Anno 117 ambient, 2 Anno 1800 ambient
uniform vec3 u_spec_col;      // game sun radiance for highlights
uniform vec3 u_scatter_sun;   // 1800 cScatteringSunColor (water sun highlight)
uniform vec3 u_water_sun;     // GetWaterSunDirectionWS
uniform float u_sun_ao;       // <SunAO>: how much material AO shades the sun
uniform float u_spec_occ;     // <SpecOcclusionIntensity>
uniform float u_ao_intensity; // <AOIntensity>
uniform sampler2D u_ssao;     // ambient_ssao.fx result, one texel a pixel
uniform int u_has_ssao;       // 0: no such picture, or an effect that skips it
uniform sampler2D u_sss;      // 117 screen_space_shadows.fx result (cSSSTex)
uniform float u_sss_factor;   // cSSSFactor; 0: no such picture, or an effect that skips it

uniform sampler3D u_probe;
uniform int u_probe_use;        // 1 darkening, 2 of reflections, 4 bounced light,
                                // 8 by the corner's normal (BRDF_ENABLE_PER_VERTEX_LIGHTING)
uniform vec4 u_probe_place;     // x and z of the first cell's corner, 1 / cells along both
uniform vec4 u_probe_look;      // cCamLookAt.xz, cProbeFading
uniform vec4 u_probe_ranges;    // OCCLUSION_SH_RANGE, the same as IRRADIANCE_SH_RANGE
uniform vec4 u_probe_dark;      // cLSAOFactor, cLSAOMaximum, dirBoost, PROBE_SAMPLE_OFFSET
uniform vec4 u_probe_bounce;    // cGIFactor, its shadow's radius, layers, lowest height
uniform vec3 u_probe_random;    // RandomFromPos's two numbers, GI_SHADOW_SAMPLES
const vec3 PROBE_MIRROR = vec3(-1.0, 1.0, 1.0);     // the package root mirrors X

// Place in the volume: cells across as 0..1, and height in layers.
vec3 probe_at(vec3 p, vec3 n) {
    vec3 place = (p + n * u_probe_dark.w) * PROBE_MIRROR;
    return vec3((place.xz - u_probe_place.xy) * u_probe_place.zw,
                max(place.y - u_probe_bounce.w, 0.0));
}
vec4 probe_row(int part, vec2 across, float height) {
    float rows = u_probe_bounce.z + 2.0;
    return textureLod(u_probe, vec3(across, (float(part) * rows + 1.0 + height)
                      / float(textureSize(u_probe, 0).z)), 0.0) * u_probe_ranges;
}
vec4 probe_wrapped(int part, vec3 at) {
    return probe_row(part, at.xy, mod(at.z, u_probe_bounce.z));
}
// cLSAOSampler: black below the lowest and above the highest layer.
vec4 probe_bordered(vec3 at) {
    float top = u_probe_bounce.z;
    return probe_row(0, at.xy, clamp(at.z, 0.5, top - 0.5))
         * clamp(min(at.z + 0.5, top + 0.5 - at.z), 0.0, 1.0);
}
float probe_fade(vec3 p) {
    float away = length(p.xz * PROBE_MIRROR.xz - u_probe_look.xy);
    return clamp((u_probe_look.z - away) / u_probe_look.w, 0.0, 1.0);
}
float combined_occlusion(float a, float b) { return mix(min(a, b), a * b, 0.5); }
float probe_darkening(vec3 p, vec3 n) {
    if ((u_probe_use & 1) == 0) return 1.0;
    vec4 sh = probe_bordered(probe_at(p, n));
    sh.yzw *= 1.0 / sqrt(3.0);
    vec4 basis = vec4(1.0 / sqrt(3.0), n * PROBE_MIRROR);
    float amount = dot(basis, sh) * (1.0 / basis.x) * u_probe_dark.x;
    return clamp(1.0 - min(amount, u_probe_dark.y) * probe_fade(p), 0.0, 1.0);
}
float probe_reflections(vec3 p, vec3 n, vec3 to_eye) {
    if ((u_probe_use & 2) == 0) return 1.0;
    vec4 sh = probe_wrapped(0, probe_at(p, n));
    sh.yzw *= u_probe_dark.z;
    vec3 r = reflect(-to_eye, n) * PROBE_MIRROR;
    return clamp(1.0 - dot(vec4(1.0 / sqrt(3.0), r), sh), 0.0, 1.0);
}

// functions_lighting_base.fxh SampleAmbientOcclusion / CombineOcclusionFactors, both games.
float game_occlusion(float material_ao, float large) {
    float ssao = u_has_ssao == 1
        ? clamp(texelFetch(u_ssao, ivec2(gl_FragCoord.xy), 0).r, 0.0, 1.0) : 1.0;
    float both = combined_occlusion(material_ao, ssao);
    return mix(1.0, combined_occlusion(both, large), u_ao_intensity);
}
uniform vec3 u_env[3];        // sky radiance along R: c0 + c1 y + c2 (3y^2 - 1)
uniform samplerCube u_env_diffuse;
uniform samplerCube u_env_specular;
uniform vec3 u_sky_turn;      // cosine, sine, and which way x goes in the pictures of the sky
uniform sampler2D u_brdf_map;
uniform int u_env_has_cubes;
uniform int u_has_brdf_lut;
uniform float u_env_max_lod;
uniform vec3 u_lgt_ambient;   // 1800 cLgtAmbient (scales F0 of reflections)
uniform vec3 u_sh[9];

layout(std140) uniform LampData { vec4 u_lamp[4096]; };    // position, reach; colour, falloff;
                                                           // direction, Phi (cos outer); Delta,
                                                           // corner and size of its shadow map
layout(std140) uniform LampCells { uvec4 u_lamp_cell[4096]; };   // first listed lamp << 16 | count
layout(std140) uniform LampLists { uvec4 u_lamp_list[4096]; };   // two lamps in each uint
uniform int u_lamp_loose;            // lamps tested everywhere; they come first
uniform vec3 u_lamp_low;             // the grid's low corner
uniform vec3 u_lamp_cells_per_metre;
uniform vec3 u_lamp_cells;           // cells along each axis; 0: no lamps

// First listed lamp and number of lamps of the cell around *p*.
ivec2 lamp_cell(vec3 p) {
    if (u_lamp_cells.x < 1.0) return ivec2(0);
    ivec3 size = ivec3(u_lamp_cells);
    ivec3 at = clamp(ivec3(floor((p - u_lamp_low) * u_lamp_cells_per_metre)), ivec3(0), size - 1);
    int cell = at.x + size.x * (at.y + size.y * at.z);
    uint listed = u_lamp_cell[cell >> 2][cell & 3];
    return ivec2(int(listed >> 16), int(listed & 0xffffu));
}

int listed_lamp(int index) {
    uint pair = u_lamp_list[index >> 3][(index >> 1) & 3];
    return int((index & 1) == 0 ? pair & 0xffffu : pair >> 16);
}
uniform int u_anno_mode;       // 0 = Anno 1800/2070 range falloff, 1 = Anno 117 inverse square
uniform float u_flat;        // >= 0 draws a flat colour (wireframe / selection / overlays)
uniform vec3 u_flat_color;
uniform vec4 u_slice;           // gl_slice
uniform float u_slice_edge;     // only this many pixels beside the cut are drawn
uniform mat4 u_view;
uniform int u_has_normal;
uniform int u_normal_alpha_gloss;
uniform int u_has_mr;
uniform int u_mr_packed;
uniform int u_has_ao;
uniform float u_metallic;
uniform float u_gloss;
uniform float u_gloss_factor;
uniform float u_geo_gloss_power;     // GetMaxGeometryGloss's exponent
// Shader anti-aliasing: several normals in a pixel, so that small highlights do not flicker.
uniform int u_shine;                 // 1: the effect defines ENABLE_SHADER_AA
uniform int u_shine_count;           // SHADER_AA_SAMPLES
uniform vec2 u_shine_places[16];     // shaderAAOffsets: pixels to the right and down
uniform float u_shine_power;         // ResolveShaderAANormal's exponent
uniform int u_env_reflection;     // 0: the effect defines BRDF_DISABLE_ENVMAP_REFLECTION
uniform float u_zero_gloss_fade;   // BRDF_DISABLE_SPEC_ON_ZERO_GLOSS LinearStep width, 0 = off
// Highlight scale of the material being drawn (BRDF_DISABLE_SPEC_ON_ZERO_GLOSS).
float g_spec_scale = 1.0;
uniform float u_ao_strength;
uniform int u_cam_dep_alpha;       // 117 ENABLE_CAM_DEPEND_ALPHA (hide thin triangles)
uniform vec2 u_edge_alpha;         // 1800 prop_plant.fx: smallest alpha * edge, its power
// 1800 props with edge smoothing: cAlphaRef, gain (0: none), and the limits where a pixel has one
// sample: in a depth pass, and in a picture without smooth edges.
uniform vec4 u_soft_alpha;
uniform int u_plant_vertex_ao;     // 117 PLANT_VERTEX_AO_ENABLED (C4b alpha AO)
uniform float u_plant_ao_intensity;  // cPlantAOIntensity
uniform float u_plant_ao_on_albedo;  // cPlantAoOnAlbedo
uniform mat4 u_proj;
@SURFACE_NUMBERS@
uniform vec3 u_emissive;
uniform float u_glow_brightness; // cGlowBrightness (game ambient file; 1.0 in studio)
uniform float u_glass_reflectivity; // model_glass.fx cGlassReflectivity (F0)
uniform vec3 u_dye;          // player colour a DYE_MASK material blends its albedo toward
uniform vec3 u_dye2;         // MULTI_DYE: palette colour of the second channel (row 1)
uniform vec3 u_object_color = vec3(1.0);     // Anno 117: of a building held where it may not stand (planned.rs)
uniform vec3 u_shade;        // steady ObjectColor of a dyed material; u_factor has it elsewhere
uniform int u_has_dye;       // 1 owner dye (mask R), 2 multi-dye palette (mask R, G, B)
uniform mat4 u_light_vp;
uniform sampler2DShadow u_shadow_map;  // compared and filtered by the hardware
uniform float u_shadow_radius;
uniform int u_shadow_samples;
uniform float u_shadow_bias;        // functions_shadow.fxh zBias of this map
uniform vec2 u_shadow_poisson[16];  // cShadowSampleOffsets
uniform int u_shadow_poisson_count; // 0: studio, the golden-angle disc

// functions_shadow.fxh GetCascadedShadowTexCoord.
uniform int u_sun_parts;            // cUsedShadowPartitions; 0: the single box of u_light_vp
uniform mat4 u_sun_view;            // cMtxLightView (looks along -z)
uniform vec4 u_sun_ahead;           // a point's distance ahead of the camera
layout(std140) uniform SunFound {   // worked out on the card (sun_fit.frag)
    vec4 u_sun_place[4];            // a part's left, top, and one over its size
    vec4 u_sun_range[4];            // depth range, zBias, where the part ends
    mat4 u_sun_into[4];             // the way of the world into a part of the map
};
uniform vec4 u_sun_piece[4];       // cShadowPartitionDivision
uniform float u_sun_overlap;        // SHADOW_CASCADE_OVERLAP_FACTOR
uniform int u_sun_mixed;            // from this part on, no mix with the one before
uniform uvec4 u_sun_noise[64];     // cBlueNoiseTex, four texels in a number
uniform ivec3 u_sun_noise_size;     // its width and height, and the picture's height
float sun_noise() {
    ivec2 at = ivec2(int(gl_FragCoord.x), u_sun_noise_size.z - 1 - int(gl_FragCoord.y));
    at %= u_sun_noise_size.xy;
    int texel = at.y * u_sun_noise_size.x + at.x;
    return float((u_sun_noise[texel >> 4][(texel >> 2) & 3] >> uint((texel & 3) * 8)) & 255u)
         / 255.0;
}
// False: beyond the last part, where the sun always shines.
bool sun_part(vec3 world, out vec3 at) {
    float ahead = dot(u_sun_ahead, vec4(world, 1.0));
    int part = 4;
    for (int j = 4 - 1; j >= 0; --j) {
        if (ahead < u_sun_range[j].w) part = j;
    }
    if (part > 0 && part < u_sun_mixed) {   // where two parts overlap, pixels take one or the other
        float start = u_sun_range[part - 1].w, end = start * u_sun_overlap;
        if (ahead < end && clamp((ahead - start) / (end - start), 0.0, 1.0) < sun_noise()) --part;
    }
    at = vec3(0.0);
    if (part >= u_sun_parts) return false;
    vec3 light = (u_sun_view * vec4(world, 1.0)).xyz;
    vec4 place = u_sun_place[part], piece = u_sun_piece[part], range = u_sun_range[part];
    at.x = (light.x - place.x) * place.z;
    at.y = (place.y - light.y) * place.w;   // the map's first row is the top one
    at.xy = at.xy * piece.zw + piece.xy;
    at.z = clamp((-light.z - range.x) / (range.y - range.x), 0.0, 1.0) - range.z;
    return true;
}

uniform int u_kind;          // engine shader family: 0 model, 1 water, 2 glass, 3 decal
uniform float u_time;        // seconds, for water ripples
uniform float u_color_detail;  // gradient factor of the colour texture (texture_detail_117)
uniform int u_face_orient;   // 1: Blender face-orientation view (blue front, red back); 2: u_verdict as a colour
uniform int u_verdict;       // of this material (renderer.rs Verdict): 0 none, 1 it fits, 2 too little, 3 too much
uniform int u_linear_out;    // 1: write scene-linear light for the HDR composite (gl_hdr)
// model_water.fx (u_kind 1): the material's own settings and textures.
uniform int u_has_wall_mirror;       // Anno 117: what polished walls mirror (mirror.rs walls)
uniform sampler2D u_wall_mirror;
#ifdef WATER

uniform vec4 u_waves[4];           // Wave: x, z, gone, strong
uniform int u_wave_count;
uniform float u_wave_size;              // the model's diagonal

uniform float u_wave_side;              // -1: the model is mirrored, the waves are not
vec2 water_rings(vec2 place) {
    vec2 leans = vec2(0.0);
    for (int number = 0; number < u_wave_count; number++) {
        vec4 wave = u_waves[number];
        vec2 away = place - wave.xy;
        float far = length(away);
        if (far <= 1e-6) continue;
        float behind = (0.16 * u_wave_size * wave.z - far) / (0.022 * u_wave_size);
        leans += away / far * wave.w / 16.0 * 0.35 * sin(6.2832 * behind)
            * exp(-0.5 * (behind - 1.0) * (behind - 1.0)) * min(1.0, wave.z / 0.15)
            * max(0.0, 1.0 - wave.z / 3.2);
    }
    return leans;
}

uniform int u_water_flow;            // FLOW_MAP_ENABLED with cWaterFlowTex loaded
uniform sampler2D u_water_flow_map;  // cWaterFlowTex: RG flow, B normal intensity
uniform int u_water_foam_map;        // the engine foam map (foam01.psd) loaded
uniform sampler2D u_water_foam_tex;
uniform int u_water_has_depth;       // u_water_depth holds the opaque scene's depth
uniform sampler2D u_water_depth;
uniform mat4 u_inv_view_proj;
uniform float u_water_tex_scale;     // cWaterTexScale
uniform float u_water_flow_speed;    // cFlowSpeed
uniform float u_water_normal_intensity;  // cFlowNormalIntensity
uniform float u_water_depth_amount;  // cWaterDepth (1800)
uniform int u_water_117;             // the material is Anno 117's
uniform float u_water_absorption;    // cAbsorption (117)
uniform float u_water_scattering;    // cScattering (117)
uniform float u_water_wave_height;   // the up part of a small wave's normal
uniform float u_water_depth_fade;    // cWaterDepthFade
uniform float u_water_reflectivity;  // cBaseReflectivity
uniform float u_water_foam;          // cWaterFoam
uniform float u_water_gloss_factor;  // cGlossinessFactor
uniform int u_water_noise_map;       // cNoiseTex2 (noise01) loaded
uniform sampler2D u_water_noise_tex;
uniform int u_water_small_waves;     // USE_SMALL_WAVE_TEXTURE with the wave volume loaded
uniform sampler2DArray u_water_waves; // slopes in x and z: 1800 cSmallWaveGradientMap,
                                      // 117 cWaveGradients' highest slice
uniform vec3 u_water_caustic;        // 117: tiles a world unit (0: no caustics), sample step, IOR ratio
uniform vec4 u_water_caustic_curve;  // 117 model_water.fx:184: base, share, top, power
uniform float u_water_small_scale;   // cSmallWaveTexScale
uniform float u_water_distortion;    // cWaterDistortion
uniform int u_water_has_scene;       // the scene behind the water is copied
// cColorBufferCopy. It shares the second diffuse map's place:
// MATERIAL_BLEND_ENABLED is not a water setting.
#define u_water_scene u_second_diffuse
uniform int u_water_mask;            // 1: store what the reflection passes need
uniform float u_water_says_rough;    // 117: how much of its roughness it stores (psModelWaterSSR)
uniform int u_water_has_mirror;      // u_water_mirror holds what the water mirrors
uniform vec4 u_water_mirror_use;     // 1800 (water_reflections_1800.Reflections.use)
uniform sampler2D u_water_mirror;
uniform int u_water_diffuse;         // DIFFUSE_ENABLED with cModelDiffTex loaded
uniform int u_water_alpha_is_water;  // 117 cAlphaBlendsOpaque = 0
uniform float u_water_opaque_alpha;  // 117 cOpaqueAlpha
uniform vec4 u_water_flipbook;       // columns (0: none), rows, frames, seconds a frame
uniform vec2 u_water_flipbook_tiling;
uniform int u_water_detail;          // 1800 DETAIL_MAP_ENABLED with both maps loaded
// Water has no dye mask and no second normal map (117 blends no water).
#define u_water_detail_map u_second_normal
#define u_water_detail_normal u_dye_map
#endif
layout(location = 0) out vec4 frag;
layout(location = 1) out vec4 water_mark;  // red 1, alpha 1 on water (Target::marked)

#ifdef FILM
// model_frame_cycle.fx of both games.
uniform float u_film_seconds;
uniform vec4 u_film;            // columns, rows, frames, seconds a frame
uniform vec4 u_film_place;      // tiling, then how far it moves in a second
uniform vec2 u_film_change;     // 1800: FRAME_BLEND_MODE and the part of a frame that it takes; 117: -1
uniform vec4 u_film_use;        // alpha limit, 1: mixed by its alpha, 1: has colours of its own, strength of its glow
// A film has no second pictures of a material.
#define u_film_colors u_second_diffuse
#define u_film_shine u_second_normal

vec4 film_dot(vec2 at, vec2 dx, vec2 dy) {
    vec4 own = textureGrad(u_tex, at, dx, dy);
    return vec4(pow(max(own.rgb, vec3(0.0)), vec3(SURFACE_STORED)), own.a);
}
// cLinearClampSampler: the first and the last colour do not run into each other.
vec4 film_ramp(sampler2D ramp, float at) {
    float edge = 0.5 / float(textureSize(ramp, 0).x);
    vec4 own = texture(ramp, vec2(clamp(at, edge, 1.0 - edge), 0.5));
    return vec4(pow(max(own.rgb, vec3(0.0)), vec3(SURFACE_STORED)), own.a);
}
// Its linear colour, and in *glow* what shines.
vec4 film_seen(vec2 place, out vec3 glow) {
    glow = vec3(0.0);
    vec2 uv = place + u_film_place.zw * u_film_seconds;
    float time = u_film_seconds / max(0.0001, u_film.w);
    float frame = mod(floor(time), u_film.z);
    float t = fract(time);
    vec4 seen;
    if (u_film_change.x < 0.0) {
        uv *= u_film_place.xy;
        vec2 dx = dFdx(uv / u_film.xy) * u_color_detail, dy = dFdy(uv / u_film.xy) * u_color_detail;
        float next = frame + 1.0 >= u_film.z ? 0.0 : frame + 1.0;
        vec2 rows = floor(vec2(frame, next) / u_film.x);
        vec2 columns = vec2(frame, next) - rows * u_film.x;
        seen = mix(film_dot((fract(uv) + vec2(columns.x, rows.x)) / u_film.xy, dx, dy),
                   film_dot((fract(uv) + vec2(columns.y, rows.y)) / u_film.xy, dx, dy), t);
        float key = seen.r;
        if (u_film_use.w > 0.0) {
            vec4 shine = film_ramp(u_film_shine, key);
            glow = shine.rgb * shine.a * clamp((shine.a - 0.05) / 0.95, 0.0, 1.0) * u_film_use.w;
        }
        if (u_film_use.z > 0.0) seen = film_ramp(u_film_colors, key);
    } else {
        t = clamp(t - (1.0 - u_film_change.y), 0.0, 1.0) / u_film_change.y;
        vec2 next = uv;
        float share = t;
        if (u_film_change.x < 0.5) {
            next = mix(vec2(0.5), uv, t);
        } else if (u_film_change.x < 1.5) {
            share = clamp(mix(0.5, 2.0 * t - uv.x, 16.0), 0.0, 1.0);
            next.x += clamp(0.7 - t, 0.0, 1.0);
        } else if (u_film_change.x < 2.5) {
            share = clamp(mix(0.5, 2.0 * t - max(uv.x, uv.y), 16.0), 0.0, 1.0);
            next = mix(vec2(1.0), uv, 1.0 - pow(1.0 - t, 3.0));
        }
        vec2 wide = vec2(u_film.x, 1.0);
        vec2 dx = dFdx(uv / wide), dy = dFdy(uv / wide);
        seen = mix(film_dot((uv + vec2(frame, 0.0)) / wide, dx, dy),
                   film_dot((next + vec2(frame + 1.0, 0.0)) / wide, dx, dy), share);
    }
    return seen;
}
#endif

#ifdef WATER
@WATER_NUMBERS@
// functions_flipbook.fxh CalculateFlipbookUV: where *frame*'s picture lies.
vec2 flipbook_uv(vec2 at, float frame) {
    float row = floor(frame / u_water_flipbook.x);
    return (fract(at) + vec2(frame - row * u_water_flipbook.x, row)) / u_water_flipbook.xy;
}
// GetWaterRefraction (both games): the scene behind the water, looked up where
// the bent view ray meets it. Alpha is how far the scene covers that place.
vec4 water_behind(vec3 normal, vec3 to_camera, float mask, float depth_fade, out vec2 there) {
    vec2 size = vec2(textureSize(u_water_depth, 0));
    vec2 here = gl_FragCoord.xy / size;
    float flatten_by = (1.0 - u_water_distortion) * (1.0 - u_water_distortion);
    vec3 bent = refract(-to_camera, normalize(vec3(normal.x, normal.y * flatten_by, normal.z)), WATER_BENDS);
    vec4 clip = u_proj * u_view * vec4(v_world + bent * mask * WATER_BENT * depth_fade, 1.0);
    there = clip.xy / clip.w * 0.5 + 0.5;
    float covered = 0.0;
    for (int x = -1; x <= 1; ++x)
        for (int y = -1; y <= 1; ++y)
            if ((x != 0 || y != 0)
                && texture(u_water_depth, there + vec2(x, y) * WATER_BESIDE / size).r > gl_FragCoord.z)
                covered += 1.0;
    there = mix(here, there, covered / WATER_BESIDES);
    return texture(u_water_scene, 1.0 - abs(1.0 - mod(there, 2.0)));   // cLinearMirrorSampler
}

// What the water mirrors of the scene, and how surely (gl_water_reflections).
vec4 water_mirror(vec3 normal, vec3 surface) {
    if (u_water_has_mirror == 0) return vec4(0.0);
    vec2 size = vec2(textureSize(u_water_depth, 0));
    if (u_water_117 == 1) return texture(u_water_mirror, gl_FragCoord.xy / size);
    // functions_ssr.fxh GetScreenSpaceReflection: four texels of the smaller
    // picture, shifted by the ripples. In game space X is mirrored and the
    // screen runs down; the shares are the game's own, made for half size.
    ivec2 last = textureSize(u_water_mirror, 0) - 1;
    vec2 pixel = vec2(gl_FragCoord.x, size.y - gl_FragCoord.y)
               + vec2(-normal.x, normal.z) * u_water_mirror_use.x;
    ivec2 before = ivec2(floor(pixel)) - 1;
    ivec2 first = ivec2(vec2(before) * u_water_mirror_use.w);
    vec2 share = vec2(before & 1) * 0.5 + 0.5;
    vec4 sum = vec4(0.0);
    float weights = 0.0;
    for (int i = 0; i < 4; ++i) {
        ivec2 step_to = ivec2(i & 1, i >> 1);
        ivec2 at = first + step_to;
        if (at != clamp(at, ivec2(0), last)) continue;
        vec4 kept = texelFetch(u_water_mirror, ivec2(at.x, last.y - at.y), 0);
        if (kept.a < 0.0) continue;                 // no water there
        vec2 near_by = mix(1.0 - share, share, vec2(step_to));
        float weight = near_by.x * near_by.y + u_water_mirror_use.z;
        sum += kept * weight;
        weights += weight;
    }
    if (weights <= 0.0) return vec4(0.0);
    sum /= weights;
    sum.a *= pow(clamp(dot(surface, normal), 0.0, 1.0), u_water_mirror_use.y);
    return sum;
}

#endif
float linear_step(float lo, float hi, float x) {
    return clamp((x - lo) / max(hi - lo, 1e-5), 0.0, 1.0);
}

// 1800 functions.fxh IntersectCubeMap: where *ray* leaves a box around the
// eye point, seen from the box's *middle* (both relative to that point).
vec3 ray_in_box(vec3 ray, vec3 middle, float half_size) {
    vec3 far = max((middle - half_size) / ray, (middle + half_size) / ray);
    return ray * min(min(far.x, far.y), far.z) - middle;
}

#ifdef WATER
// 117 model_water.fx:143-185 CalculateModelWaterCausticIntensity, in the game's
// world. Bright where the bent light of nine neighbours falls close together.
vec3 water_bent_light(vec2 at, float tiles, vec3 sun) {
    vec2 slope = textureLod(u_water_waves, vec3(at * tiles, 0.0), 0.0).rg;          // :153, :172
    vec3 normal = normalize(vec3(slope.x, 1.0, slope.y));                           // :155, :175
    return normalize(refract(-sun, normal, u_water_caustic.z));                     // :156, :176
}
float water_caustic(vec3 water, vec3 ground, vec3 sun) {
    float depth = abs(water.y - ground.y);                                          // :145
    vec3 lit = water + (water.y - ground.y) / sun.y * sun;                          // :148
    float tiles = u_water_caustic.x * u_water_small_scale;                          // :152
    float apart = u_water_caustic.y / u_water_small_scale;                          // :159
    vec3 bent = water_bent_light(lit.xz, tiles, sun);
    vec3 centre = lit + depth / bent.y * bent;                                      // :157
    float sum = 0.0;
    for (int i = -1; i <= 1; ++i) {
        for (int j = -1; j <= 1; ++j) {
            vec3 beside = lit + apart * vec3(float(i), 0.0, float(j));              // :170
            bent = water_bent_light(beside.xz, tiles, sun);
            sum += distance(centre, beside + depth / bent.y * bent) / length(vec3(apart)); // :177-179
        }
    }
    return u_water_caustic_curve.x + u_water_caustic_curve.y                        // :184
         * pow(u_water_caustic_curve.z - min(sum / 9.0, 1.0), u_water_caustic_curve.w);
}

#endif
const float M_PI = 3.14159265359;

// 2nd-order Spherical Harmonics irradiance from active Blender 5.3 Studio World (Y-up)
vec3 world_irradiance(vec3 n) {
    return u_sh[0]
         + u_sh[1] * n.y
         + u_sh[2] * n.z
         + u_sh[3] * n.x
         + u_sh[4] * (n.x * n.z)
         + u_sh[5] * (n.y * n.z)
         + u_sh[6] * (3.0 * n.y * n.y - 1.0)
         + u_sh[7] * (n.x * n.y)
         + u_sh[8] * (n.x * n.x - n.z * n.z);
}

vec3 in_sky(vec3 way) {  // MUL(way, cMtxEnvironmentRotation); Anno 117: as it is
    float x = way.x * u_sky_turn.z;
    return vec3(x * u_sky_turn.x - way.z * u_sky_turn.y, way.y,
                x * u_sky_turn.y + way.z * u_sky_turn.x);
}

// The game's sky radiance along a direction (its sky cube / atmosphere,
// game_lighting env_from_hemisphere).
vec3 game_env(vec3 r) {
    return max(u_env[0] + u_env[1] * r.y + u_env[2] * (3.0 * r.y * r.y - 1.0), vec3(0.0));
}

// functions_pbr_lighting.fxh D_GGX / Vis_Schlick / Fresnel_Schlick_Spherical
// (identical in Anno 1800 and Anno 117).
float engine_d_ggx(float ndh, float roughness) {
    roughness = max(SURFACE_ROUGH_LEAST, roughness);
    float alpha = roughness * roughness;
    float tmp = alpha / max(SURFACE_SPREAD_LEAST, ndh * ndh * (alpha * alpha - 1.0) + 1.0);
    return tmp * tmp * (1.0 / M_PI);
}

float engine_g1(float ndw, float k) {
    return 1.0 / (ndw * (1.0 - k) + k);
}

float engine_vis_schlick(float ndl, float ndv, float roughness) {
    float k = roughness + 1.0;
    k = k * k;
    k /= SURFACE_HIDDEN_PART;
    return engine_g1(ndl, k) * engine_g1(ndv, k);
}

vec3 engine_fresnel_schlick_spherical(float cos_t, vec3 f0) {
    float sphg = pow(2.0, (-SURFACE_EDGE_ONE * cos_t - SURFACE_EDGE_TWO) * cos_t);
    return f0 + (vec3(1.0) - f0) * sphg;
}

// functions_light.fxh: 1800 GetLightRangeIntensity, 117 GetPointLightAttenuation.
float engine_light_attenuation(float range, float falloff, float dist) {
    if (u_anno_mode == 1) {
        float radius = max(SURFACE_LAMP_LEAST, SURFACE_LAMP_PART * range);
        float r2 = radius * radius;
        float d2 = dist * dist;
        float intensity = 2.0 / (r2 + d2 + dist * sqrt(d2 + r2));
        float to_zero = clamp(1.0 - (dist / range) * (dist / range), 0.0, 1.0);
        return intensity * to_zero;
    }
    float intensity = (range - dist) / max(range, 1e-6);
    return pow(abs(intensity), falloff);
}

// functions_pbr_lighting.fxh GetAnalyticalLighting:
// 1800 (line 292): diffuse = PI x diffuseColor x radiance x max(0.0001, N.L)
//   x ambientOcclusion; specular = (F x radiance) x (PI/4) D Vis N.L.
// 117 (functions_lighting_base.fxh GetAnalyticalDiffuse /
//   GetAnalyticalSpecularGGX): diffuse = radiance x diffuseColor x
//   clamp(N.L, 0, 1) x ambientOcclusion; same GGX specular term.
// Anno 117, the shine of hair (model_hair.fx, BRDF_HAIR): two shines along the strands, the second in the colour of the
// hair (functions_pbr_lighting.fxh GetAnalyticalSpecularHair). What the material says: cSpecAnisotropy,
// cPrimarySpecGloss, cSecondarySpecGloss, cSpecularMix; cSpecularDistance.
uniform vec4 u_hair;
uniform float u_hair_distance;
uniform int u_has_hair;
mat3 g_strand;                  // along it, across it, the normal
vec3 g_hair_color;              // the albedo
float g_hair_gloss;

// D_GGX_Anisotropic: with the game's own formula, without Pi as there.
float hair_spread(float ndh, float tdh, float bdh, float along, float across) {
    float at2 = max(SURFACE_HAIR_LEAST, along * along);
    float ab2 = max(SURFACE_HAIR_LEAST, across * across);
    float d = tdh * tdh / (at2 * at2) + bdh * bdh / (ab2 * ab2) + ndh * ndh;
    return 1.0 / (at2 * ab2 * d * d);
}

// Vis_Schlick_Anisotropic.
float hair_seen(vec3 to_light, vec3 to_eye, float along, float across) {
    vec3 wide = vec3(along, across, 1.0);
    float eye = to_light.z * length(wide * to_eye);
    float light = to_eye.z * length(wide * to_light);
    return clamp(0.5 / (eye + light), 0.0, 1.0);
}

// GetAnalyticalSpecularGGXAnisotropic. *frame*: along the strand, across it, the normal.
vec3 hair_shine(mat3 frame, vec3 v, vec3 l, vec3 radiance, vec3 color, float roughness, float phase) {
    float turned = u_hair.x;
    float along = max(roughness * (1.0 + turned), SURFACE_HAIR_ROUGH_LEAST);
    float across = max(roughness * (1.0 - turned), SURFACE_HAIR_ROUGH_LEAST);
    vec3 h = normalize(v + l);
    vec3 half_way = h * frame; // its share along each of the three
    vec3 eye = v * frame;
    vec3 light = l * frame;
    float t = clamp(half_way.x + (turned < 0.0 ? phase : 0.0), -1.0, 1.0);
    float b = clamp(half_way.y + (turned >= 0.0 ? phase : 0.0), -1.0, 1.0);
    float d = hair_spread(clamp(half_way.z, 0.0, 1.0), t, b, along, across);
    float seen = hair_seen(light, eye, along, across);
    vec3 f = engine_fresnel_schlick_spherical(max(SURFACE_FACING_LEAST, dot(v, h)), color);
    return f * radiance * ((M_PI / 4.0) * d * seen * light.z);
}

// GetAnalyticalSpecularHair. *gloss*: that of the surface, before the material's two factors.
vec3 hair_specular(mat3 frame, vec3 v, vec3 l, vec3 radiance, vec3 color, vec3 albedo, float gloss) {
    float size = length(albedo);
    vec3 dyed = color * (size > 0.0 ? albedo / size : vec3(1.0));
    vec2 rough = 1.0 - clamp(gloss * u_hair.yz, 0.0, 1.0);
    vec3 first = hair_shine(frame, v, l, radiance, color, rough.x, u_hair_distance);
    vec3 second = hair_shine(frame, v, l, radiance, dyed, rough.y, -u_hair_distance);
    return mix(first, second, u_hair.w);
}

// Anno 117, the skin of portraits (model_skin.fx).
uniform int u_is_skin;
uniform int u_skin_pass;        // 0: no blurred light is there, 1: leave the soft light for the blur, 2: take it blurred
uniform vec4 u_skin_through;    // cTranslucencyColor, cTranslucency
uniform vec4 u_skin_blur;       // cSkinBlurColor, cSkinBlurRadius
uniform vec4 u_skin_rule;       // how much wider the shadow is, how far round, share of the normal map, how much redder
uniform sampler2D u_skin_light;
vec3 g_soft = vec3(0.0);        // the soft light of the sun and lamps so far, without the shine

vec3 engine_analytical_lighting(vec3 n, vec3 l, vec3 v, vec3 radiance,
                                vec3 diffuse_color, vec3 specular_color,
                                float ao, float roughness, bool is_117) {
    vec3 h = normalize(v + l);
    float vdot_h = max(SURFACE_FACING_LEAST, dot(v, h));
    float ndot_v = max(SURFACE_FACING_LEAST, dot(n, v));
    float ndot_l_spec = max(SURFACE_FACING_LEAST, dot(n, l));
    float ndot_h = max(SURFACE_FACING_LEAST, dot(n, h));
    float d = engine_d_ggx(ndot_h, roughness);
    float vis = engine_vis_schlick(ndot_l_spec, ndot_v, roughness);
    vec3 f = engine_fresnel_schlick_spherical(vdot_h, specular_color);
    vec3 specular = (f * radiance) * ((M_PI / 4.0) * d * vis * ndot_l_spec) * g_spec_scale;
    if (u_has_hair == 1)
        specular = hair_specular(g_strand, v, l, radiance, specular_color, g_hair_color, g_hair_gloss)
                 * g_spec_scale;
    vec3 diffuse;
    if (is_117) {
        diffuse = radiance * diffuse_color * clamp(dot(n, l), 0.0, 1.0) * ao;
    } else {
        diffuse = M_PI * diffuse_color * radiance * ndot_l_spec * ao;
    }
    g_soft += diffuse;
    return diffuse + specular;
}

vec3 fresnel_schlick_roughness(float cos_t, vec3 f0, float roughness) {
    return f0 + (max(vec3(1.0 - roughness), f0) - f0)
              * pow(clamp(1.0 - cos_t, 0.0, 1.0), SURFACE_SHINE_POWER);
}

vec3 engine_specular_ggx(vec3 n, vec3 l, vec3 v, vec3 radiance,
                         vec3 specular_color, float roughness) {
    vec3 h = normalize(v + l);
    float vdot_h = max(SURFACE_FACING_LEAST, dot(v, h));
    float ndot_v = max(SURFACE_FACING_LEAST, dot(n, v));
    float ndot_l = max(SURFACE_FACING_LEAST, dot(n, l));
    float ndot_h = max(SURFACE_FACING_LEAST, dot(n, h));
    float d = engine_d_ggx(ndot_h, roughness);
    float vis = engine_vis_schlick(ndot_l, ndot_v, roughness);
    vec3 f = engine_fresnel_schlick_spherical(vdot_h, specular_color);
    return (f * radiance) * ((M_PI / 4.0) * d * vis * ndot_l);
}

// functions_lighting_base.fxh GetPointLighting / GetSpotLighting.
vec3 eval_anno_point_lights(vec3 p, vec3 n, vec3 v_world, vec3 diffuse_color,
                            vec3 specular_color, float roughness) {
    vec3 acc = vec3(0.0);
    ivec2 cell = lamp_cell(p);
    for (int i = 0; i < u_lamp_loose + cell.y; ++i) {
        int at = 4 * (i < u_lamp_loose ? i : listed_lamp(cell.x + i - u_lamp_loose));
        vec4 place = u_lamp[at];
        vec3 to_l = place.xyz - p;
        float dist = length(to_l);
        float range = place.w;
        if (range <= 0.0 || dist > range) continue;
        vec4 glow = u_lamp[at + 1];
        float intensity = engine_light_attenuation(range, glow.w, dist);
        vec3 ld = to_l / max(dist, 1e-6);
        float cone = u_lamp[at + 3].x;   // Delta = 1/(Theta - Phi)
        if (cone > 0.0) {
            vec4 aim = u_lamp[at + 2];
            float spot_factor = clamp((dot(ld, aim.xyz) - aim.w) * cone, 0.0, 1.0);
            if (spot_factor <= 0.0) continue;
            intensity *= spot_factor * spot_factor;
        }
        if (intensity <= 0.0) continue;
        vec3 light_color = intensity * glow.rgb;
        acc += engine_analytical_lighting(n, ld, v_world, light_color,
                                          diffuse_color, specular_color, 1.0,
                                          roughness, u_anno_mode == 1);
    }
    return acc;
}


uniform int u_cloud_on;         // 1: the light's clouds move over the scene
uniform sampler2D u_cloud_map;  // cCloudTex
uniform vec4 u_cloud_scales;    // texture units a metre of its two reads, their weights
uniform vec4 u_cloud_form;      // lerp share, cInvertCloudShadows, exponent, bright gain
uniform vec4 u_cloud_moved;     // cCloudShadowsDeltas
// functions_shadow.fxh: x is what the sun's shadow is at most (GetShadow), y the
// factor of its light (CalculateInverseCloudShadowFac).
vec2 cloud_shadow(vec3 world) {
    if (u_cloud_on == 0) return vec2(1.0);
    vec2 at = world.xz * vec2(-1.0, 1.0);    // the package root mirrors X
    float noise = textureLod(u_cloud_map, at * u_cloud_scales.x - u_cloud_moved.xy, 0.0).a
                    * u_cloud_scales.z
                + textureLod(u_cloud_map, at * u_cloud_scales.y - u_cloud_moved.zw, 0.0).a
                    * u_cloud_scales.w;
    float value = clamp(pow(abs(u_cloud_form.y - clamp(mix(1.0, noise, u_cloud_form.x), 0.0, 1.0)),
                            u_cloud_form.z), 0.0, 1.0);
    return vec2(value + 1.0 - u_cloud_form.y, 1.0 + value * u_cloud_form.w);
}


// Where *world* lies in the sun's map, with the bias taken off its depth.
// False: outside of it, where the sun shines.
bool sun_place(vec3 world, out vec3 proj) {
    if (u_sun_parts > 0) return sun_part(world, proj);
    vec4 light_pos = u_light_vp * vec4(world, 1.0);
    proj = light_pos.xyz / max(light_pos.w, 1e-6);
    proj = proj * 0.5 + 0.5;
    if (proj.z > 1.0 || proj.x < 0.0 || proj.x > 1.0 || proj.y < 0.0 || proj.y > 1.0) {
        return false;
    }
    proj.z -= u_shadow_bias;
    return true;
}

// functions_shadow.fxh SampleShadowmap: the centre and N - 1 table samples.
// Studio shading uses a rotated disc, which is ours: a game whose table was not read has no shadow.
// A non-positive radius means the shadow target is unavailable: fully lit.
float shadow_asked(vec3 world, float radius_texels, int samples) {
    vec3 proj;
    if (radius_texels <= 0.0 || !sun_place(world, proj)) {
        return 1.0;
    }
    vec2 texel = 1.0 / vec2(textureSize(u_shadow_map, 0));
    if (u_shadow_poisson_count > 0) {
        float sum = texture(u_shadow_map, proj);
        int rows = min(samples - 1, u_shadow_poisson_count);
        for (int i = 0; i < rows; ++i) {
            sum += texture(u_shadow_map, vec3(
                proj.xy + u_shadow_poisson[i] * radius_texels * texel, proj.z));
        }
        return sum / float(rows + 1);
    }
    float angle = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453)
                * 6.2831853;
    int taps = clamp(samples, 1, 12);
    float lit = 0.0;
    for (int i = 0; i < 12; ++i) {
        if (i >= taps) break;
        float fi = float(i);
        float r = sqrt((fi + 0.5) / float(taps)) * radius_texels;
        float a = angle + fi * 2.39996323;
        lit += texture(u_shadow_map, vec3(proj.xy + vec2(cos(a), sin(a)) * r * texel, proj.z));
    }
    return lit / float(taps);
}
float shadow_pcf(vec3 world, float radius_texels) {
    return shadow_asked(world, radius_texels, u_shadow_samples);
}
#ifdef WATER
// model_water.fx of both games, psShadow2Obj(8, 10, ...): a much wider edge than on solid things. A studio has no such rule.
float water_shadow(vec3 world) {
    bool is_game = u_game_light > 0 && u_shadow_poisson_count > 0 && u_shadow_radius > 0.0;
    return is_game ? shadow_asked(world, WATER_SHADOW_WIDE, int(WATER_SHADOW_MANY))
                   : shadow_pcf(world, u_shadow_radius);
}
#endif


// GetSkinTranslucency. CLOSE: with as many samples as the sun's shadow has; the game takes a number of its own.
vec3 skin_through(vec3 world, vec3 own, vec3 plain, vec3 sun, vec3 color) {
    float open = shadow_pcf(world, u_shadow_radius * u_skin_rule.x);
    float thin = open * open;
    vec2 round = clamp(vec2(dot(plain, sun), dot(own, sun)) + u_skin_rule.y, 0.0, 1.0);
    float share = thin * mix(round.x, round.y, thin * u_skin_rule.z);
    vec3 red = pow(abs(u_skin_through.rgb), vec3(1.0 + (1.0 - thin) * u_skin_rule.w));
    return share * u_skin_through.a * color * red;
}

float probe_shadow(vec3 p, vec3 n) {
    if (u_shadow_radius <= 0.0) return 1.0;
    vec3 at;
    if (!sun_place(p + n * u_probe_dark.w, at)) return 1.0;
    vec3 r = fract(p * PROBE_MIRROR * u_probe_random.x);
    r += dot(r, r.yzx + u_probe_random.y);
    float angle = fract((r.x + r.y) * r.z), turn_c = cos(angle), turn_s = sin(angle);
    vec2 reach = u_probe_bounce.y / vec2(textureSize(u_shadow_map, 0));
    float lit = texture(u_shadow_map, at);
    int rows = min(int(u_probe_random.z) - 1, u_shadow_poisson_count);
    for (int i = 0; i < rows; ++i) {
        vec2 offset = u_shadow_poisson[i] * reach;
        offset.x = offset.x * turn_c + offset.y * turn_s;
        offset.y = offset.x * -turn_s + offset.y * turn_c;
        lit += texture(u_shadow_map, vec3(at.xy + offset, at.z));
    }
    return lit / float(rows + 1);
}
vec3 probe_bounced(vec3 p, vec3 n, vec3 to_sun, vec3 sun_color, vec3 diffuse) {
    float away = max(dot(to_sun, -n), 0.0), fade = probe_fade(p);
    vec3 color = max(sun_color, vec3(0.0)) * diffuse;
    if ((u_probe_use & 4) == 0
            || away * u_probe_bounce.x * fade * max(color.r, max(color.g, color.b)) <= 0.0)
        return vec3(0.0);
    vec3 at = probe_at(p, n);
    vec4 basis = vec4(1.0 / sqrt(3.0), to_sun * PROBE_MIRROR);
    vec3 light = max(vec3(dot(probe_wrapped(1, at), basis), dot(probe_wrapped(2, at), basis),
                          dot(probe_wrapped(3, at), basis)), 0.0);
    return light * away * color * probe_shadow(p, n) * u_probe_bounce.x * fade;
}

// OURS, for the light of a studio alone: split-sum environment BRDF, Karis' analytic fit (UE4 mobile): the share
// of the environment a surface reflects for its f0, roughness and view angle.
vec3 env_brdf(vec3 f0, float roughness, float ndv) {
    const vec4 c0 = vec4(-1.0, -0.0275, -0.572, 0.022);
    const vec4 c1 = vec4(1.0, 0.0425, 1.04, -0.04);
    vec4 r = roughness * c0 + c1;
    float a004 = min(r.x * r.x, exp2(-9.28 * ndv)) * r.x + r.y;
    vec2 ab = vec2(-1.04, 1.04) * a004 + r.zw;
    return f0 * ab.x + ab.y;
}

// What a surface gives back of the sky of a game: the game's own table (cPrefilteredBRDF). Without it nothing, and the
// journal says what of the sky was not read: no curve of ours stands in for it.
vec2 game_brdf(float ndv, float gloss) {
    return u_has_brdf_lut == 1 ? texture(u_brdf_map, vec2(ndv, gloss)).rg : vec2(0.0);
}

vec3 ggx_specular(vec3 n, vec3 l, vec3 v, float roughness, vec3 f0) {
    roughness = max(roughness, 0.01);  // D_GGX clamp, functions_pbr_lighting.fxh
    vec3 h = normalize(l + v);
    float ndoth = max(dot(n, h), 0.0);
    float ndotv = max(dot(n, v), 0.001);
    float ndotl = max(dot(n, l), 0.0);
    float vdoth = max(dot(v, h), 0.0);
    float a = roughness * roughness;
    float a2 = a * a;
    float denom = ndoth * ndoth * (a2 - 1.0) + 1.0;
    float d = a2 / max(M_PI * denom * denom, 1e-5);
    float k = (roughness + 1.0) * (roughness + 1.0) * 0.125;
    float gv = ndotv / (ndotv * (1.0 - k) + k);
    float gl = ndotl / (ndotl * (1.0 - k) + k);
    vec3 f = f0 + (vec3(1.0) - f0) * pow(1.0 - vdoth, 5.0);
    return (d * gv * gl) / max(4.0 * ndotv * ndotl, 1e-4) * ndotl * f;
}

vec2 height_uv(vec2 st) {
    return u_parallax_wrap == 1 ? st : clamp(st, vec2(0.0), vec2(1.0));
}

// model_common.fxh TangentMatrix (Morten S. Mikkelsen surface-gradient
// tangent frame), ported from Anno 117/1800 model_common.fxh:424-460.
mat3 tangent_frame(vec3 n, vec3 pos, vec2 uv) {
    vec2 dSTdx = dFdx(uv);
    vec2 dSTdy = dFdy(uv);
    float det = dot(dSTdx, vec2(dSTdy.y, -dSTdy.x));
    float signDet = det < 0.0 ? -1.0 : 1.0;
    vec3 nrmBaseNormal = normalize(n);
    vec3 dPdx = dFdx(pos);
    vec3 dPdy = dFdy(pos);
    vec3 sigmaX = dPdx - dot(dPdx, nrmBaseNormal) * nrmBaseNormal;
    vec3 sigmaY = dPdy - dot(dPdy, nrmBaseNormal) * nrmBaseNormal;
    vec2 invC0 = signDet * vec2(dSTdy.y, -dSTdx.y);
    vec3 vT = sigmaX * invC0.x + sigmaY * invC0.y;
    if (dot(vT, vT) > 1e-20) {
        vT = normalize(vT);
    } else {
        vec3 up = abs(nrmBaseNormal.y) < 0.99 ? vec3(0.0, 1.0, 0.0)
                                              : vec3(1.0, 0.0, 0.0);
        vT = normalize(cross(up, nrmBaseNormal));
    }
    vec3 vB = signDet * cross(nrmBaseNormal, vT);
    return mat3(vT, vB, nrmBaseNormal);
}

// decal_pbr.fx DecalShading and FadeDecalBorder: a decal ends where its last whole field does.
float decal_edge(vec2 laid) {
    laid -= u_edge_shift;
    vec2 first = vec2(dot(u_edge_rows.xy, laid), dot(u_edge_rows.zw, laid));
    vec2 fields = floor(u_edge_stands.xy * 2.0 - 0.001);
    if (u_edge_stands.z > 0.5) {    // ClosestLengthInDiagonal
        fields = floor(fields / sqrt(0.5) + 0.5) * sqrt(0.5);
    }
    vec2 from_middle = abs(first * 2.0 - 1.0) * u_edge_stands.xy;
    if (u_edge == 1) {
        vec2 left = (fields * 0.5 + u_edge_numbers.x - from_middle) / u_edge_numbers.y;
        float apart = max(0.8 - abs(left.x - left.y), 0.0) / 0.8;    // SmoothMin with 0.2
        float least = clamp(min(left.x, left.y) - apart * apart * 0.2, 0.0, 1.0);
        return least * least * (3.0 - 2.0 * least);
    }
    vec2 beyond = from_middle - fields * 0.5;
    float fade = any(lessThanEqual(fields, vec2(1.5))) ? 1.0
        : clamp(1.0 - max(beyond.x, beyond.y) / (u_edge_numbers.x + 0.0001), 0.0, 1.0);
    if (u_edge == 2) return fade * fade * (3.0 - 2.0 * fade);
    float height = texture(u_height_fade, first).r - (1.0 - fade) * u_edge_numbers.z;
    return fade >= 1.0 ? 1.0 : clamp((height - u_edge_numbers.y) / SURFACE_EDGE_SOFT, 0.0, 1.0);
}

// World direction -> the tangent space parallax steps in. decal_pbr.fx takes
// it in the decal's own frame (untransformed UVs), then applies
// ApplyUVTransformToDirectionTS; the other shaders use the frame as it is.
// Aspect scales ViewTS.y before that transform, LightTS.y after it.
vec3 parallax_direction(vec3 dir_ws, mat3 tbn, bool is_light) {
    if (u_uv_direction_on == 0) return dir_ws * tbn;
    mat2 uv_matrix = transpose(mat2(u_uv_direction.xy, u_uv_direction.zw));
    vec3 dir_ts = dir_ws * tangent_frame(tbn[2], v_world, inverse(uv_matrix) * v_uv);
    if (!is_light) dir_ts.y *= u_decal_aspect;
    dir_ts.xy = uv_matrix * dir_ts.xy;
    if (is_light) dir_ts.y *= u_decal_aspect;
    return dir_ts;
}


// Blender AgX view transform approximation (linear Rec.709 -> display sRGB)
vec3 agx_default_contrast(vec3 x) {
    vec3 x2 = x * x;
    vec3 x4 = x2 * x2;
    return + 15.5     * x4 * x2
           - 40.14    * x4 * x
           + 31.96    * x4
           - 6.868    * x2 * x
           + 0.4298   * x2
           + 0.1191   * x
           - 0.00232;
}

vec3 agx_tonemap_srgb(vec3 val) {
    const mat3 agx_mat = mat3(
        0.842479062253094, 0.0423282422610123, 0.0423756549057051,
        0.0784335999999992, 0.878468636469772, 0.0784336,
        0.0792237451477643, 0.0791661274605434, 0.879142973793104);
    const mat3 agx_mat_inv = mat3(
        1.19687900512017, -0.0528968517574562, -0.0529716355144438,
        -0.0980208811401368, 1.15190312990417, -0.0980434501171241,
        -0.0990297440797205, -0.0989611768448433, 1.15107367264116);
    val = agx_mat * max(val, vec3(1e-6));
    val = clamp((log2(val) + 12.47393) / 16.5, 0.0, 1.0);
    val = agx_default_contrast(val);
    val = clamp(agx_mat_inv * val, 0.0, 1.0);
    return val;
}

#ifdef GROUND
#else

uniform int u_window_room;         // WINDOW_INTERIOR_ENABLED and NIGHT_GLOW_ENABLED
uniform vec4 u_window_placing;     // distance, scale, offset
uniform vec4 u_window_numbers;     // window_interior_117.Numbers
uniform sampler2D u_window_mask;   // cNightGlowMap
uniform sampler2D u_window_wall;   // cWindowInteriorTex
#endif
#ifdef STONE

uniform int u_stone;                // a variant
uniform vec4 u_stone_numbers;       // cTerrainTexRepetition, cSubSurfaceTiling, -Distortion, -Depth
uniform float u_stone_side;         // viewer to game space: the sign of x
uniform vec3 u_stone_sun;           // toward the sun, its height not capped
uniform sampler2D u_stone_diffuse;  // cPropTerrainDiffuseTex
uniform sampler2D u_stone_normal;   // cPropTerrainNormalTex
uniform sampler2D u_stone_spec;     // cPropTerrainArcticSpecTex or cPropArcticSpecTex
uniform sampler2D u_stone_ice;      // cSubSurfaceTex
uniform sampler2D u_stone_sun_map;  // u_shadow_map's depths, read without comparing
@STONE_FUNCTIONS@
#endif
in float v_opacity;
// How much there is of what is drawn: the least counts.
float opacity() { return min(v_opacity, 1.0 - u_half_gone); }
in vec3 v_colored;           // ObjectColor of both games

flat in int v_piece;
flat in float v_ghost;

flat in ivec4 v_cell;           // the chunk from 1, 0: not broken; the seed; cells to x and y
flat in int v_cells;
in vec3 v_in_cells;
float g_rim = 0.0;              // 1 at the broken edge
flat in float v_cracked;        // 0: it is whole or has broken; to 1: so far do cracks run over it
float g_crack = 0.0;            // 1 in the middle of one
float cell_chance(int chunk, int axis) {
    uint n = uint(v_cell.y) * 1973u + uint(chunk) * 9277u + uint(axis) * 26699u + 1u;
    n = (n << 13) ^ n;
    n = n * (n * n * 15731u + 789221u) + 1376312589u;
    return float(n >> 8 & 0xffffu) / 65535.0;
}
// The cracks of a show before a piece breaks, where it will: a look of the viewer, not one of the
// games. They run from one place outwards, and end in a tip. *off*: how far it is to the next chunk.
float crack_at(vec3 at, float off, vec3 cells) {
    float dots = max(length(fwidth(at)), 1e-6);
    vec3 from = vec3(cell_chance(0, 3), cell_chance(0, 4), cell_chance(0, 5));
    float left = 1.75 * v_cracked - length(at / cells - from);
    // Its two sides are jagged, each in its own way.
    float rough = abs(fract(dot(at, vec3(5.3, 7.1, 6.1))) - 0.5)
                + abs(fract(dot(at, vec3(-11.7, 9.3, 13.1))) - 0.5);
    float wide = 0.016 * (0.3 + 1.4 * rough) * clamp(2.0 * left, 0.0, 1.0);
    // Thinner than a dot it gets paler, so that it does not flicker from far away.
    return (1.0 - smoothstep(wide, wide + 1.5 * dots, off)) * min(1.0, wide / dots);
}
bool other_chunk() {
    if (v_cell.x == 0) return false;
    vec3 at = v_in_cells, p = v_in_cells * 9.0;
    at += 0.075 * sin(p.yzx * 1.7 + 2.0 * sin(p.zxy * 1.1)) + 0.03 * sin(p.zxy * 6.1 + p.yzx * 4.3);
    float nearest = 1e9, next = 1e9;
    int found = 0;
    vec3 own = vec3(0.0), other = vec3(0.0);     // where the nearest two begin
    ivec2 count = v_cell.zw;
    for (int chunk = 0; chunk < v_cells; chunk++) {
        ivec3 cell = ivec3(chunk % count.x, chunk / count.x % count.y, chunk / (count.x * count.y));
        ivec3 of = ivec3(count, v_cells / (count.x * count.y));
        vec3 seed = vec3(cell) + 0.5;
        for (int axis = 0; axis < 3; axis++)
            if (of[axis] > 1) seed[axis] += (2.0 * cell_chance(chunk, axis) - 1.0) * 0.34;
        vec3 way = at - seed;
        for (int axis = 0; axis < 3; axis++) if (of[axis] == 1) way[axis] = 0.0;
        float far = dot(way, way);
        if (far < nearest) { next = nearest; other = own; nearest = far; own = way; found = chunk; }
        else if (far < next) { next = far; other = way; }
    }
    float edge = sqrt(next) - sqrt(nearest);
    float off = 0.5 * (next - nearest) / max(length(own - other), 1e-6);
    if (v_cracked > 0.0) g_crack = crack_at(at, off, vec3(count, v_cells / (count.x * count.y)));
    else g_rim = 1.0 - smoothstep(0.03, 0.075, edge);
    return v_cracked == 0.0 && found != v_cell.x - 1;    // the first one draws all of what still holds
}
// The *color* (sRGB) of what is cracked or broken: a crack is dark, and where it broke its inside
// shows: raw, pale and uneven.
vec3 broken(vec3 color) {
    vec3 inside = vec3(0.42, 0.37, 0.31) * (0.75 + 0.35 * sin(dot(v_in_cells, vec3(83.0, 71.0, 97.0))));
    return mix(color * (1.0 - 0.85 * g_crack), inside, 0.8 * g_rim);
}

// Below that alpha there is a hole.
uniform float u_cloth_damage;    // of the whole picture: 0 whole, 1 no hit point left
uniform vec4 u_sheen;            // Anno 117: cSheenColor and cSheenIntensity
uniform vec2 u_sheen_use;        // cSheenFalloff; 0 none, 1 under the colour of the object, 2 over it
uniform vec4 u_cloth_rim;        // cRimColor and how much of it is seen at the edge: cloth_sheen.rs
uniform vec2 u_cloth_sheen;      // the power, and 1: metal has none; zeros: no cloth
float hole_below() {
    if (u_soft_alpha.y <= 0.0) return u_alpha_cutoff;
#if defined(GL_ARB_sample_shading)
    if (gl_NumSamples > 1) return u_alpha_cutoff;
#endif
    return u_soft_alpha.w;
}
bool ghosted() {
#if defined(GL_ARB_sample_shading)
    gl_SampleMask[0] = ~0;
    if (v_ghost > 0.0 && gl_NumSamples > 1) {
        int shown = int((1.0 - v_ghost) * float(gl_NumSamples) + 0.5);
        gl_SampleMask[0] = (1 << shown) - 1;
        return shown == 0;
    }
#endif
    return v_ghost > fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
}

flat in vec4 v_place_dye;               // model_places
flat in vec3 v_place_dye2;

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

uniform vec4 u_glow;            // burn_edge.Glow
vec3 fire_light(vec3 at, vec3 wall, float inside) {
    float near = 1.0 - clamp(inside / u_glow.z, 0.0, 1.0);
    if (u_glow.y <= 0.0 || near <= 0.0) return vec3(0.0);
    // No two places flicker alike, but neighbours nearly do.
    vec3 place = at / u_burn.y * 0.35 + 31.0;
    float flicker = 0.45 + 1.1 * burn_noise(vec3(place.xz, place.y - u_glow.w * 5.0));
    vec3 to_fire = normalize(u_hole.xyz - at + vec3(0.0001));
    vec3 face = cross(dFdx(at), dFdy(at));
    float turned = 0.45 + 0.55 * abs(dot(face / max(length(face), 1e-20), to_fire));
    return (wall + 0.03) * vec3(1.0, 0.66, 0.34) * near * near * flicker * turned * u_glow.y * 1.5;
}
vec4 burning(vec3 at, vec3 wall, float inside, float pixel) {
    vec3 light = fire_light(at, wall, inside);
    float way = inside / u_burn.z;                  // 0 at the edge, 1 where the scorch ends
    // Heat and soot go up: much above the hole, little beside and less below it.
    float above = clamp((at.y - u_hole.y) / abs(u_hole.w), -1.0, 1.0);
    float rises = above > 0.0 ? mix(1.0, SOOT_RISES, above * above) : 1.0 + 0.35 * above;
    if (way >= rises) return vec4(light, 0.0);
    vec3 place = at / u_burn.y;
    float coarse = burn_noise(place * 1.7 + 17.0);
    float middle = burn_noise(place * 5.3 + 5.0);
    float fine = burn_noise(place * 17.0 + 9.0);
    // Tongues of soot, not a band: the scorch ends sooner here and later there.
    float tongue = burn_noise(vec3(place.xz * 2.6, place.y * 0.7).xzy + 23.0);
    float reach = way / (rises * (0.35 + 0.65 * smoothstep(
        0.15, 0.85, mix(coarse, tongue, max(above, 0.0)) * 0.7 + middle * 0.3)));
    float brown = 1.0 - smoothstep(0.35, 1.0, reach);
    float black = 1.0 - smoothstep(0.18, 0.62, reach + (middle - 0.5) * 0.25);
    vec3 soot = mix(vec3(0.085, 0.040, 0.016), vec3(0.014, 0.012, 0.011) * (0.5 + fine), black);
    vec4 found = vec4(soot, 1.0) * max(brown * 0.72, black * 0.97);
    // Heat wanders along the edge, so it never glows evenly.
    float wander = burn_noise(place * 1.3 + vec3(0.0, -u_glow.w * 0.55, u_glow.w * 0.2) + 40.0);
    float heat = clamp(u_glow.x * (0.25 + 1.35 * wander), 0.0, 1.0);
    // The char breaks into scales; the fire shows between them, near the edge.
    float crack = 1.0 - smoothstep(0.0, 0.10, abs(middle - 0.5) + abs(fine - 0.5) * 0.25);
    float cracked = crack * (1.0 - smoothstep(0.10, 0.45, reach)) * heat * heat;
    float ash = smoothstep(0.52, 0.80, fine) * (1.0 - smoothstep(0.04, 0.22, way)) * (1.0 - heat);
    found.rgb = mix(found.rgb, vec3(0.30, 0.28, 0.26) * found.a, ash * 0.7);
    found.rgb += vec3(1.0, 0.40, 0.08) * cracked * 0.9;
    float thick = max(0.10 * (0.15 + 1.3 * middle * heat), 1.2 * pixel / u_burn.z);
    float ember = (1.0 - smoothstep(thick * 0.35, thick, way)) * smoothstep(0.08, 0.35, heat);
    // Colder is darker and redder, as with anything that glows.
    vec3 hot = mix(vec3(0.40, 0.12, 0.03), vec3(1.0, 0.42, 0.08), smoothstep(0.1, 0.55, heat));
    hot = mix(hot, vec3(1.0, 0.80, 0.38), smoothstep(0.55, 1.0, heat)
              * (1.0 - smoothstep(0.0, thick * 0.6, way)));
    found = mix(found, vec4(hot, 1.0), ember);
    found.rgb += vec3(1.0, 0.42, 0.09) * exp(-way * 9.0) * 0.5 * heat * heat * (1.0 - ember);
    found.rgb += light * (1.0 - found.a * 0.8);
    return found;
}
vec4 scene_light(vec4 seen) {
    return vec4(pow(seen.rgb, vec3(2.2)) / max(u_burn.w, 0.0001), seen.a);
}

const float SCAN_LINES = 90.0 * 0.022;
const float PULSE_WAY = 30.0, PULSE_SECONDS = 1.3;

const vec3 SCAN_LIGHTS[8] = vec3[](vec3(0.45, 0.85, 1.0), vec3(0.75, 0.88, 1.0), vec3(0.3, 1.0, 0.85), vec3(0.85, 0.5, 1.0), vec3(0.35, 1.0, 0.45), vec3(0.9, 0.95, 1.0), vec3(1.0, 0.55, 0.15), vec3(1.0, 0.85, 0.5));

struct Scanned {        // a point of the scan
    vec3 at;            // where it is, in widths of the line of light
    vec2 flat_at;       // the same on the wall it is on
    vec2 fine;          // how much of that one pixel is
    float drawn;        // how bright its own picture is: windows and tiles can be told
    float outline;      // where that changes
    float rim;          // 1 where the wall turns away from the eye
    float above;        // how far it is behind the front that makes it real
    float below;        // and behind the one that the scan appears at
    float place;        // from one front to the other, 0 to 1: of its whole way in the beat
    float lies;         // 1 on a floor, 0 on a wall
    float clock;
    float beat;         // 0 while it rises, 1 while it becomes real, see hologram.py
};

float drawn_line(float at, float width, float pixel) {     // 1 on every whole number
    float off = abs(fract(at - 0.5) - 0.5);
    return (1.0 - smoothstep(width, width + pixel, off)) * (1.0 - smoothstep(0.2, 0.6, pixel));
}

float scan_form(vec3 normal) {      // a soft light from one side: walls and roof can be told apart
    return 0.95 + 0.3 * dot(normal, normalize(vec3(0.55, 0.65, -0.52)));
}

vec3 scan_blueprint(Scanned p) {        // white ink on blue paper: first the grid, then the walls
    vec2 wide = p.flat_at / 3.0, fine = p.fine / 3.0;
    float grid = max(drawn_line(wide.x, 0.01, fine.x), drawn_line(wide.y, 0.01, fine.y));
    float small = max(drawn_line(wide.x * 4.0, 0.01, fine.x * 4.0),
                      drawn_line(wide.y * 4.0, 0.01, fine.y * 4.0));
    float ink = clamp(p.outline * p.outline * 0.8 + p.rim * 0.8, 0.0, 0.85);
    float walls = smoothstep(5.0, 13.0, p.below);
    // The measure goes back over it: a line, and the grid still glows where it was.
    float gone_by = (p.place - 1.15 * (1.0 - p.beat) + 0.08) * 45.0;
    float measures = step(0.001, p.beat) * step(p.beat, 0.999);
    float measure = measures * exp(-gone_by * gone_by * 2.0);
    float measured = measures * step(0.0, gone_by) * exp(-0.16 * max(gone_by, 0.0));
    return vec3(0.02, 0.09, 0.27) + vec3(0.05, 0.13, 0.24) * p.drawn * walls
        + vec3(0.14, 0.24, 0.38) * grid * (1.0 + 1.8 * (1.0 - walls) + 1.8 * measured)
        + vec3(0.05, 0.09, 0.15) * small * (1.0 + 2.0 * measured)
        + vec3(0.72, 0.82, 0.92) * (ink * walls + measure);
}

vec3 scan_blocks(Scanned p, vec3 facing) {      // glass cubes with bright edges
    float side = u_scan_look.y / u_scan.z;
    vec3 inside = fract(p.at / side + SCAN_SHIFT), off = min(inside, 1.0 - inside);
    off += step(max(facing.yzx, facing.zxy), facing);       // not the side it looks along
    float edge = min(off.x, min(off.y, off.z));
    float pixel = max(p.fine.x, p.fine.y) / side;
    float kind = burn_hash(ivec3(floor(p.at / side + SCAN_SHIFT)) + 7);
    // One after the other they turn over once, from one end to the other.
    float turned = smoothstep(0.0, 1.0, (p.beat * 1.5 - 0.8 * p.place - 0.2 * kind) / 0.4);
    float narrow = abs(cos(3.14159265 * turned)), beside = 0.0;
    if (narrow < 0.995) {
        float across = abs(fract(p.flat_at.x / side + SCAN_SHIFT) - 0.5) / max(narrow, 0.02);
        beside = step(0.5, across);
        edge = min(edge, 0.5 - across);
    }
    float lit = (1.0 - smoothstep(0.03, 0.05 + pixel, edge)) * (1.0 - beside);
    vec3 tint = kind > 0.95 ? vec3(1.0, 0.55, 0.15) : vec3(0.1, 0.75, 0.7);
    float beats = 0.75 + 0.25 * sin(p.clock * 5.0 + kind * 40.0);
    float shines = (1.0 - narrow) * (1.0 - beside);
    return (tint * (0.1 + 0.42 * p.drawn + 0.25 * kind + 0.5 * shines) * beats
            + tint * lit * 0.75 + vec3(0.25, 0.6, 0.6) * p.rim * 0.6) * (1.0 - 0.85 * beside);
}

float honeycomb(vec2 at) {      // how near the rim of its cell a point is, 0 to 0.5
    const vec2 step_by = vec2(1.0, 1.7320508);
    vec2 a = mod(at, step_by) - 0.5 * step_by, b = mod(at - 0.5 * step_by, step_by) - 0.5 * step_by;
    vec2 near = abs(dot(a, a) < dot(b, b) ? a : b);
    return max(near.x, dot(near, 0.5 * step_by));
}

vec3 scan_shield(Scanned p) {           // the honeycomb of an energy shield
    float pixel = max(p.fine.x, p.fine.y) / 2.2;
    float rim = smoothstep(0.43 - pixel, 0.48, honeycomb(p.flat_at / 2.2))
        * (1.0 - smoothstep(0.3, 0.8, pixel));
    float wave = pow(0.5 + 0.5 * sin(p.above * 0.45 - p.clock * 7.0), 6.0);
    // It is hit once, on the side one sees; rings run over it from there.
    vec3 to_us = transpose(mat3(u_view)) * vec3(0.0, 0.0, 1.0);
    float off = distance(p.at, u_scan_way.xyz / u_scan.z + 20.0 * to_us);
    float late = off - 62.0 * p.beat, hit = 0.0;
    if (p.beat > 0.0 && p.beat < 1.0)
        hit = (exp(-0.03 * late * late) + 0.5 * exp(-0.05 * (late + 13.0) * (late + 13.0)))
            * (1.0 - p.beat) * 1.6 + exp(-0.01 * off * off - 7.0 * p.beat);
    // Before it bursts its cells flicker, each by itself.
    ivec2 cell = ivec2(floor(p.flat_at / 2.2)) + 512;
    float breaks = exp(-0.25 * p.above) * step(0.999, p.beat)
        * step(0.5, burn_hash(ivec3(cell, int(p.clock * 18.0))));
    return vec3(0.09, 0.02, 0.16) + vec3(0.42, 0.16, 0.66) * p.drawn * (0.5 + 0.7 * wave)
        + vec3(0.62, 0.3, 1.0) * rim * (0.3 + 0.9 * wave + 2.2 * hit)
        + vec3(0.5, 0.25, 0.7) * (hit * 0.7 + breaks) + vec3(0.9, 0.35, 0.8) * p.rim * 0.8;
}

vec3 scan_code(Scanned p) {             // signs that run down the walls
    vec2 sign_size = vec2(1.0, 1.4), at = p.flat_at / sign_size, fine = p.fine / sign_size;
    ivec2 cell = ivec2(floor(at)) + 512;
    float own = burn_hash(ivec3(cell.x, 3, 5));
    // Faster and thicker before it becomes real.
    float fallen = p.clock * (0.35 + 0.5 * own) + p.beat * p.beat * (1.2 + own);
    float behind = fract(at.y / 19.0 + fallen + own * 7.0);
    float trail = pow(1.0 - behind, 3.0 - 1.8 * p.beat);
    float head = 1.0 - smoothstep(0.0, 0.055, behind);
    ivec2 dot_at = ivec2(floor(fract(at) * vec2(5.0, 7.0)));
    bool within = dot_at.x < 4 && dot_at.y < 6;
    float changes = floor(p.clock * (1.0 + 5.0 * own));
    float sign_dot = within && burn_hash(ivec3(cell.x * 8 + dot_at.x, cell.y * 8 + dot_at.y,
                                               int(changes))) > 0.48 ? 1.0 : 0.0;
    // Too far away for the dots: as bright as they are on the whole.
    sign_dot = mix(sign_dot, 0.3, smoothstep(0.1, 0.24, max(fine.x, fine.y)));
    // It runs down walls; a floor only shines a little.
    return vec3(0.004, 0.035, 0.015) + vec3(0.04, 0.3, 0.1) * p.drawn
        + sign_dot * (vec3(0.1, 0.95, 0.3) * trail + vec3(0.7, 0.9, 0.75) * head)
            * (1.0 - 0.8 * p.lies)
        + vec3(0.08, 0.5, 0.2) * p.rim * 0.7;
}

vec3 scan_faulty(Scanned p) {           // a bad signal: torn bands in the wrong colours
    int tick = int(floor(p.clock * 13.0));
    int band = int(floor(p.at.y / 1.3)) + 512, wide = int(floor(p.at.y / 6.0)) + 512;
    float torn = step(0.78, burn_hash(ivec3(band, tick, 1)))
        * step(0.45, burn_hash(ivec3(wide, tick / 3, 2)));
    // Once it breaks off altogether, and comes back for good.
    float off = step(0.3, p.beat) * step(p.beat, 0.58), back = step(0.58, p.beat);
    torn *= 1.0 - 0.8 * back;
    float hue = burn_hash(ivec3(band, tick, 3));
    float runs = drawn_line(p.at.y * 1.6 - p.clock * 4.0, 0.2, p.fine.y * 1.6);
    vec3 tint = mix(vec3(0.3, 0.62, 0.72), hue > 0.5 ? vec3(1.0, 0.1, 0.3) : vec3(0.1, 1.0, 0.9),
                    torn);
    float snow = burn_hash(ivec3(ivec2(gl_FragCoord.xy) / 2, tick));
    float gone = step(0.93, burn_hash(ivec3(wide, tick, 4)));
    vec3 found = tint * (0.14 + 1.15 * p.drawn) * (0.6 + 0.4 * runs) + tint * p.rim * 0.8
        + vec3(1.0, 0.15, 0.25) * p.outline * 0.35 + torn * 0.5 * snow * tint;
    found += tint * 1.4 * back * exp(-14.0 * (p.beat - 0.58));
    gone = max(gone * 0.6 * (1.0 - back), 0.96 * off);
    return mix(found, vec3(0.03, 0.045, 0.055) + 0.13 * snow, gone);
}

vec3 scan_forged(Scanned p) {           // metal, white hot where it is new, that cools down
    float patchy = burn_noise(p.at * 0.55 + vec3(64.0, 64.0 - p.clock * 0.8, 64.0));
    float cracks = 1.0 - abs(2.0 * burn_noise(p.at * 0.6 + 64.0) - 1.0);
    // It cools from the foot upwards, and the edges stay hot the longest.
    float cooled = smoothstep(0.0, 0.7, p.beat * 1.7 - p.place);
    float fresh = exp(-0.06 * p.below) * (1.0 - 0.75 * cooled), old = exp(-0.2 * p.above);
    float heat = 0.3 + 0.5 * fresh - 0.2 * cooled - 0.12 * old + 0.12 * patchy + 0.36 * p.drawn;
    heat += 0.4 * cooled * p.rim;
    // It breaks up where it is no longer hot; windows and tiles stay dark lines.
    float fine_ones = 1.0 - smoothstep(0.08, 0.3, max(p.fine.x, p.fine.y));
    heat += 0.3 * pow(cracks, 10.0) * cooled * fine_ones - 0.14 * p.outline * fine_ones;
    heat = clamp(heat, 0.0, 1.15);
    vec3 metal = vec3(smoothstep(0.05, 0.6, heat), 0.85 * smoothstep(0.35, 1.0, heat),
                      0.6 * smoothstep(0.75, 1.2, heat));
    return metal + vec3(1.0, 0.35, 0.08) * p.rim * 0.4;
}

vec3 scan_dust(Scanned p) {             // golden motes in a beam of light
    // They stream up over the walls, together once in the beat.
    float up = p.clock * 2.5 + 16.0 * smoothstep(0.0, 1.0, p.beat);
    vec2 stream = p.flat_at - vec2(0.0, up * (1.0 - p.lies));
    ivec3 mote = ivec3(floor(vec3(stream, dot(p.at, vec3(p.lies))) * 1.7)) + 512;
    float own = burn_hash(mote);
    float shines = pow(max(0.0, sin(p.clock * (3.0 + 5.0 * own) + own * 60.0)), 12.0)
        * step(0.25, own);
    float pixel = 1.7 * max(p.fine.x, p.fine.y);        // round, as long as the pixels can show it
    shines *= mix(1.0 - smoothstep(0.12, 0.42, length(fract(stream * 1.7) - 0.5)), 0.3,
                  smoothstep(0.3, 0.8, pixel));
    float beam = 0.5 + 0.5 * burn_noise(vec3(p.at.x * 0.7, p.at.y * 0.05 - p.clock, p.at.z * 0.7)
                                        + 64.0);
    float gold = p.drawn * beam + 0.16 * sin(3.14159265 * p.beat) * beam;
    return vec3(0.07, 0.035, 0.008) + vec3(1.0, 0.6, 0.17) * gold
        + vec3(0.7, 0.6, 0.32) * gold * gold
        + vec3(1.6, 1.4, 0.95) * shines + vec3(1.0, 0.75, 0.35) * p.rim * 0.7;
}

float flash_from_middle(float place) {      // of the way, 0 to 1; once in the beat
    float off = (2.0 * abs(place - 0.5) - 1.3 * u_scan_look.w + 0.15) * 7.0;
    return exp(-off * off) * step(0.001, u_scan_look.w) * step(u_scan_look.w, 0.999);
}
vec3 scan_blue(vec3 at, vec3 wall, float rim, float below, float place) {
    // Lines that run up through it, no finer than the pixels can show.
    float turn = at.y / u_scan.z * SCAN_LINES;
    float seen = 1.0 - smoothstep(0.25, 0.7, fwidth(turn));
    float lines = mix(0.5, smoothstep(0.35, 0.5, abs(fract(turn - u_scan.w * 1.5) - 0.5)), seen);
    // The walls' own pattern stays: windows and tiles can be told.
    float drawn = clamp(dot(wall, vec3(0.3, 0.6, 0.1)), 0.0, 1.0);
    // And a pulse runs up through it again and again, so it never stands still.
    float ahead = fract(at.y / u_scan.z / PULSE_WAY - u_scan.w / PULSE_SECONDS);
    float pulse = exp(-14.0 * (1.0 - ahead)) * smoothstep(0.0, 0.1, ahead);
    // Each height flickers until it is locked; then a flash runs from the middle to both ends.
    float locked = burn_hash(ivec3(int(at.y / u_scan.z / 2.0) + 512, int(u_scan.w * 24.0), 9));
    pulse += (locked - 0.4) * exp(-0.16 * below) + 1.6 * flash_from_middle(place);
    return vec3(0.01, 0.05, 0.1)
        + vec3(0.1, 0.56, 0.9) * drawn * (0.4 + 0.6 * lines + 0.7 * pulse)
        + vec3(0.03, 0.17, 0.27) * lines + vec3(0.06, 0.26, 0.38) * pulse
        + vec3(0.18, 0.62, 0.95) * rim;
}
vec4 hologram(vec3 at, vec3 wall, vec3 normal, vec3 to_eye) {
    int look = int(u_scan_look.x + 0.5);
    float along = scan_along(at);
    float above = (along - u_scan.x) / u_scan.z;        // in widths of the line of light
    float line = exp(-above * above * (above > 0.0 ? 0.9 : 3.0));
    vec3 light = SCAN_LIGHTS[look] * line;
    float rim = pow(1.0 - abs(dot(normal, to_eye)), 2.2);
    vec3 facing = abs(normal), units = at / u_scan.z;
    vec2 flat_at = facing.y > max(facing.x, facing.z) ? units.xz
        : facing.x > facing.z ? units.zy : units.xy;
    float drawn = clamp(dot(wall, vec3(0.3, 0.6, 0.1)), 0.0, 1.0);
    vec3 fine = fwidth(units);          // of the point: flat_at jumps from wall to wall
    vec2 flat_fine = facing.y > max(facing.x, facing.z) ? fine.xz
        : facing.x > facing.z ? fine.zy : fine.xy;
    float edge = (u_scan.y - along) / u_scan.z;
    Scanned p = Scanned(units, flat_at, flat_fine, drawn, smoothstep(0.03, 0.2, fwidth(drawn)),
                        rim, above, edge, above / max(above + edge, 1e-3),
                        smoothstep(0.6, 0.8, facing.y), u_scan.w, u_scan_look.w);
    if (above <= 0.0) return vec4(light, 0.0);          // it shines on what is real
    vec3 found = look == 1 ? scan_blueprint(p) : look == 2 ? scan_blocks(p, facing)
        : look == 3 ? scan_shield(p) : look == 4 ? scan_code(p) : look == 5 ? scan_faulty(p)
        : look == 6 ? scan_forged(p) : look == 7 ? scan_dust(p)
        : scan_blue(at, wall, rim, edge, p.place);
    found *= scan_form(normal);
    // The top of the scan glows while it rises.
    found += 0.85 * SCAN_LIGHTS[look] * exp(-edge * edge * 1.5);
    return vec4(found + light, 1.0);
}

uniform vec4 u_plan;            // a building as the games plan it (planned.rs): look, time, foot, half its height
uniform vec4 u_plan_more;       // half its longest side, clock, how bright what has no light is, 1 in Anno 117
uniform vec4 u_plan_color;
uniform sampler2D u_wind_noise; // cNoiseTex2 (noise01)
// Anno 117, functions_pbr.fxh DAMAGE_DIRT: brown and dull by the hit points that are gone.
uniform int u_has_dirt;         // the material takes it (cApplyDamageDirt)
uniform float u_damage;         // of the whole building: 0 whole, 1 no hit point left
uniform vec4 u_dirt;            // repeats a metre: from the sides, from above twice; how much more from above
uniform vec3 u_dirt_grows;      // from which damage to which, how strong
uniform vec3 u_dirt_color;      // linear
float damage_dirt(vec3 at, vec3 normal) {
    // The game divides each part of the normal by three times itself: every side weighs a third, and where a part is
    // zero nothing is laid on. Shipped so, kept so.
    if (normal.x == 0.0 || normal.y == 0.0 || normal.z == 0.0) return 0.0;
    float dirt = texture(u_wind_noise, vec2(at.x, -at.y) * u_dirt.x).b
               + texture(u_wind_noise, vec2(at.z, -at.y) * u_dirt.x).b
               + texture(u_wind_noise, at.xz * u_dirt.y).b
                 * texture(u_wind_noise, at.xz * u_dirt.z).b * u_dirt.w;
    float share = smoothstep(u_dirt_grows.x, u_dirt_grows.y, u_damage) * u_dirt_grows.z;
    return clamp(dirt / 3.0 * share, 0.0, 1.0);
}

float planned_ramp(float from, float top, float gone, float t) {
    return t < from ? 0.0 : t <= top ? (t - from) / (top - from) : 1.0 - clamp((t - top) / gone, 0.0, 1.0);
}
// psDiffuseHighlight (3) and psUpgrade (4) of ghost.fx: how strong the golden light is that wanders over the walls
// (Glow.a), how much brighter all is, and how much of it is there.
vec3 planned_effect(vec4 tex, vec3 wall) {
    if (u_plan.x < 2.5) return vec3(0.0, 1.0, u_plan_color.a);
    float t = u_plan.y;
    bool is_built = u_plan.x < 3.5;
    vec2 place = vec2(-v_world.x, v_world.z);       // the package root mirrors the game's x
    // Anno 117 samples the picture as sRGB for it (.._SRGB), Anno 1800 takes it as it is stored.
    vec3 shown = u_plan_more.w > 0.5 ? pow(max(tex.rgb, vec3(0.0)), vec3(SURFACE_STORED)) : tex.rgb;
    float light = 0.2 + dot(shown, vec3(0.33)) * 0.8;
    float up = clamp((v_world.y - u_plan.z) / (u_plan.w * 1.8), 0.0, 1.0);
    float high = pow(up, is_built ? 0.7 : 0.6);
    float noise = texture(u_wind_noise, place * (is_built ? 1.2 : 1.3)
                          + u_plan_more.y * (is_built ? 0.1 : 0.15)).a;
    if (is_built) {
        float progress = clamp(1.0 - t + noise * 0.05, 0.0, 1.0);
        float near = 1.0 - smoothstep(0.0, 0.5 * (1.5 - t), abs(progress - high));
        near *= pow(noise, 1.2);
        return vec3(progress * near * near * light * light * high * 3.0 * (1.0 - clamp(wall.y, 0.0, 1.0)),
                    1.0 + planned_ramp(0.5, 0.7, 0.3, t) * high * 12.0, 1.0);
    }
    float progress = t + noise * 0.05, off = abs(progress - high);
    float covers = progress < high ? 1.0 - smoothstep(0.0, 0.2, off) : 1.0;
    float near = (1.0 - smoothstep(0.0, 0.3, off)) * pow(noise, 1.4);
    return vec3(progress * near * near * light * light * 1.5,
                1.0 + planned_ramp(0.8, 0.85, 0.1, t) * up * 15.0, covers);
}
// ghost.fx, the same in both games: psDiffuse (1, 2), psDiffuseHighlight (3), psUpgrade (4) over the light.
// Its colour is mixed with what is behind it, as premultiplied alpha.
vec4 planned(vec3 lit, vec4 tex, vec3 wall) {
    if (u_plan.x > 4.5) {       // psGhostSolid(color, 0.2, true, false, 0.0, 0.0, false), Anno 1800 alone
        vec3 to_eye = normalize(transpose(mat3(u_view)) * normalize(v_view_dir));
        float rim = pow(abs(1.0 - dot(to_eye, normalize(wall))), 4.0) * (1.0 - 0.2) + 0.2;
        vec2 at = vec2(-v_world.x, v_world.y);          // the package root mirrors the game's x
        float cloud = (sin(u_plan_more.y + at.x * 2.0) * 0.5 + 0.5) * (sin(u_plan_more.y + at.y * 1.17) * 0.5 + 0.5);
        rim *= cloud * 0.05 + 0.03;
        return vec4(u_plan_color.rgb * 2.0 * u_plan_more.z, u_plan_color.a * rim * u_plan_color.a);
    }
    vec3 effect = planned_effect(tex, wall);
    float alpha = tex.a * effect.z;
    if (alpha < 0.01) discard;
    vec3 glow = vec3(1.0, 0.6, 0.1) * effect.x;
    vec3 color = (lit + glow * u_glow_brightness) * effect.y * u_plan_more.z;
    return vec4(color, alpha);
}

// What the picture shows of that light where no pass comes after this one: our curve. The curves of the games stand in
// the text of the last pass, read from the games (render/src/curves.rs).
vec3 displayed(vec3 light) {
    return agx_tonemap_srgb(light);
}

#ifdef PLANET
// model_planet_water.fx (Anno 1800), psDefault: the sea of the world map. What begins with SEA_ is written in that
// shader and read from it (files/src/planet_water.rs); the rest its material says.
// Written in the shader:
uniform float u_sea_AIR, u_sea_AMBIENT, u_sea_BACKWARDS, u_sea_CLOUD_BEND, u_sea_CLOUD_BRIGHTNESS, u_sea_CLOUD_GLOSS;
uniform float u_sea_CLOUD_GLOSS_LEAST, u_sea_CLOUD_MASK_POWER, u_sea_CLOUD_TIME, u_sea_DEEPEST, u_sea_FOAM_BRIGHTNESS;
uniform float u_sea_FOAM_NOISE, u_sea_FOAM_POWER, u_sea_FOAM_TILES, u_sea_FRESNEL, u_sea_FRESNEL_POWER, u_sea_GROUND;
uniform float u_sea_HALO, u_sea_HALO_B, u_sea_HALO_G, u_sea_HALO_R, u_sea_HALO_SHARP, u_sea_INNER, u_sea_NIGHT;
uniform float u_sea_SHADE, u_sea_SHADE_LEAST, u_sea_SHALLOW, u_sea_SHALLOW_POWER, u_sea_SHARP_LEAST, u_sea_SHARP_MOST;
uniform float u_sea_SHARP_POWER, u_sea_SPEED_A, u_sea_SPEED_B, u_sea_SPEED_C, u_sea_SPEED_PART, u_sea_SPREAD;
uniform float u_sea_STEEP, u_sea_SUN_LEAST, u_sea_SUN_MOST, u_sea_SUN_PART, u_sea_SUN_POWER, u_sea_TINT_B;
uniform float u_sea_TINT_G, u_sea_TINT_R;
// Said by the material:
uniform float u_sea_CloudReflectParallax, u_sea_CloudSpeed, u_sea_CloudTexScale, u_sea_FoamDistortIntensity;
uniform float u_sea_FoamDistortSpeed, u_sea_FoamTiling, u_sea_GlossinessFactor, u_sea_Opacity, u_sea_ShallowFade;
uniform float u_sea_WaveAngle, u_sea_WaveHeightA, u_sea_WaveHeightB, u_sea_WaveHeightC, u_sea_WaveScaleA;
uniform float u_sea_WaveScaleB, u_sea_WaveScaleC, u_sea_WaveSpeed, u_sea_WaveStretch, u_sea_WaveTotalHeight;
uniform float u_sea_WaveTotalScale;
uniform vec2 u_sea_samples[8];      // shaderAAOffsets
uniform int u_sea_count;            // SHADER_AA_SAMPLES
uniform ivec3 u_sea_has;            // ground, its normal, clouds
uniform ivec3 u_sea_ways;           // waves; the air is mirrored; foam
uniform vec4 u_sea_sun;             // MANUAL_SUN_SPEC_ENABLED: where from, w 1; else the light's own
uniform vec3 u_sea_diffuse, u_sea_horizon, u_sea_zenith;
// The pictures lie in units that only other versions read (usual.rs); the ground's in those of every material.
uniform sampler2D u_water_flow_map, u_water_foam_tex, u_water_noise_tex, u_splat_n_r, u_splat_n_g;
#define u_sea_clouds u_water_flow_map
#define u_sea_foam_mask u_water_foam_tex
#define u_sea_foam_tile u_water_noise_tex
#define u_sea_waves u_splat_n_r
#define u_sea_noise u_splat_n_g
uniform int u_water_has_depth;
uniform sampler2D u_water_depth;    // of all that is solid
uniform mat4 u_inv_view_proj;

// The light and how much of it covers what is below.
vec4 planet(vec3 point, vec3 way_up, vec3 to_eye, vec3 to_sun, vec2 laid) {
    vec3 sun = u_sun_col, ambient = u_lgt_ambient * u_sea_AMBIENT;
    mat3 frame = tangent_frame(way_up, point, laid);
    // Its rows are along, up, across; ours are along, across, up.
    mat3 turned = mat3(frame[0], frame[2], frame[1]);

    vec3 ground = vec3(u_sea_GROUND);
    if (u_sea_has.x == 1) ground = pow(max(texture(u_tex, laid).rgb, vec3(0.0)), vec3(SURFACE_STORED));
    ground *= u_sea_diffuse;
    vec3 ground_way = vec3(0.0, 1.0, 0.0);
    float gloss = 1.0;
    if (u_sea_has.y == 1) {
        vec4 seen = texture(u_normal_map, laid);
        ground_way.xy = seen.xy * 2.0 - 1.0;
        // The game writes the rest into the third one, not the second: as shipped.
        ground_way.z = sqrt(1.0 - clamp(dot(ground_way.xy, ground_way.xy), 0.0, 1.0));
        gloss = seen.a;
    }
    ground_way = normalize(turned * ground_way);
    gloss = clamp(gloss * u_sea_GlossinessFactor, 0.0, 1.0);

    vec3 waves[8];
    for (int i = 0; i < 8; ++i) waves[i] = vec3(0.0, 1.0, 0.0);
    if (u_sea_ways.x == 1) {
        float angle = u_sea_WaveAngle / 360.0 * 2.0 * 3.14159265;
        vec2 own = vec2(cos(angle) * laid.x - sin(angle) * laid.y, sin(angle) * laid.x + cos(angle) * laid.y);
        vec2 grown = u_sea_WaveTotalScale * vec2(u_sea_WaveStretch, 1.0);
        vec2 a = u_sea_WaveScaleA * grown, b = u_sea_WaveScaleB * grown, c = u_sea_WaveScaleC * grown;
        float moved = u_sea_WaveSpeed / u_sea_SPEED_PART * u_sea_WaveTotalScale * u_time;
        vec2 at_a = own * a + vec2(u_sea_SPEED_A * moved, 0.0);
        vec2 at_back = (own * a - vec2(u_sea_SPEED_A * moved, 0.0)) * u_sea_BACKWARDS;
        vec2 at_b = own * b + vec2(u_sea_SPEED_B * moved, 0.0);
        vec2 at_c = own * c + vec2(u_sea_SPEED_C * moved, 0.0);
        vec2 dx = dFdx(own), dy = dFdy(own);
        for (int i = 0; i < u_sea_count; ++i) {
            vec2 off = (u_sea_samples[i].x * dx + u_sea_samples[i].y * dy) * u_sea_SPREAD;
            vec2 steep = (textureGrad(u_sea_waves, fract(at_a) + off * a, dx * a, dy * a).rg
                        + textureGrad(u_sea_waves, fract(at_back) + off * a, dx * a, dy * a).rg) * u_sea_WaveHeightA
                       + textureGrad(u_sea_waves, fract(at_b) + off * b, dx * b, dy * b).rg * u_sea_WaveHeightB
                       + textureGrad(u_sea_waves, fract(at_c) + off * c, dx * c, dy * c).rg * u_sea_WaveHeightC;
            steep *= u_sea_WaveTotalHeight * u_sea_STEEP;
            steep.x *= u_sea_WaveStretch;
            waves[i] = normalize(vec3(steep.x, 1.0, steep.y));
        }
    }
    vec3 ways[8];
    for (int i = 0; i < u_sea_count; ++i) ways[i] = normalize(turned * waves[i]);

    float shadow = shadow_pcf(point, u_shadow_radius) * u_sea_SHADE + u_sea_SHADE_LEAST;
    float slant = 1.0 - clamp(dot(ways[0], to_eye), 0.0, 1.0);
    float fresnel = mix(u_sea_FRESNEL, 1.0, pow(slant, u_sea_FRESNEL_POWER));
    vec3 light = mix(ambient, sun, clamp(dot(ground_way, to_sun), 0.0, 1.0) * shadow)
               * (1.0 - fresnel) * ground * 3.14159265;

    float clear = 1.0;
    if (u_sea_has.z == 1) {
        vec3 eye = normalize(to_eye * turned);
        vec2 at = laid * u_sea_CloudTexScale;
        at.x += u_sea_CloudSpeed * u_time * u_sea_CLOUD_TIME;
        at -= eye.xz / eye.y * u_sea_CloudReflectParallax;
        vec3 clouds = vec3(0.0);
        for (int i = 0; i < u_sea_count; ++i) {
            at += waves[i].xz * u_sea_CLOUD_BEND;
            clouds += texture(u_sea_clouds, at).rgb;
        }
        clouds /= float(u_sea_count);
        light += clouds * fresnel * u_sea_CLOUD_BRIGHTNESS;
        clear = pow(max(1.0 - clouds.r, 0.0), u_sea_CLOUD_MASK_POWER);
        gloss *= clear * u_sea_CLOUD_GLOSS + u_sea_CLOUD_GLOSS_LEAST;
    }

    float sharp = mix(u_sea_SHARP_LEAST, u_sea_SHARP_MOST, pow(gloss, u_sea_SHARP_POWER));
    float strong = mix(u_sea_SUN_LEAST, u_sea_SUN_MOST, pow(gloss, u_sea_SUN_POWER));
    vec3 from = u_sea_sun.w > 0.5 ? u_sea_sun.xyz : to_sun;
    vec3 half_way = normalize(from + to_eye), shine = vec3(0.0);
    vec3 one = sun * fresnel * strong * u_sea_SUN_PART;
    for (int i = 0; i < u_sea_count; ++i) {
        shine += one * pow(clamp(dot(ways[i], half_way), 0.0, 1.0), sharp)
               * vec3(u_sea_TINT_R, u_sea_TINT_G, u_sea_TINT_B);
        vec3 inner = normalize(mix(ways[i], way_up, u_sea_INNER));
        shine += one * pow(clamp(dot(inner, half_way), 0.0, 1.0), sharp);
    }
    light += shine / (float(u_sea_count) * 2.0) * min(shadow, clear);
    light += sun * pow(clamp(dot(ways[0], half_way), 0.0, 1.0), u_sea_HALO_SHARP) * fresnel * u_sea_HALO
           * shadow * vec3(u_sea_HALO_R, u_sea_HALO_G, u_sea_HALO_B);

    if (u_sea_ways.y == 1) {
        vec3 air = vec3(0.0);
        for (int i = 0; i < u_sea_count; ++i) {
            // reflect(normal, view) and not the other way round: as shipped.
            air += mix(u_sea_zenith, u_sea_horizon, dot(reflect(ways[i], to_eye), ways[i])) * fresnel * u_sea_AIR;
        }
        light += air / float(u_sea_count) * shadow;
    }
    if (u_sea_ways.z == 1) {
        float tiles = u_sea_FoamTiling * u_sea_FOAM_TILES;
        vec2 bent = texture(u_sea_noise, laid * tiles * u_sea_FOAM_NOISE + u_time * u_sea_FoamDistortSpeed).rg;
        float seen = texture(u_sea_foam_tile, laid * tiles + bent * u_sea_FoamDistortIntensity).r;
        vec3 foam = mix(ambient, sun, clamp(dot(way_up, to_sun), 0.0, 1.0) * shadow) * u_sea_FOAM_BRIGHTNESS;
        light = mix(light, foam, texture(u_sea_foam_mask, laid).r * pow(max(seen, 0.0), u_sea_FOAM_POWER));
    }
    light *= clamp(u_day_ratio + u_sea_NIGHT, 0.0, 1.0);

    float cover = u_sea_Opacity;
    if (u_water_has_depth == 1) {
        vec2 screen = gl_FragCoord.xy / vec2(textureSize(u_water_depth, 0));
        float depth = min(u_sea_DEEPEST, texelFetch(u_water_depth, ivec2(gl_FragCoord.xy), 0).r);
        vec4 below = u_inv_view_proj * vec4(vec3(screen, depth) * 2.0 - 1.0, 1.0);
        float deep = length(below.xyz / below.w - point) * u_sea_SHALLOW * u_sea_ShallowFade;
        cover *= pow(clamp(deep, 0.0, 1.0), u_sea_SHALLOW_POWER);
    }
    return vec4(light, cover);
}

// model_planet.fx, psPlanet: the sheet of clouds over the same map. Its planet itself is switched off in that source.
// CLOSE: its shadow on the land is not drawn: the game keeps it off the sea by a stencil, which this picture lacks.
uniform int u_is_sheet;             // 1: the clouds, 0: the sea
uniform int u_sheet_steps;          // NUM_CLOUD_LIGHTING_SAMPLES
uniform vec2 u_sheet_laid;          // cTexCoordScale times cTexCoordRatio, cTexCoordScale
uniform vec2 u_sheet_moves;         // cCloudMovementSpeed, cCloudAnimationSpeed
uniform vec4 u_sheet_light;         // cCloudLightingDepth and ...Falloff, cMaxCloudLightingPuffyness and its falloff
uniform vec2 u_sheet_bright;        // cCloudLightingIntensity, cOpacity
uniform vec3 u_sheet_tint;          // cCloudTintColor
uniform float u_sheet_MOVED, u_sheet_ANIMATED, u_sheet_LIFTED, u_sheet_PUFFY, u_sheet_NIGHT;

vec4 cloud_sheet(vec3 point, vec3 way_up, vec3 to_eye, vec3 to_sun, vec2 places) {
    vec2 laid = places * u_sheet_laid;
    vec2 dx = dFdx(laid), dy = dFdy(laid), wide = abs(dx) + abs(dy);
    mat3 frame = tangent_frame(way_up, point, laid);
    // Away from the eye and from the sun, along the sheet.
    vec2 looks = -vec2(dot(to_eye, frame[0]), dot(to_eye, frame[1]));
    vec2 shines = -vec2(dot(to_sun, frame[0]), dot(to_sun, frame[1]));
    // Each of the four pictures has its turn, a quarter of the round after the one before.
    float moment = fract(u_time * u_sheet_ANIMATED * u_sheet_moves.y);
    vec4 away = abs(fract(vec4(moment) - vec4(0.0, 0.25, 0.5, 0.75) + 0.5) - 0.5);
    vec4 there = max(1.0 - 4.0 * away, 0.0);

    vec2 at = laid + vec2(u_time * u_sheet_moves.x * u_sheet_MOVED, 0.0) - looks * u_sheet_LIFTED;
    float light = 1.0, size = u_sheet_light.z * u_sheet_PUFFY;
    float own = dot(textureGrad(u_sea_clouds, at, dx * size, dy * size), there);
    for (int i = u_sheet_steps - 1; i >= 0; --i) {
        vec2 nearer = at - shines * wide * float(i) * u_sheet_light.x;
        if (textureGrad(u_sea_clouds, nearer, dx * size, dy * size).r >= own) light *= u_sheet_light.y;
        size *= u_sheet_light.w;
    }
    float cloud = texture(u_sea_clouds, at).r, lit = clamp(dot(way_up, to_sun), 0.0, 1.0);
    vec3 shade = cloud * u_sheet_tint * u_lgt_ambient * cloud * (1.0 - lit);
    vec3 sunny = cloud * u_sheet_tint + cloud * light * u_sun_col * u_sheet_bright.x;
    vec3 shown = mix(shade, sunny, cloud * lit) * clamp(u_day_ratio + u_sheet_NIGHT, 0.0, 1.0);
    return vec4(shown, cloud * u_sheet_bright.y);
}
#endif

// Holes by a pattern are cut last (`main`): behind a discard the slopes of a texture are undefined for the
// dots beside it, and leaves would fall under their limit.
bool g_hole = false;
#ifdef BURNT
// The holes that damage burns into a model of Anno 1800: functions_damage.fxh, the shipped text (burnt.rs)
in vec3 v_rest_at;                      // where it is, and the way to the eye, before anything moved it
in vec3 v_rest_way;
uniform int u_burnt;                    // its row, from 1
uniform sampler2D u_burnt_rows;
uniform sampler3D u_burnt_cells;        // cVoxelTex of all of them
uniform sampler3D u_burnt_noise;        // cNoiseTex3D
uniform sampler2DArray u_burnt_inside;  // cDamageInteriorDiffTex
@BURNT_FUNCTIONS@
#endif
#ifdef FALLS
// A building while it is taken away: ghost.fx, the shipped text (collapse.rs)
@FALL_FUNCTIONS@
const bool IS_FALLING = true;
#else
const bool IS_FALLING = false;
#endif
void drawn() {
    // A faded piece of the exploded view; clicks go through it.
    if (other_chunk() || u_pick == 1 && v_ghost > 0.5) discard;
    if (u_pick != 1 && ghosted()) g_hole = true;
    if (beside_hole(v_world) < 0.0) discard;
    // decal_pbr.fx 634: it paints no colour, only its normal counts, for the light of what lies below.
    if (u_leaves_below.y > 0.0 && u_bends_light == 0) discard;
    if (u_bends_light == 1 && (u_linear_out == 0 || u_game_light == 0)) discard;
    // The hologram build-up; lines like the markers are no part of the model.
    if ((u_flat < 0.0 || u_slice_edge > 0.0) && not_yet(v_world)) discard;
    if (u_mode == 2 && u_flat < 0.0 && still_scan(v_world)) discard;
    // A half shown mesh is dithered; a decal blends by its alpha instead.
    float whole = opacity() * (1.0 - u_thin.y);
    // CLOSE: a cloth is mixed in the game (cloth.fx psClothTransparent), here it gets holes too.
    if (u_object_gone > 0.0 && u_has_holes != 0) {
        // Anno 117: the least of both alphas counts, and it has four bits (model_base.fxh UnpackModelAlpha),
        // that of cloth three (cloth.fx GetObjectColor).
        float bits = u_has_holes == 2 ? 7.0 : 15.0;
        whole = floor(floor(min(whole, 1.0 - u_object_gone) * 255.0 + 0.5) / (256.0 / (bits + 1.0))) / bits;
    }
    if (u_half_there != 0) {
        // Anno 1800: four bits of the alpha are left (0x141caad82, GetObjectColor of model_base.fxh:98).
        whole = floor(floor(whole * 255.0 + 0.5) / 16.0) / 15.0;
        if (u_kind == 0 && u_mode != 2 && (whole < 1.0) == (u_half_there == 1)) discard;
    } else if (u_kind != 3 && whole < 1.0 && whole < fract(dot(gl_FragCoord.xy, u_dither))) g_hole = true;
    water_mark = vec4(u_kind == 1 ? 1.0 : 0.0);
    vec3 v_home = v_world - v_apart;
    if (in_open_hole()) discard;
    // model_common.fxh:820-834: normal-map-free geometric normal and the
    // tangent frame (screen-space derivatives), built before any texture
    // sampling so the parallax UV offset applies to the whole material.
    vec3 geometric = normalize(cross(dFdx(v_world), dFdy(v_world)));
    if (dot(v_normal, v_normal) > 0.25) {
        vec3 smooth_n = normalize(v_normal);
        if (u_normal_flip == 0)
            geometric = dot(smooth_n, geometric) < 0.0 ? -smooth_n : smooth_n;
        else
            geometric = u_normal_flip == 2 && !gl_FrontFacing ? -smooth_n : smooth_n;
    }
    vec2 laid = v_uv;
    if (u_world_tiled.x > 0) {   // the game's x runs the other way
        vec2 at = vec2(-v_home.x, v_home.z);
        laid = (u_world_tiled.x > 1 ? vec2(at.x + at.y, at.y - at.x) : vec2(at.x, -at.y))
            / u_world_scale;
    }
    vec2 grown = u_world_tiled.y > 0 ? v_uv : laid;  // what the steps of a pixel are taken from
    mat3 tbn = tangent_frame(geometric, v_world, laid);
    vec2 uv = laid;
    float self_shadow = 1.0;    // the parallax mapping's, then a window's
    if (u_has_parallax == 1) {
        // model_pbr.fx:76-105 + functions_parallax.fxh ParallaxOcclusionMapping.
        // Camera distance fade, then cParallaxScale. 1800 fades over 16
        // units up to 60; 117 writes 60 - dist / 16. The exe fades decals over
        // 16 up to 60 in both games: 0x141cd0b66, 0x1424debb5 (there by one
        // distance for the whole decal; here by each dot's: CLOSE).
        vec3 to_cam_ws = normalize(transpose(mat3(u_view)) * normalize(v_view_dir));
        vec3 to_cam_ts = normalize(parallax_direction(to_cam_ws, tbn, false));
        float fade = u_parallax_wrap == 1 && u_uv_direction_on == 0
            ? u_parallax_fade.x - length(v_pos) / u_parallax_fade.y
            : (u_parallax_fade.x - length(v_pos)) / u_parallax_fade.y;
        float pscale = clamp(fade, 0.0, 1.0) * u_parallax_scale;
        if (pscale > 0.0 && abs(to_cam_ts.z) > 1e-4) {
            // Engine ViewTS = point - camera, expressed in tangent space.
            vec3 viewTS = -to_cam_ts;
            float samples = u_parallax_samples.y * pscale;
            if (u_parallax_wrap == 1) samples = max(u_parallax_samples.y, samples);
            float viewFactor = max(-viewTS.z, 0.0);
            viewFactor *= viewFactor;
            int numSamples = int(mix(samples, u_parallax_samples.x, viewFactor));
            float stepSize = 1.0 / float(max(1, numSamples));
            vec2 maxOffset = (-viewTS.xy / viewTS.z) * (pscale * SURFACE_RELIEF_RANGE);
            float curHeight = 1.0;
            float curHeightSample = 1.0;
            float lastHeightSample = 1.0;
            vec2 curOffset = -maxOffset * 0.5;
            vec2 lastOffset = curOffset;
            vec2 uv_dx = dFdx(grown);
            vec2 uv_dy = dFdy(grown);
            int curSample = 0;
            while (curSample < numSamples) {
                curHeightSample = textureGrad(
                    u_height_fade, height_uv(laid + curOffset),
                    uv_dx, uv_dy).r;
                if (curHeightSample > curHeight) {
                    float delta1 = curHeightSample - curHeight;
                    float delta2 = (curHeight + stepSize) - lastHeightSample;
                    float ratio = delta1 / max(delta1 + delta2, 1e-6);
                    curOffset = mix(curOffset, lastOffset, ratio);
                    break;
                }
                lastOffset = curOffset;
                lastHeightSample = curHeightSample;
                curHeight -= stepSize;
                curOffset += stepSize * maxOffset;
                ++curSample;
            }
            uv = laid + curOffset;
            if (u_parallax_self_shadow == 1) {
                // model_pbr.fx:89-100 + functions_parallax.fxh
                // ParallaxSelfShadowing (lightWS = -cLgtDirection = sun_dir).
                vec3 light_src = normalize(u_sun_dir);
                vec3 light_ts = parallax_direction(light_src, tbn, true);
                light_ts.z = max(light_ts.z * SURFACE_RELIEF_SUN, SURFACE_RELIEF_SUN_LEAST);
                light_ts = normalize(light_ts);
                if (light_ts.z > 0.0) {
                    float ssSamples = u_parallax_samples.w * pscale;
                    if (u_parallax_wrap == 1) ssSamples = min(u_parallax_samples.w, ssSamples);
                    float ssFactor = light_ts.z * light_ts.z;
                    int ssN = max(1, int(mix(ssSamples, u_parallax_samples.z, ssFactor)));
                    float ssHeight = textureGrad(
                        u_height_fade, height_uv(uv),
                        uv_dx, uv_dy).r;
                    float ssRange = 1.0 - ssHeight;
                    float ssStep = ssRange / float(ssN);
                    vec2 ssTexStep = (light_ts.xy / light_ts.z)
                                   * (pscale * SURFACE_RELIEF_RANGE) / float(ssN);
                    vec2 ssCoord = uv + ssTexStep;
                    float ssCur = ssHeight + ssStep;
                    float ss = 0.0;
                    for (int i = 0; i < ssN; ++i) {
                        float sampleH = textureGrad(
                            u_height_fade, height_uv(ssCoord),
                            uv_dx, uv_dy).r;
                        if (sampleH > ssCur) {
                            float newSS = (sampleH - ssCur)
                                        * (1.0 - float(i + 1) / float(ssN));
                            ss = max(ss, newSS);
                        }
                        ssCur += ssStep;
                        ssCoord += ssTexStep;
                    }
                    ss = 1.0 - ss * SURFACE_RELIEF_SHADOW;
                    ss *= ss * ss;
                    self_shadow = clamp(ss, 0.0, 1.0);
                }
            }
        }
    }
    // 117 model_common.fxh GetDiffuseColor: smaller gradients, sharper mip level.
#ifdef FILM
    vec3 film_glow;
    vec4 film = film_seen(v_uv, film_glow);
    if (film.a < u_film_use.x) discard;
    vec4 tex = vec4(pow(film.rgb, vec3(1.0 / SURFACE_STORED)), u_film_use.y > 0.0 ? film.a : 1.0);
#else
    vec4 tex = u_color_detail == 1.0 && u_world_tiled.y == 0 ? texture(u_tex, uv)
        : textureGrad(u_tex, uv, dFdx(grown) * u_color_detail, dFdy(grown) * u_color_detail);
#endif
    vec4 c = tex * u_factor;
    // cloth.fx of both games, AddDamageRGB and AddDamageAlpha: a torn cloth is darker and has holes.
    float untorn = 1.0;
    if (u_cloth_damage > 0.0 && u_cloth_tears.y > 0.0) {
        untorn = clamp(tex.a, 0.0, u_cloth_damage + u_cloth_tears.x) / (u_cloth_damage + u_cloth_tears.y);
        untorn = clamp(untorn - u_cloth_tears.z, 0.0, 1.0);
        c.a *= 1.0 - clamp(u_cloth_damage - u_alpha_cutoff - u_cloth_tears.w, 0.0, 1.0);
    }
    c.rgb = broken(c.rgb);
    if (u_cam_dep_alpha == 1 && v_color_leaf > 0.0) {
        // functions_vegetation.fxh:28 ComputeCameraAngleDependentAlpha:
        // hide foliage triangles seen almost edge-on; the subtrahend scales
        // with the C4b R leaf mask (trunk 0 is never affected).
        vec3 cam_vec = u_proj[3][3] > 0.5 ? normalize(v_view_dir) : normalize(-v_pos);
        vec3 fn_vec = cross(dFdx(v_pos), dFdy(v_pos));
        float fn_len = length(fn_vec);
        float ndotv = fn_len > 1e-12 ? abs(dot(fn_vec / fn_len, cam_vec)) : 1.0;
        // LinearStep(0.30, 0.10, ndotv): 1 at <= 0.10, 0 at >= 0.30.
        float cam_dep = clamp((ndotv - SURFACE_VANISHES_FROM)
                      / (SURFACE_VANISHES_TO - SURFACE_VANISHES_FROM), 0.0, 1.0)
                      * v_color_leaf;
        c.a = max(0.0, c.a - cam_dep);
    }
    if (u_edge_alpha.x > 0.0 && u_mode == 1 && v_color_leaf > 0.0) {
        // prop_plant.fx:573: AlphaTest(alpha * ComputeCameraAngleDependentAlpha, ref * 0.25).
        vec3 to_eye = u_proj[3][3] > 0.5 ? normalize(v_view_dir) : normalize(-v_pos);
        vec3 face = cross(dFdx(v_pos), dFdy(v_pos));
        float edge = abs(dot(face, to_eye)) / max(length(face), 1e-20);
        if (c.a * pow(edge, u_edge_alpha.y * v_color_leaf) < u_edge_alpha.x) discard;
    }
    if (u_pick == 1) {
        if (u_mode == 1 && c.a < hole_below()) discard;
        if (u_mode == 2 && u_kind != 1 && c.a < 0.02) discard;
        frag = vec4(u_pick_color.rg, float(v_piece & 255) / 255.0, float(v_piece >> 8) / 255.0);
        return;
    }
    if (u_flat >= 0.0) {
        if (u_slice_edge > 0.0 && u_scan.z > 0.0) {
            if (u_mode == 1 && c.a < hole_below()) discard;
            frag = hologram(v_world, c.rgb, normalize(v_normal),
                            normalize(transpose(mat3(u_view)) * normalize(v_view_dir)));
            water_mark = vec4(0.0);
            if (max(frag.r, max(frag.g, frag.b)) < 0.002) discard;
            if (u_linear_out == 1) frag = scene_light(frag);
            if (u_mode == 2 && u_kind != 1) {       // the soft edges of the ground stay
                float fade = u_has_alpha_fade == 0 ? 1.0 : texture(u_alpha_fade, uv).g;
                frag *= clamp(c.a * fade, 0.0, 1.0) * (u_kind == 3 ? opacity() : 1.0);
            }
            return;
        }
        if (u_slice_edge > 0.0) {
            float inside = min(dot(u_slice, vec4(v_world, 1.0)), beside_hole(v_world));
            float pixel = fwidth(inside);
            if (u_mode == 1 && c.a < hole_below()) discard;
            if (u_burn.z > 0.0) {
                frag = burning(v_world, c.rgb, inside, pixel);
                if (frag == vec4(0.0)) discard;         // most of the picture
                if (u_linear_out == 1) frag = scene_light(frag);
                return;
            }
            if (inside > u_slice_edge * pixel) discard;
        }
        frag = vec4(u_flat_color, 1.0);
        return;
    }
    if (u_mode == 1 && c.a < hole_below() && u_plan.x < 0.5 && !IS_FALLING) discard;
#if defined(GL_ARB_sample_shading)
    if (u_mode == 1 && u_plan.x < 0.5 && !IS_FALLING && u_soft_alpha.y > 0.0 && gl_NumSamples > 1) {
        // functions.fxh:824 SoftwareAlphaToCoverage of lerp(cAlphaRef, alpha, 2) within 0 to 1.
        float shown = clamp(mix(u_soft_alpha.x, c.a, u_soft_alpha.y), 0.0, 1.0);
        if (shown <= 0.0) discard;
        int covered = 0;
        for (int i = 0; i < gl_NumSamples; ++i) {
            if (shown > float(i) / float(gl_NumSamples)) covered |= 1 << i;
        }
        gl_SampleMask[0] &= covered;    // ghosted() has set it
    }
#endif
#ifdef BURNT
    burns_through();
#endif
    // @DEPTH_ALONE@
    if (u_face_orient == 2) {
        // The viewer's own: what the style check found of the material. Its picture stays to be seen in grey.
        // Grass has no normal.
        float turned = dot(v_normal, v_normal) > 0.0 ? abs(dot(normalize(v_normal), normalize(v_view_dir))) : 1.0;
        vec4 picture = texture(u_tex, uv);
        float shade = 0.55 + 0.45 * turned;
        shade *= 0.6 + 0.8 * sqrt(clamp(dot(picture.rgb, vec3(0.2126, 0.7152, 0.0722)), 0.0, 1.0));
        vec3 base = u_verdict == 1 ? vec3(0.55, 0.62, 0.52)
            : u_verdict == 2 ? vec3(0.16, 0.42, 0.95)
            : u_verdict == 3 ? vec3(1.0, 0.45, 0.08) : vec3(0.24);
        frag = vec4(base * shade, u_kind == 3 ? picture.a : 1.0);
        return;
    }
    if (u_face_orient == 1) {
        // Blender's Face Orientation overlay: the side the triangle winding
        // faces is blue, its back is red.  Shade lightly so shape still reads.
        vec3 n = normalize(v_normal);
        float shade = 0.55 + 0.45 * abs(dot(n, normalize(v_view_dir)));
        vec3 base = u_kind == 3 ? vec3(0.42)        // a flat floor or decal: seen from both sides
            : gl_FrontFacing ? vec3(0.19, 0.33, 0.83) : vec3(0.85, 0.16, 0.16);
        frag = vec4(base * shade, 1.0);
        return;
    }

    // 117 MATERIAL_BLEND_ENABLED (model_common.fxh:670-681,
    // functions_pbr.fxh GetMaterialBlendFactor): VertexColor.a plus
    // cMaterialBlendModifier, optionally sharpened by 1 - cHeightMap.r.
    float material_blend_factor = 0.0;
    if (u_material_blend == 1) {
        material_blend_factor = clamp(v_color_alpha + u_material_blend_modifier,
                                      0.0, 1.0);
        if (u_material_blend_height == 1) {
            float height_sample = 1.0 - clamp(texture(u_height_fade, uv).r, 0.0, 1.0);
            material_blend_factor = clamp(
                SURFACE_BLEND_SHARP * (height_sample - 1.0)
                + (SURFACE_BLEND_SHARP + 1.0) * material_blend_factor,
                0.0, 1.0);
        }
    }

    // Decode sRGB albedo to linear light space (matching Blender EEVEE), then
    // tint: model_common.fxh:325/385 and prop_plant.fx multiply cDiffuseColor
    // (u_factor) after GammaToLinear, as glTF's baseColorFactor is linear too.
    vec3 tint = v_wind_tint.a > 0.0 ? u_factor.rgb * v_wind_tint.rgb : vec3(1.0);
    vec3 raw_diffuse = pow(max(tex.rgb, vec3(0.0)), vec3(SURFACE_STORED));
    if (u_material_blend == 1) {
        vec3 second_diffuse = pow(max(texture(u_second_diffuse, uv).rgb,
                                      vec3(0.0)), vec3(SURFACE_STORED));
        raw_diffuse = mix(raw_diffuse, second_diffuse, material_blend_factor);
    }
    if (u_sun_spot.y > 0.0) {
        float facing_sun = clamp(dot(v_normal, normalize(u_sun_dir)), 0.0, 1.0);
        float spot = pow(facing_sun, u_sun_spot.y) * u_sun_spot.x;
        raw_diffuse = clamp(raw_diffuse * (1.0 + spot), 0.0, 1.0);
    }
    vec3 albedo = raw_diffuse * tint * v_wind_boost;
#ifdef STONE

    vec3 stone_normal, stone_own_normal;
    float stone_gloss;
    vec2 stone_frost;
    {
        vec3 side = vec3(u_stone_side, 1.0, 1.0);
        stone_own_normal = geometric * side;
        stone_surface(StoneInput(ivec4(gl_FragCoord), v_uv, v_home * side, stone_own_normal,
                                 tbn[0] * side, tbn[1] * side),
                      (v_home - transpose(mat3(u_view)) * v_pos) * side,
                      albedo, stone_normal, stone_gloss, stone_frost);
        albedo *= tint;
    }
#endif
    // model_common.fxh:466: Glow.rgb is the raw linear diffuse (before
    // cDiffuseColor; dye still tints it at :552), multiplied by cEmissiveColor.
    vec3 glow_color = raw_diffuse;

    // SPLAT_MAP_ENABLED grounds (model_common.fxh GetSplatMapShading): up to
    // four tiled textures blended by the splat map's RGBA, the weights sharpened
    // by each texture's alpha; cSplatMixAlbedo uses the model's diffuse as a
    // grey tint instead of replacing it.  The engine linearises every colour
    // texture in the shader (defines.fxh MANUAL_SRGB_TEXTURE_CONVERSION_IN_SHADER,
    // pow 2.2 on RGB, alpha raw), so the tint is 2 x the *linear* diffuse red.
#ifdef GROUND
    bool has_splat_map = false;
    vec3 splat_normal_ts = vec3(0.0, 0.0, 1.0);
    float splat_gloss = 0.0;
    if (u_has_splat == 1) {
        vec4 weights = clamp(texture(u_splat_map, uv), 0.0, 1.0) * u_splat_enabled;
        // PositionWS.xz * (1, -1); the game's x runs the other way here.
        vec2 tile_uv = u_splat_world == 1 ? -v_home.xz : uv;
        vec4 layer_r = texture(u_splat_r, tile_uv * u_splat_tiling.x);
        vec4 layer_g = texture(u_splat_g, tile_uv * u_splat_tiling.y);
        vec4 layer_b = texture(u_splat_b, tile_uv * u_splat_tiling.z);
        vec4 layer_a = texture(u_splat_a, tile_uv * u_splat_tiling.w);
        vec4 sharpness = max(vec4(layer_r.a, layer_g.a, layer_b.a, layer_a.a), vec4(SURFACE_SPLAT_LEAST));
        weights = pow(weights, SURFACE_SPLAT_SHARP * sharpness);
        float total = weights.r + weights.g + weights.b + weights.a;
        vec3 splat_albedo = vec3(SURFACE_SPLAT_NONE);
        if (total > SURFACE_SPLAT_ANY) {
            splat_albedo = (pow(layer_r.rgb, vec3(SURFACE_STORED)) * weights.r
                          + pow(layer_g.rgb, vec3(SURFACE_STORED)) * weights.g
                          + pow(layer_b.rgb, vec3(SURFACE_STORED)) * weights.b
                          + pow(layer_a.rgb, vec3(SURFACE_STORED)) * weights.a) / total;
        }
        albedo = u_splat_mix == 1
            ? clamp(splat_albedo * (SURFACE_SPLAT_TINT * albedo.r), 0.0, 1.0)
            : splat_albedo;
        // GetSplatMapShading normals: each layer's normal map (XY in RG,
        // Z rebuilt, gloss in alpha) weighted by the sharpened weights;
        // world-tiled splats are sampled with V flipped and flip normal.y
        // back (:1343-1348).
        vec3 n_acc = vec3(0.0);
        float g_acc = 0.0;
        if (u_splat_normal_enabled.x > 0.5) {
            vec4 nr = texture(u_splat_n_r, tile_uv * u_splat_tiling.x);
            vec3 n = vec3(nr.rg * 2.0 - 1.0, 0.0);
            n.z = sqrt(max(0.0, 1.0 - dot(n.xy, n.xy)));
            n_acc += n * weights.r; g_acc += nr.a * weights.r;
        } else { n_acc += vec3(0.0, 0.0, 1.0) * weights.r; }
        if (u_splat_normal_enabled.y > 0.5) {
            vec4 ng = texture(u_splat_n_g, tile_uv * u_splat_tiling.y);
            vec3 n = vec3(ng.rg * 2.0 - 1.0, 0.0);
            n.z = sqrt(max(0.0, 1.0 - dot(n.xy, n.xy)));
            n_acc += n * weights.g; g_acc += ng.a * weights.g;
        } else { n_acc += vec3(0.0, 0.0, 1.0) * weights.g; }
        if (u_splat_normal_enabled.z > 0.5) {
            vec4 nb = texture(u_splat_n_b, tile_uv * u_splat_tiling.z);
            vec3 n = vec3(nb.rg * 2.0 - 1.0, 0.0);
            n.z = sqrt(max(0.0, 1.0 - dot(n.xy, n.xy)));
            n_acc += n * weights.b; g_acc += nb.a * weights.b;
        } else { n_acc += vec3(0.0, 0.0, 1.0) * weights.b; }
        if (u_splat_normal_enabled.w > 0.5) {
            vec4 na = texture(u_splat_n_a, tile_uv * u_splat_tiling.w);
            vec3 n = vec3(na.rg * 2.0 - 1.0, 0.0);
            n.z = sqrt(max(0.0, 1.0 - dot(n.xy, n.xy)));
            n_acc += n * weights.a; g_acc += na.a * weights.a;
        } else { n_acc += vec3(0.0, 0.0, 1.0) * weights.a; }
        if (total > SURFACE_SPLAT_ANY) {
            splat_normal_ts = n_acc / total;
            splat_gloss = g_acc / total;
            if (u_splat_world == 1) {
                splat_normal_ts.y = -splat_normal_ts.y;
            }
            has_splat_map = true;
        }
    }
#endif
    if (u_debug_albedo == 1) {
        // ANNO_VIEWER_DEBUG=splat-albedo: unlit splat albedo (sRGB), every
        // other material dropped, to measure against a reference from game data.
        if (u_has_splat == 0) discard;
        frag = vec4(pow(clamp(albedo, 0.0, 1.0), vec3(1.0 / 2.2)), 1.0);
        return;
    }

    // MULTI_DYE_ENABLED (117 skin, hair, cloth; model_common.fxh): the object
    // colour lerps toward one raw palette colour by the mask and multiplies the
    // linear albedo.  One channel uses mask R and palette row 0; two channels
    // take the larger of R and G, and its row (ties go to row 1).
    vec3 worn = vec3(1.0);       // the colour of the object
    vec3 colored = v_colored * u_object_color;
    if (u_has_dye == 2) {
        vec2 dye_rg = clamp(texture(u_dye_map, uv).rg, 0.0, 1.0);
        bool second = u_dye_channels >= 2 && !(dye_rg.r > dye_rg.g);
        vec3 palette = second ? u_dye2 : u_dye;
        if (v_place_dye.w > 0.5) palette = second ? v_place_dye2 : v_place_dye.rgb;
        float coverage = u_dye_channels >= 2 ? max(dye_rg.r, dye_rg.g) : dye_rg.r;
        // The dye takes the place of the object colour, and leaves the glow alone (Anno 117,
        // model_common.fxh:995 and 1023; only the owner's dye has a line for the glow, 1003).
        worn = mix(colored * u_shade, palette, coverage);
        albedo *= worn;
    }

    // DYE_MASK_ENABLED: the mask's red channel blends the albedo toward the
    // owner's dye colour (red=0 keeps the texture, red=1 takes the colour).
    if (u_has_dye == 1) {
        float dye_mask = clamp(texture(u_dye_map, uv).r, 0.0, 1.0);
        if (u_logo > 0) {
            // cloth.fx of Anno 1800, 521 and 591 to 611: first the logo, then the mask, both to the owner's colour.
            vec2 at = vec2(gl_FrontFacing ? v_logo.x : 1.0 - v_logo.x, v_logo.y);
            vec2 texel = 0.5 / vec2(textureSize(u_logo_map, 0));      // cAnisoClampSampler
            float logo = textureGrad(u_logo_map, clamp(at, texel, 1.0 - texel), dFdx(at), dFdy(at)).a;
            dye_mask = 1.0 - (1.0 - dye_mask) * (u_logo == 2 ? logo : 1.0 - logo);
        }
        // The dye takes the place of the object colour: model_common.fxh:551 and 562 of Anno 1800,
        // 1002 and 1023 of Anno 117.
        worn = mix(colored * u_shade, u_dye, dye_mask);
        albedo *= worn;
        glow_color *= mix(vec3(1.0), u_dye, dye_mask);
    } else if (u_has_dye != 2) {
        worn = colored;
        albedo *= worn;
    }

    // Anno material channels (see io_annocfg): normal XY in RG with Z rebuilt,
    // glossiness in the normal alpha, metallic luma and AO alpha in the metal map.
    // Material blending lerps both normal maps before glow / gloss / normal
    // decode (model_common.fxh:799-806).
    vec3 normal_ts = vec3(0.0, 0.0, 1.0);
    float gloss = u_gloss;
    vec4 normal_sample = vec4(0.5, 1.0, 0.5, 1.0);
    int shine_count = u_shine == 1 ? max(u_shine_count, 1) : 1;
    float most_gloss = 1.0, normal_glow = 0.0;
    if (u_has_normal == 1) {
        // The mean of all normals in the pixel; the further apart they are, the rougher it is
        // (model_common.fxh:395-451, functions.fxh ResolveShaderAANormal). The game's rows go down.
        vec2 right = dFdx(grown), down = -dFdy(grown);
        vec3 low = vec3(1.0), high = vec3(-1.0);
        normal_sample = vec4(0.0);
        for (int i = 0; i < shine_count; ++i) {
            vec2 at = uv;
            if (shine_count > 1) at += u_shine_places[i].x * right + u_shine_places[i].y * down;
            vec4 ntex = texture(u_normal_map, at);
            if (u_material_blend == 1 && u_material_blend_normal == 1) {
                ntex = mix(ntex, texture(u_second_normal, at), material_blend_factor);
            }
            normal_sample += ntex;
            // FixBC7GlowArtifacts on the blue.
            float raw_glow = clamp(ntex.b, 0.0, 1.0);
            if (raw_glow < SURFACE_GLOW_LOW) {
                raw_glow = (raw_glow / SURFACE_GLOW_LOW) * (raw_glow / SURFACE_GLOW_LOW) * SURFACE_GLOW_LOW;
            }
            normal_glow += raw_glow;
            vec2 xy = ntex.rg * 2.0 - 1.0;
            vec3 one = vec3(xy, sqrt(max(0.0, 1.0 - dot(xy, xy))));
            low = min(low, one);
            high = max(high, one);
        }
        normal_sample /= float(shine_count);
        normal_glow /= float(shine_count);
        normal_ts = high;
        if (shine_count > 1) {
            normal_ts = normalize(high + low);
            vec3 spread = (high - low) / 2.0;
            most_gloss = 1.0 - pow((spread.x + spread.y + spread.z) / 3.0, u_shine_power);
        }
        if (u_normal_alpha_gloss == 1) {
            gloss = min(normal_sample.a, most_gloss);
        }
    }
    // Anno 117, what is painted into the ground: terrain_baking.fx:914, plain numbers. It has no normal map.
    if (u_gloss_in_red == 1) gloss = texture(u_normal_map, uv).r;
    // model_common.fxh:436-472: the day glow mask (normal-map blue, BC7-fixed). It is added
    // as emission below; only Anno 1800 lowers the lit base colour by it.
    float glow_amount = 0.0;
    if (u_has_glow == 1) {
        if (u_has_normal == 1 && u_material_blend == 1 && u_material_blend_normal == 1) {
            // FixBC7GlowArtifacts was used on each normal above.
            glow_amount = normal_glow;
        } else {
            glow_amount = clamp(texture(u_glow_map, uv).r, 0.0, 1.0);
        }
    }
    // model_lowpoly.fx of both games (cGlow). 117 keeps it in RT_GBUFFER_2_GLOSS (gbuffer.fxh:184),
    // R8G8B8A8_UNORM (0x1425bc370, table 0x14558dee0): nothing above 1.
    if (u_plain_glow > 0.0) {
        glow_amount = u_anno_mode == 1 ? min(u_plain_glow, 1.0) : u_plain_glow;
    }
    // 117's deferred G-buffer stores Albedo (texture x cDiffuseColor x
    // object/dye colour) and adds it as self-illumination; 1800 multiplies
    // the raw linear diffuse (dye-tinted) by the linear cEmissiveColor.
    float window_night = 1.0;
#ifdef GROUND
#else

    if (u_window_room == 1) {
        vec2 room_dx = dFdx(v_uv);
        vec2 room_dy = dFdy(v_uv);
        vec3 painted = textureGrad(u_window_mask, v_uv, room_dx, room_dy).rgb;
        float window = max(painted.r, max(painted.g, painted.b));
        if (window > 0.0) {
            vec3 to_eye = normalize(transpose(mat3(u_view)) * normalize(v_view_dir));
            vec3 looking = normalize(-to_eye * tbn);
            vec2 behind = v_uv + u_window_placing.x * (looking.xy / -looking.z);
            vec3 wall = pow(max(textureGrad(
                u_window_wall, u_window_placing.y * behind + u_window_placing.zw,
                u_window_placing.y * room_dx, u_window_placing.y * room_dy).rgb,
                vec3(0.0)), vec3(SURFACE_STORED));
            // cLinearClampSampler: no closer to the edge than half a texel.
            vec2 half_texel = 0.5 / vec2(max(
                textureSize(u_window_mask, 0) >> int(u_window_numbers.x), ivec2(1)));
            float spot = textureLod(u_window_mask, clamp(behind, half_texel, 1.0 - half_texel),
                                    u_window_numbers.x).r;
            float luma = mix(u_window_numbers.z, 1.0, clamp(spot * u_window_numbers.y, 0.0, 1.0));
            float steep = clamp(to_eye.y, 0.0, 1.0);
            luma = clamp(luma + u_window_numbers.w * steep * steep, 0.0, 1.0);
            albedo = mix(albedo, wall * luma, window);
            self_shadow = mix(self_shadow, spot, window);
            glow_amount *= luma;
            window_night = luma * luma;
        }
    }
#endif
    vec3 glow_base = albedo;
    // Anno 1800, functions_lighting_base.fxh:178. No live line of 117's shaders does it: base colour and
    // glow go side by side into the light (deferred_shading.fx:201-202, functions_lighting_base.fxh:220).
    if (u_anno_mode != 1) albedo *= 1.0 - clamp(glow_amount, 0.0, 1.0);
#ifdef GROUND
    if (has_splat_map) {
        // FixSplatMapNormal (:1353-1372) + normal combination (:844-854).
        if (u_splat_world == 1) {
            vec3 sn_ws = vec3(-splat_normal_ts.x, splat_normal_ts.z,
                              splat_normal_ts.y);
            sn_ws = normalize(vec3(sn_ws.x + geometric.x,
                                   sn_ws.y * geometric.y,
                                   sn_ws.z + geometric.z));
            splat_normal_ts = vec3(dot(sn_ws, tbn[0]),
                                   dot(sn_ws, tbn[1]),
                                   dot(sn_ws, tbn[2]));
        }
        if (u_splat_mix_normal == 1) {
            normal_ts = normalize(vec3(splat_normal_ts.xy + normal_ts.xy,
                                       splat_normal_ts.z * normal_ts.z));
        } else {
            normal_ts = normalize(splat_normal_ts);
        }
        // psBase.Gloss = splatMapGloss (:853).
        gloss = splat_gloss;
    }
#endif
    // model_common.fxh:859 ApplyUVTransformToNormalTS.
    normal_ts.xy = vec2(dot(u_uv_normal.xy, normal_ts.xy), dot(u_uv_normal.zw, normal_ts.xy));
    vec3 wn = normalize(tbn * normal_ts);
    if (u_sheen_use.y > 0.0) {
        // model_common.fxh AddSheenToAlbedo; the object's colour and the wind's lie over it there, and are in the
        // albedo here already.
        vec3 to_eye = normalize(transpose(mat3(u_view)) * normalize(v_view_dir));
        float along = pow(1.0 - clamp(dot(wn, to_eye), 0.0, 1.0), u_sheen_use.x);
        vec3 over = u_sheen_use.y > 1.5 ? vec3(1.0) : worn * v_wind_boost;
        albedo = mix(albedo, u_sheen.rgb * over, along * u_sheen.a);
    }
    if (u_ripple_on == 2) {
        // Both games' cloth.fx (cloth_ripples): mapped on the xz-plane from the
        // cloth's own place, moved by cTimer.x; not weakened by the wind.
        vec2 ripple_at = (vec2(v_home.x * v_wind_mirror, v_home.z) - v_wind_centre)
                       * u_ripple_tiling;
        vec2 ripple_way = vec2(u_wind_time, 0.0) * u_ripple_speed;
        vec3 ripple_normal =
            (2.0 * texture(u_wind_ripple, ripple_at + ripple_way * u_ripple_scroll.x).rgb - 1.0)
          * (2.0 * texture(u_wind_ripple, ripple_at + ripple_way * u_ripple_scroll.y).rgb - 1.0);
        wn = normalize(wn + vec3(ripple_normal.x * v_wind_mirror, ripple_normal.y, 0.0)
                          * u_ripple_normal_intensity);
    } else if (u_ripple_on == 1) {
        // functions_environment.fxh ApplyWindRipplesPS (117 windStrength =
        // cCurrWindStrength * VertexColor.a when enabled).  Position is game
        // space: the package root mirrors X.
        float ripple_strength = u_wind.z
            * (u_ripple_vertex_color == 1 ? v_color_alpha : 1.0);
        vec2 ripple_acc = u_wind_way;
        vec3 ripple_pos = vec3(v_home.x * v_wind_mirror, v_home.y, v_home.z);
        vec2 ripple_coord0 = ripple_pos.xz * u_ripple_tiling
                           + u_ripple_speed * -ripple_acc * SURFACE_RIPPLE_ONE;
        vec2 ripple_coord1 = ripple_pos.xz * u_ripple_tiling
                           + u_ripple_speed * -ripple_acc * -SURFACE_RIPPLE_TWO;
        vec4 ripple_sample0 = texture(u_wind_ripple, ripple_coord0);
        vec4 ripple_sample1 = texture(u_wind_ripple, ripple_coord1);
        vec3 ripple_normal = (2.0 * ripple_sample0.rgb - 1.0)
                           * (2.0 * ripple_sample1.rgb - 1.0);
        wn.xy += vec2(ripple_normal.x * v_wind_mirror, ripple_normal.y)
                 * u_ripple_normal_intensity
                 * clamp(ripple_strength, 0.0, 1.0);
        wn = normalize(wn);
    }
    // decal_pbr.fx 633: the normal of what lies below stays. CLOSE: here that of the decal's own flat ground or wall,
    // not that of another decal under it.
    if (u_leaves_below.x > 0.0) wn = geometric;
    gloss = clamp(gloss * u_gloss_factor, 0.0, 1.0);
    // model_common.fxh:536-538 GetMaxGeometryGloss: limit gloss by the
    // curvature of the (normal-map-free) geometric normal so low-poly curved
    // meshes do not get sharper highlights than the geometry can carry.
    vec3 geo_dx = dFdx(geometric);
    vec3 geo_dy = dFdy(geometric);
    // Each game has its own exponent (shader_rules.gloss_exponent); 0: NOT FOUND.
    if (u_geo_gloss_power > 0.0) {
        float bend = clamp(max(dot(geo_dx, geo_dx), dot(geo_dy, geo_dy)), 0.0, 1.0);
        gloss = min(gloss, 1.0 - pow(bend, u_geo_gloss_power));
    }
#ifdef STONE

    wn = stone_normal * vec3(u_stone_side, 1.0, 1.0);
    gloss = stone_gloss;
#endif
    // model_water.fx psDefault, ported for the viewer (u_kind 1). The water
    // shows the scene behind it from a copy (water_behind). Where the copy is
    // empty, or there is none, the frame behind shows through the blend.
    float water_gloss = 0.0;
    float water_foam = 0.0;
    float water_turbidity = 0.0;
    float glass_opacity_value = 0.0;
    float glass_gloss_material = 1.0;
    vec3 water_scatter = u_factor.rgb;   // cDiffuseColor, linear (day)
    vec3 water_inscatter = vec3(0.0);    // 117: per unit of incoming light
    vec3 water_passed = vec3(1.0);       // what the water lets through, per channel
    float water_solid = 0.0;             // how far the solid part covers the water
    float water_alpha = 1.0;
    float water_mask = 1.0;              // the flow map's alpha: how far it bends
    float water_depth_fade = 0.0;
    vec4 water_ground = vec4(0.0);       // what lies behind the water; w 0: nothing
#ifdef WATER
    if (u_kind == 1) {
        if (!WATER_IS_KNOWN) discard;   // the game's numbers were NOT FOUND
        // Flow map: two half-phase scrolls cross-faded (GetFlowParameters).
        vec2 flow_vec = vec2(0.0);
        float normal_intensity = u_water_normal_intensity;
        if (u_water_flow == 1) {
            vec4 flow = texture(u_water_flow_map, v_uv);
            flow_vec = -((flow.rg * 2.0 - 1.0) - vec2(WATER_NO_FLOW / WATER_NO_FLOW_OF));
            normal_intensity *= flow.b;
            water_mask = flow.a;
        }
        vec2 frame_a = v_uv * u_water_tex_scale;
        vec2 frame_b = frame_a;
        float frame_mix = 0.0;
        vec4 sheet = u_water_diffuse == 1 ? vec4(raw_diffuse, tex.a) : vec4(0.0);
        if (u_water_flipbook.x > 0.0) {
            float shown = u_time / max(0.0001, u_water_flipbook.w);
            float frame = mod(floor(shown), u_water_flipbook.z);
            float next = frame + 1.0 >= u_water_flipbook.z ? 0.0 : frame + 1.0;
            vec2 at = v_uv * u_water_flipbook_tiling;
            frame_mix = fract(shown);
            frame_a = flipbook_uv(at, frame);
            frame_b = flipbook_uv(at, next);
            if (u_water_diffuse == 1) {
                vec2 dx = dFdx(at / u_water_flipbook.xy);
                vec2 dy = dFdy(at / u_water_flipbook.xy);
                vec4 a = textureGrad(u_tex, frame_a, dx, dy);
                vec4 b = textureGrad(u_tex, frame_b, dx, dy);
                sheet = mix(vec4(pow(a.rgb, vec3(SURFACE_STORED)), a.a),
                            vec4(pow(b.rgb, vec3(SURFACE_STORED)), b.a), frame_mix);
            }
        }
        water_solid = u_water_alpha_is_water == 1 ? u_water_opaque_alpha : sheet.a;
        water_alpha = u_water_alpha_is_water == 1 ? sheet.a : 1.0;
        float phase = u_time * u_water_flow_speed * WATER_SPEED * WATER_FLOW_TIMES;
        float ta = fract(phase);
        float tb = fract(phase + WATER_FLOW_LATER);
        vec2 off_a = ta / WATER_FLOW_TIMES * flow_vec * u_water_tex_scale;
        vec2 off_b = tb / WATER_FLOW_TIMES * flow_vec * u_water_tex_scale;
        float weight_a = 1.0 - WATER_FLOW_SHARE * abs(ta - WATER_FLOW_LATER);
        float weight_b = 1.0 - WATER_FLOW_SHARE * abs(tb - WATER_FLOW_LATER);
        // USE_SMALL_WAVE_TEXTURE: the ocean's small-wave gradients instead of
        // the material normal map, normal = normalize(g.x, 64, g.y) (xzy).
        vec4 n_sample = vec4(0.5, 1.0, 0.5, 1.0);
        if (u_water_small_waves == 1) {
            // 117 model_water.fx:490 lays the waves out in the world (game
            // space: the package root mirrors X), 1800 :469 on the texture.
            vec2 at = u_water_117 == 1 ? vec2(-v_home.x, v_home.z) : v_uv;
            vec2 g = texture(u_water_waves, vec3(at * u_water_small_scale, 0.0)).rg;
            n_sample = vec4(normalize(vec3(g.x, g.y, u_water_wave_height)) * 0.5 + 0.5, 1.0);
            n_sample.xy = clamp(mix(vec2(0.5), n_sample.xy, normal_intensity), 0.0, 1.0);
            vec3 n_ts;
            n_ts.xy = 2.0 * n_sample.rg - 1.0;
            n_ts.z = sqrt(1.0 - clamp(dot(n_ts.xy, n_ts.xy), 0.0, 1.0));
            wn = normalize(tangent_frame(geometric, v_world, v_uv) * n_ts);
        } else if (u_has_normal == 1) {
            n_sample = u_water_flow == 1
                ? texture(u_normal_map, frame_a + off_a) * weight_a
                  + texture(u_normal_map, frame_a + off_b) * weight_b
                : mix(texture(u_normal_map, frame_a), texture(u_normal_map, frame_b), frame_mix);
            n_sample.xy = clamp(mix(vec2(0.5), n_sample.xy, normal_intensity), 0.0, 1.0);
            vec3 n_ts;
            n_ts.xy = 2.0 * n_sample.rg - 1.0;
            n_ts.z = sqrt(1.0 - clamp(dot(n_ts.xy, n_ts.xy), 0.0, 1.0));
            wn = normalize(tangent_frame(geometric, v_world, v_uv) * n_ts);
        } else {
            wn = geometric;
        }
        // 1800 :496-507: the detail map floats on the water, its normal map
        // (gloss in alpha) in place of the water's where it is opaque.
        vec4 detail = vec4(0.0);
        if (u_water_detail == 1) {
            vec4 detail_normal;
            if (u_water_flow == 1) {
                detail = texture(u_water_detail_map, frame_a + off_a) * weight_a
                       + texture(u_water_detail_map, frame_a + off_b) * weight_b;
                detail_normal = texture(u_water_detail_normal, frame_a + off_a) * weight_a
                              + texture(u_water_detail_normal, frame_a + off_b) * weight_b;
            } else {
                detail = texture(u_water_detail_map, frame_a);
                detail_normal = texture(u_water_detail_normal, frame_a);
            }
            detail.rgb = pow(max(detail.rgb, vec3(0.0)), vec3(SURFACE_STORED));
            n_sample = mix(n_sample, detail_normal, detail.a);
            if (u_water_small_waves == 1 || u_has_normal == 1) {
                vec3 n_ts;
                n_ts.xy = 2.0 * n_sample.rg - 1.0;
                n_ts.z = sqrt(1.0 - clamp(dot(n_ts.xy, n_ts.xy), 0.0, 1.0));
                wn = normalize(tangent_frame(geometric, v_world, v_uv) * n_ts);
            }
        }
        if (u_wave_count > 0) {     // a blast of a Show effect: not the game's
            vec2 leans = water_rings(vec2(u_wave_side * v_home.x, v_home.z));
            wn = normalize(wn + vec3(u_wave_side * leans.x, 0.0, leans.y));
        }
        water_gloss = clamp(n_sample.a * u_water_gloss_factor, 0.0, 1.0);
        // Height of the water above what is behind it (ComputeFoam /
        // GetWaterRefraction); no depth means open, deep water.
        float delta_y = WATER_DEEPEST;
        float under_water = WATER_FARTHEST;    // 117: the way light goes
        if (u_water_has_depth == 1) {
            vec2 st = gl_FragCoord.xy / vec2(textureSize(u_water_depth, 0));
            float depth = texture(u_water_depth, st).r;
            if (depth < 1.0) {
                vec4 behind = u_inv_view_proj * vec4(vec3(st, depth) * 2.0 - 1.0, 1.0);
                delta_y = clamp(abs(v_world.y - behind.y / behind.w), 0.0, WATER_DEEPEST);
                under_water = min(distance(behind.xyz / behind.w, v_world), WATER_FARTHEST);
                water_ground = vec4(behind.xyz / behind.w, 1.0);
            }
        }
        float depth_fade = linear_step(0.0, u_water_depth_fade, delta_y);
        water_depth_fade = depth_fade;
        water_turbidity = u_water_depth_amount * depth_fade;
        water_passed = vec3(1.0 - water_turbidity);
        if (u_water_117 == 1) {
            // 117 model_water.fx GetWaterRefraction: absorption and scattering
            // along the way.
            vec3 body = pow(u_factor.rgb, vec3(WATER_BODY_POWER / WATER_BODY_POWER_OF));
            vec3 absorbed = max(u_water_absorption * (1.0 - body), WATER_ABSORBS_LEAST);
            vec3 passed = exp(-under_water * absorbed);
            water_passed = passed;
            water_turbidity = 1.0 - (passed.r + passed.g + passed.b) / 3.0;
            water_inscatter = WATER_INSCATTERS * (WATER_PHASE / M_PI) * u_water_scattering * body
                            * (1.0 - passed) / absorbed;
        }
        if (u_water_foam_map == 1) {
            float density = 1.0 - linear_step(0.0, u_water_foam, delta_y);
            // ComputeFoam: 117 uses the texture coordinates, 1800 the world.
            vec2 fuv = u_water_117 == 1 ? v_uv * u_water_tex_scale
                : -v_home.xz * u_water_tex_scale * WATER_FOAM_WIDE;
            vec4 f = u_water_flow == 1
                ? texture(u_water_foam_tex, fuv + off_a, -1.0) * weight_a
                  + texture(u_water_foam_tex, fuv + off_b, -1.0) * weight_b
                : texture(u_water_foam_tex, fuv);
            // cNoiseTex2 (noise01): its green channel picks the foam layer.
            // Laid out in the game's world, which the package root mirrors in X.
            float noise = u_water_noise_map == 1
                ? clamp(texture(u_water_noise_tex,
                                vec2(-v_home.x, v_home.z) * u_water_tex_scale * WATER_FOAM_TILES
                                + u_time * WATER_FOAM_RUNS).g * WATER_FOAM_NOISE, 0.0, 1.0)
                : 0.5;
            water_foam = clamp(mix(f.g * f.g, f.r * f.r, noise * noise)
                               * density * density * depth_fade * WATER_FOAM_MANY, 0.0, 1.0);
        }
        // The solid part, the diffuse map and the foam over it, is lit by the
        // PBR path below with gloss capped at 0.85.
        albedo = mix(sheet.rgb, vec3(1.0), water_foam);
        water_solid = clamp(water_solid + water_foam, 0.0, 1.0);
        albedo = mix(albedo, detail.rgb, detail.a);
        water_solid = clamp(water_solid + detail.a, 0.0, 1.0);
        gloss = min(water_gloss, WATER_GLOSS_MOST);
        if (u_water_mask == 1) {
            // model_water.fx psModelWaterSSR (117), psScreenSpaceReflect (1800).
            if (u_water_117 == 1 && water_alpha < WATER_THINNEST) discard;
            vec3 step_size = fwidth(v_pos);
            frag = u_water_117 == 1 ? vec4(wn * 0.5 + 0.5, u_water_says_rough * (1.0 - water_gloss))
                                    : vec4(v_pos, step_size.x + step_size.y + step_size.z);
            return;
        }
    } else
#endif
    if (u_kind == 2) {
        // model_glass.fx psGlass: opacity = diffuseSample.a (0 without a
        // diffuse map); albedo = clamp(cDiffuseColor * diffuse, 0, 1);
        // brdfInput.Albedo = lerp(0, albedo, opacity);
        // brdfInput.Gloss = lerp(gloss, 0, opacity).
        // Gloss before opacity: the mean of the normals' a, in 117 with 1 more in the sum, times
        // cGlossinessFactor, and no more than their spread allows; the factor without a normal map.
        glass_opacity_value = u_factor.a > 0.0 ? clamp(tex.a, 0.0, 1.0) : 0.0;
        albedo = clamp(albedo, 0.0, 1.0) * glass_opacity_value;
        glass_gloss_material = u_gloss_factor;
        if (u_has_normal == 1) {
            float more = u_anno_mode == 1 ? 1.0 / float(shine_count) : 0.0;
            glass_gloss_material = min((more + normal_sample.a) * u_gloss_factor, most_gloss);
        }
        glass_gloss_material = clamp(glass_gloss_material, 0.0, 1.0);
        gloss = glass_gloss_material * (1.0 - glass_opacity_value);
    }
    if (u_has_dirt == 1 && u_damage > 0.0) {
        float brown = damage_dirt(vec3(-v_home.x, v_home.yz), wn);
        albedo = mix(albedo, u_dirt_color, brown);
        glow_base = mix(glow_base, u_dirt_color, brown);
        gloss *= 1.0 - brown;
    }
    if (u_has_hair == 1) {
        // functions_pbr.fxh 545-573: what the sky shines back goes by one gloss for both shines.
        g_strand = tangent_frame(wn, v_world, v_uv);
        g_hair_gloss = gloss;
        vec2 both = clamp(gloss * u_hair.yz, 0.0, 1.0);
        gloss = clamp(mix(both.x, both.y, u_hair.w) * (1.0 + u_hair.x * u_hair.x), 0.0, 1.0);
    }
    // functions_pbr_lighting.fxh D_GGX clamps roughness at 0.01.
    float roughness = clamp(1.0 - gloss, 0.01, 1.0);
    // functions_pbr_lighting.fxh: LinearStep(0, fade, 1 - roughness) on the
    // highlights and the sky reflection; no sky reflection at all when the
    // effect disables it (plants).
    g_spec_scale = u_zero_gloss_fade > 0.0
        ? clamp((1.0 - roughness) / u_zero_gloss_fade, 0.0, 1.0) : 1.0;
    float env_scale = float(u_env_reflection) * g_spec_scale;
    float metallic = u_kind == 1 || u_kind == 2 ? 0.0 : clamp(u_metallic, 0.0, 1.0);
    float texture_ao = 1.0;
    if (u_has_mr == 1) {
        vec4 mr = texture(u_mr_map, uv);
        if (u_mr_packed == 1) {
            metallic = clamp(u_metallic * mr.b, 0.0, 1.0);
            roughness = clamp((1.0 - gloss) * mr.g, 0.01, 1.0);
        } else {
            // functions_pbr.fxh InitPbr: metallic = metallicSample.r, AO =
            // metallicSample.a (both games; no luma average in the shader).
            metallic = clamp(u_metallic * mr.r, 0.0, 1.0);
            texture_ao = mix(1.0, mr.a, u_ao_strength);
        }
    }
    float no_skin = metallic;    // the metal channel says there where it is no skin
    if (u_is_skin == 1) metallic = 0.0;
    if (u_has_ao == 1) {
        // A real occlusion map (SEPARATE_AO_TEXTURE): InitPbr multiplies the
        // metallic map's AO by separateAOSample.r at full strength.
        texture_ao *= texture(u_ao_map, v_uv).r;
    }
    if (u_kind == 2) {
        // model_glass.fx defines no BRDF_AO and sets BRDF_FLAG_DISABLE_AO.
        texture_ao = 1.0;
    }
    if (u_plant_vertex_ao == 1) {
        // functions_pbr.fxh:215-226 PLANT_VERTEX_AO_ENABLED:
        // vertexAO = clamp(1 - (1 - C4b.a) * cPlantAOIntensity, 0, 1);
        // aoFactor *= vertexAO; albedo *= lerp(1, vertexAO, cPlantAoOnAlbedo).
        float vertex_ao = clamp(1.0 - (1.0 - v_color_alpha) * u_plant_ao_intensity,
                                0.0, 1.0);
        texture_ao *= vertex_ao;
        albedo *= mix(1.0, vertex_ao, u_plant_ao_on_albedo);
    }
    if (u_cloth_sheen.x > 0.0) {
        // cloth.fx of both games: the sheen by the normal without its map, then what damage makes darker.
        vec3 to_eye = normalize(transpose(mat3(u_view)) * normalize(v_view_dir));
        float along = clamp(1.0 - abs(dot(normalize(v_normal), to_eye)), 0.0, 1.0);
        float rim = pow(along, u_cloth_sheen.x) * u_cloth_rim.a * (1.0 - u_cloth_sheen.y * metallic);
        albedo = mix(clamp(albedo, 0.0, 1.0), u_cloth_rim.rgb, clamp(rim, 0.0, 1.0)) * untorn;
    }
    if (u_plan.x > 0.5) {       // psDiffuse of ghost.fx: the diffuse picture alone
        albedo = pow(max(tex.rgb, vec3(0.0)), vec3(SURFACE_STORED));
        roughness = 1.0 - 0.1;
        metallic = 0.0;
        texture_ao = 1.0;
        wn = geometric;
        // Anno 1800 takes from the surface what the golden light is to add (functions_lighting_base.fxh: baseColor *=
        // 1 - Glow.a). Anno 117 only adds it.
        if (u_plan_more.w < 0.5 && u_plan.x < 4.5) {
            albedo *= 1.0 - clamp(planned_effect(tex, wn).x, 0.0, 1.0);
        }
    }
#ifdef FALLS
    // The picture as it is stored in Anno 1800, in light (.._SRGB) in Anno 117; no gloss, metal or normal of the material.
    vec4 plain = texture(u_tex, v_uv);
    if (u_anno_mode == 1) plain.rgb = pow(max(plain.rgb, vec3(0.0)), vec3(SURFACE_STORED));
    wn = normalize(v_normal);
    albedo = fall_colors(plain, v_uv, transpose(mat3(u_view)) * normalize(v_view_dir), wn);
    roughness = 1.0 - FALL_SURFACE.x;
    metallic = FALL_SURFACE.y;
    texture_ao = 1.0;
    self_shadow = 1.0;
#endif
    if (g_crack > 0.0 || g_rim > 0.0) {     // the light takes the picture's own colour, not c
        albedo = pow(broken(pow(max(albedo, vec3(0.0)), vec3(1.0 / SURFACE_STORED))), vec3(SURFACE_STORED));
        metallic *= 1.0 - max(g_crack, g_rim);
    }
    // functions_pbr.fxh (1800 model_common.fxh psBaseOutput): of a decal psBase.Diffuse.a *
    // psBase.ObjectColor.a, the instance's alpha. What water and glass cover their light tells below.
    float alpha = u_kind == 3 ? c.a * opacity() : u_mode == 2 ? c.a : 1.0;
    if (u_has_hair == 1) {
        metallic = clamp(u_hair.w, 0.0, 1.0);
        g_hair_color = albedo;
    }
    // @LIGHT@
#ifdef PLANET
    vec3 to_eye = normalize(transpose(mat3(u_view)) * normalize(v_view_dir)), to_sun = normalize(u_sun_dir);
    vec4 sea = u_is_sheet == 1 ? cloud_sheet(v_world, geometric, to_eye, to_sun, v_uv)
                               : planet(v_world, geometric, to_eye, to_sun, v_uv);
    alpha = clamp(sea.a, 0.0, 1.0) * (u_half_there != 0 ? whole : 1.0) * min(1.0 - u_thin.x, 1.0 - u_object_gone);
    frag = vec4(u_linear_out == 1 ? sea.rgb : displayed(sea.rgb), alpha);
    return;
#endif
#ifdef FILM
    alpha = c.a * min(1.0 - u_thin.x, u_has_holes == 0 ? 1.0 - u_object_gone : 1.0);
    // What shines is not dimmed by the alpha, but the card multiplies all of it.
    vec3 film_light = film.rgb * u_factor.rgb * (u_film_change.x < 0.0 ? 1.0 : u_glow_brightness)
                    + film_glow / max(alpha, 0.0001);
    if (u_linear_out == 0) film_light = displayed(film_light);
    frag = vec4(film_light, alpha);
    return;
#endif
    vec3 base_diffuse = albedo * (1.0 - metallic);
    // functions_lighting_base.fxh, both games: the dielectric colour is fixed and
    // no shader reads cSpecularColor; metals use their albedo.
    vec3 f0 = mix(vec3(0.04), albedo, metallic);
    if (u_kind == 2) {
        // model_glass.fx: PbrLighting metallic 0 -> specularColor 0.04.
        f0 = vec3(0.04);
    }

    // World-space normal (+Y up) for world/scene lights, view normal for specular
    vec3 vn = normalize(mat3(u_view) * wn);
    // The real eye direction: a fixed (0,0,1) only holds for the ortho
    // camera and skewed highlights, fresnel and reflections in perspective.
    vec3 v = normalize(v_view_dir);
    vec3 view_world = normalize(transpose(mat3(u_view)) * v);
    // Image-based specular: what the surface mirrors of the studio world,
    // blurred toward the normal as it gets rough. Without it a metal (no
    // diffuse by definition) showed only its key highlight and rendered
    // black: copper bowls, bronze pots, gold trim.
    vec3 refl_pure = normalize(transpose(mat3(u_view)) * reflect(-v, vn));
    if (u_game_light == 2 && u_sky_box.w > 0.0) {
        // 1800 functions_pbr_lighting.fxh:104 GetCubemapDirection.
        refl_pure = normalize(ray_in_box(refl_pure, v_sky_middle - v_world, u_sky_box.w));
    }
    vec3 refl_world = normalize(mix(refl_pure, wn, roughness * roughness));
    vec3 ibl_spec = world_irradiance(refl_world)
                  * env_brdf(f0, roughness, clamp(abs(dot(vn, v)), 0.0, 1.0))
                  * texture_ao * env_scale;

    vec3 linear_lit;
    vec3 bent = vec3(1.0);
    if (u_game_light > 0) {
        // The game's own lighting (game_lighting.py), as the shipped model_pbr
        // shaders add it up:
        // 1800 functions_pbr_lighting.fxh GetAmbientLighting / EnvIrradiance +
        //      ComputePbrBRDF + GetAnalyticalLighting (PI diffuse);
        // 117  functions_lighting_base.fxh ComputeAmbientLighting +
        //      functions_pbr_lighting.fxh GetAnalyticalLighting (1x diffuse).
        bool is_117 = u_game_light == 1;
        float large = probe_darkening(v_world - v_apart, (u_probe_use & 8) != 0 ? geometric : wn);
        float ao = game_occlusion(texture_ao, large);
        // ghost.fx of Anno 117 turns AO and GI off, that of Anno 1800 nothing.
        bool is_bare = is_117 && (u_plan.x > 0.5 || IS_FALLING);
        if (is_bare) ao = 1.0;
        vec3 irradiance;
        if (is_117) {
            // sky_117.json ambient SH already holds AmbientLightFactor x
            // NoRTAmbientFactor x EvalSH9Cosine / PI.
            irradiance = world_irradiance(wn) * ao;
        } else if (u_env_has_cubes == 1) {
            // EnvIrradiance: prefiltered diffuse cube at LOD 100 x cLgtAmbient x AO.
            irradiance = textureLod(u_env_diffuse, in_sky(wn), 100.0).rgb
                       * u_lgt_ambient * ao;
        } else {
            // EnvIrradiance without USE_COMPLEX_LIGHTING: (0.30, 0.37, 0.40).
            irradiance = vec3(SURFACE_PLAIN_R, SURFACE_PLAIN_G, SURFACE_PLAIN_B) * u_lgt_ambient * ao;
        }
        vec3 sun = normalize(u_sun_dir);
        float ndl_raw = dot(wn, sun);
        float shadow = (ndl_raw > 0.001)
            ? shadow_pcf(v_world, u_shadow_radius) : 0.0;
        // GetShadow: the smaller of shadow map and clouds; bright patches come below.
        vec2 clouds = cloud_shadow(v_world - v_apart);
        shadow = min(shadow, clouds.x);
        // functions_lighting_base.fxh (1800 :994, 117 :1562).
        shadow = min(shadow, self_shadow);
        // :261-263: shadow = min(lerp(1, SampleScreenSpaceShadows, cSSSFactor), shadow).
        if (u_sss_factor > 0.0) {
            shadow = min(shadow, mix(1.0, clamp(
                texelFetch(u_sss, ivec2(gl_FragCoord.xy), 0).r, 0.0, 1.0), u_sss_factor));
        }
#ifdef WATER
        // 117 model_water.fx includes functions_lighting_base.fxh before it defines BRDF_SHADOW: its foam and leaves
        // never lie in the shadow of the sun.
        if (is_117 && u_kind == 1) {
            shadow = 1.0;
            clouds = vec2(1.0);
        }
#endif
        float sun_ao = mix(1.0, ao, u_sun_ao);
        if (u_bends_light == 1) {
            // CLOSE: the game lights what lies below once, with this normal. Here it is lit already, so its
            // light is told anew by the sky and the sun; the lamps and what it mirrors keep the old normal.
            float plain = dot(geometric, sun);
            float seen = plain > 0.001 ? min(shadow_pcf(v_world, u_shadow_radius), clouds.x) : 0.0;
            vec3 sunny = u_sun_col * clouds.y * sun_ao;
            vec3 before = world_irradiance(geometric) * ao + sunny * (seen * max(plain, 0.0));
            vec3 after = irradiance + sunny * (shadow * max(ndl_raw, 0.0));
            bent = max(after, vec3(0.0)) / max(before, vec3(1e-4));
        }
        // ComputeDirectionalLighting -> GetAnalyticalLighting with
        // radiance = shadow x cLgtDiffuse (same value for diffuse and specular)
        // and ambientOcclusion = lerp(1, ao, SunAO).
        vec3 sun_lit = engine_analytical_lighting(
            wn, sun, view_world, u_sun_col * shadow * clouds.y,
            base_diffuse, f0, sun_ao, roughness, is_117);
        float ndv = clamp(dot(wn, view_world), 0.0, 1.0);
        // SO = lerp(1, Combine(Combine(1, LSSO), 0.5 + 0.5 ao), SpecOcclusionIntensity).
        float spec_occ = mix(1.0, combined_occlusion(
            probe_reflections(v_world - v_apart, wn, view_world), 0.5 + 0.5 * ao), u_spec_occ);
        vec3 reflections;
#ifdef WATER
        vec4 solid_mirror = u_kind == 1 ? water_mirror(wn, geometric) : vec4(0.0);   // foam and leaves mirror too
#endif
        // model_glass.fx defines USER_DEFINED_ENV_BRDF_FUNCTION: the glass
        // reflection is the specular cube times lerp(ambient, 0, roughness)
        // (117: GetAmbientLightDiffuse(N); 1800: cLgtAmbient), without the
        // prefiltered BRDF LUT, and specular occlusion is 1 (BRDF_AO off).
        vec3 glass_ambient = is_117 ? world_irradiance(wn) : u_lgt_ambient;
        vec3 glass_env_factor = mix(glass_ambient, vec3(0.0), roughness);
        if (u_env_has_cubes == 1) {
            // GetSpecularEnvironmentRadiance / SampleSpecular: prefiltered
            // specular cube at mip maxLod*roughness along R, x the
            // cPrefilteredBRDF LUT (nDotV, 1 - roughness).rg.
            vec2 brdf_lut = texture(u_brdf_map,
                                    vec2(ndv, 1.0 - roughness)).rg;
            vec3 spec_cube = textureLod(u_env_specular, in_sky(refl_pure),
                                        u_env_max_lod * roughness).rgb;
            if (u_kind == 2) {
                reflections = spec_cube * glass_env_factor;
            } else if (is_117) {
                // 117: specOcclusion = lerp(SO, ao, roughness);
                // Fresnel_Schlick_Roughness(nDotV, specColor, roughness).
                float so = mix(spec_occ, ao, roughness);
                vec3 fres = fresnel_schlick_roughness(ndv, f0, roughness);
                vec3 mirrored = spec_cube * so;
                if (u_has_wall_mirror == 1 && u_kind == 0 && u_plan.x < 0.5 && !IS_FALLING) {     // SampleSpecular
                    vec2 size = vec2(textureSize(u_ssao, 0));
                    vec4 own = texture(u_wall_mirror, gl_FragCoord.xy / size);
                    mirrored = mix(mirrored, own.rgb, own.a);
                }
#ifdef WATER
                // SampleSpecular. CLOSE: also of what lies behind another water, where the game asks for the depth.
                if (u_kind == 1) mirrored = mix(mirrored, solid_mirror.rgb, solid_mirror.a);
#endif
                reflections = mirrored * (fres * brdf_lut.x + brdf_lut.y);
            } else {
                // 1800: cube x (F0 x cLgtAmbient x SO x A + B).
                reflections = spec_cube
                            * (f0 * u_lgt_ambient * spec_occ * brdf_lut.x + brdf_lut.y);
            }
        } else {
            vec2 brdf_lut = game_brdf(ndv, 1.0 - roughness);
            vec3 env_a = vec3(brdf_lut.x);
            vec3 env_b = vec3(brdf_lut.y);
            vec3 sky_r = game_env(refl_world);
            if (u_kind == 2) {
                reflections = sky_r * glass_env_factor;
            } else if (is_117) {
                float so = mix(spec_occ, ao, roughness);
                vec3 fres = fresnel_schlick_roughness(ndv, f0, roughness);
                reflections = sky_r * so * (fres * env_a + env_b);
            } else {
                reflections = sky_r * (f0 * u_lgt_ambient * spec_occ * env_a + env_b);
            }
        }
        if (u_kind != 2) {
            reflections *= env_scale;
        }
#ifdef WATER
        // functions_pbr_lighting.fxh:214-242: the mirrored scene takes the place of the finished light of the sky.
        if (!is_117) reflections = mix(reflections, solid_mirror.rgb, solid_mirror.a);
#endif
        // model_glass.fx and 1800's model_water.fx:20 set
        // DISABLE_CLUSTERED_SHADING: no local lights.
        bool unlit = u_kind == 2 || (u_kind == 1 && !is_117);
        vec3 anno_lit = unlit ? vec3(0.0) : eval_anno_point_lights(
            v_world, wn, view_world, base_diffuse, f0, roughness);
        linear_lit = base_diffuse * irradiance
                   + (is_bare ? vec3(0.0)
                      : probe_bounced(v_world - v_apart, wn, sun, u_sun_col, base_diffuse))
                   + sun_lit
                   + reflections
                   + anno_lit;
        if (u_is_skin == 1 && u_skin_pass > 0) {
            vec3 soft = base_diffuse * irradiance + g_soft;
            if (u_skin_pass == 1) {
                soft += skin_through(v_world, wn, geometric, sun, u_sun_col);
                frag = vec4(max(soft, vec3(0.0)), -v_pos.z);
                water_mark = u_skin_blur;
                return;
            }
            vec3 blurred = texelFetch(u_skin_light, ivec2(gl_FragCoord.xy), 0).rgb;
            linear_lit += mix(blurred, soft, no_skin) - soft;
        }
    } else {
        // A Blender studio world, split as EEVEE does: the sky, and one sun
        // with a shadow (studio_worlds.py). The second-order fit dips below
        // zero in the darkest directions.
        vec3 sky = max(world_irradiance(wn), vec3(0.0)) * texture_ao;
        vec3 sun = normalize(u_sun_dir);
        float ndl = max(dot(wn, sun), 0.0);
        float shadow = (ndl > 0.001) ? shadow_pcf(v_world, u_shadow_radius) : 0.0;
        // u_sun_col is irradiance / PI; the highlight takes irradiance.
        vec3 spec = ggx_specular(vn, normalize(u_light), v, roughness, f0)
                  * (M_PI * shadow * g_spec_scale);
        vec3 anno_lit = eval_anno_point_lights(
            v_world, wn, view_world, base_diffuse, f0, roughness);
        linear_lit = base_diffuse * (sky + u_sun_col * (ndl * shadow))
                   + spec * u_sun_col
                   + max(ibl_spec, vec3(0.0))
                   + anno_lit;
    }

#ifdef STONE

    if (u_game_light > 0 && (u_stone & 2) != 0) {
        linear_lit += GetArcticTerrainSubSurfaceScattering(
            stone_frost.x, stone_frost.y, ivec2(gl_FragCoord.xy), v_home, stone_normal,
            stone_own_normal);
    }
#endif
#ifdef FALLS
    frag = vec4(u_linear_out == 1 ? linear_lit : displayed(linear_lit), 1.0);
    return;
#endif
    if (u_plan.x > 0.5) {
        frag = planned(linear_lit, tex, wn);
        if (u_linear_out != 1) frag.rgb = displayed(frag.rgb);
        frag.rgb *= frag.a;
        return;
    }
    // functions_lighting_base.fxh:283 / 308: glow = Glow.rgb * Glow.a *
    // cGlowBrightness; in 1800 the lit base colour was already dimmed by (1 - glow.a).
    if (u_has_glow == 1 || u_has_night_glow == 1 || u_plain_glow > 0.0) {
        // 117 deferred_shading.fx: brdfInput.Glow = float4(Albedo, Glow)
        // (cEmissiveColor only scales the night-glow mask); 1800 forward:
        // Glow.rgb = raw linear diffuse x cEmissiveColor.
        // model_lowpoly.fx: Glow.rgb = Albedo in both.
        vec3 glow_rgb = u_anno_mode == 1 || u_plain_glow > 0.0 ? glow_base : glow_color;
        float glow_factor = glow_amount;
        if (u_has_night_glow == 1) {
            // ApplyNightGlow (117 gbuffer.fxh:301-336, 1800
            // model_common.fxh:474-512): BC7 fix, then 117's G-buffer
            // UserData (mask x grey(emissive)/4, 31 steps), threshold
            // (mask - day^2) x 4, orange tint below day ratio 0.9.
            vec3 night_sample = texture(u_night_glow_map, uv).rgb;
            float night_glow = u_night_glow_channel == 1 ? night_sample.g
                             : (u_night_glow_channel == 2 ? night_sample.b : night_sample.r);
            float threshold = SURFACE_GLOW_LOW;
            if (night_glow < threshold) {
                night_glow = (night_glow / threshold) * (night_glow / threshold) * threshold;
            }
            if (u_anno_mode == 1) {
                float grey = dot(u_emissive.rgb, vec3(SURFACE_GREY_R, SURFACE_GREY_G, SURFACE_GREY_B));
                night_glow *= grey / SURFACE_GLOW_STORED * window_night;
                night_glow = floor(clamp(night_glow, 0.0, 1.0) * SURFACE_GLOW_STEPS) / SURFACE_GLOW_STEPS;
            }
            float progress = u_day_ratio * u_day_ratio;
            night_glow = clamp((night_glow - progress) * SURFACE_GLOW_TIMES, 0.0, 1.0);
            if (night_glow > 0.0) {
                glow_factor += night_glow * u_night_glow_brightness;
                float grey = dot(glow_rgb, vec3(SURFACE_GREY_R, SURFACE_GREY_G, SURFACE_GREY_B));
                vec3 night_color = grey * u_window_color;
                float keep = clamp((u_day_ratio - SURFACE_GLOW_DAY_FROM)
                    / (SURFACE_GLOW_DAY_TO - SURFACE_GLOW_DAY_FROM), 0.0, 1.0);
                glow_rgb = mix(night_color, glow_rgb, keep);
            }
        }
        if (u_anno_mode != 1) {
            glow_rgb *= u_emissive;
        }
        linear_lit += glow_rgb * glow_factor * u_glow_brightness;
    }
#ifdef WATER
    if (u_kind == 1) {
        // model_water.fx psDefault / 117 psModelWater: the water reflection
        // and sun highlight, then the water/non-water composite. Viewer
        // refraction resolves against the framebuffer through alpha.
        // GetWaterSunDirectionWS of both games.
        vec3 sun = normalize(u_game_light != 0 ? u_water_sun : u_sun_dir);
        float sun_shadow = water_shadow(v_world);
        // 1800 model_water.fx: shadowFinal, bright patches light no more than all of it.
        vec2 water_clouds = cloud_shadow(v_world - v_apart);
        sun_shadow = min(min(sun_shadow, water_clouds.x) * water_clouds.y, 1.0);
        float ndv_water = clamp(dot(wn, view_world), 0.0, 1.0);
        vec2 seen = vec2(0.0);
        vec4 behind_water = u_water_has_scene == 1
            ? water_behind(wn, view_world, water_mask, water_depth_fade, seen) : vec4(0.0);
        if (u_water_has_scene == 1 && u_water_small_waves == 1 && u_water_caustic.x > 0.0
                && u_water_small_scale > 0.0 && water_ground.w > 0.0) {
            // 117 :291-314 and :323: caustics where the sun reaches the seen ground.
            float ground_lit = 1.0;
            float ground_depth = texture(u_water_depth, seen).r;
            if (ground_depth < 1.0) {
                vec4 ground = u_inv_view_proj * vec4(vec3(seen, ground_depth) * 2.0 - 1.0, 1.0);
                ground_lit = water_shadow(ground.xyz / ground.w);
            }
            vec3 game = vec3(-1.0, 1.0, 1.0);   // the package root mirrors X
            behind_water.rgb *= mix(1.0, water_caustic(v_world * game, water_ground.xyz * game,
                                                       sun * game), ground_lit);
        }
        vec4 mirror_scene = water_mirror(wn, geometric);
        vec3 water_lit_all;      // the water without its solid part
        vec3 water_through;      // its share of the light from behind
        if (u_game_light == 1) {
            // 117 model_water.fx:168: roughness = max(1 - gloss,
            // RemapClamp(viewDist, 3, 20, 0.05, 0.15)); specColor =
            // Fresnel_Schlick_Roughness(nDotV, 0.04, roughness); direct sun
            // = GetAnalyticalSpecularGGX with cLgtDiffuse; reflection =
            // SampleReflection(R, roughness) x (specColor * BRDF.x + BRDF.y).
            float view_dist = length(v_pos);
            float min_rough = mix(WATER_ROUGH_LEAST, WATER_ROUGH_MOST, clamp((view_dist - WATER_ROUGH_NEAR)
                / (WATER_ROUGH_FAR - WATER_ROUGH_NEAR), 0.0, 1.0));
            float water_r117 = max(1.0 - water_gloss, min_rough);
            vec3 spec_color = fresnel_schlick_roughness(ndv_water, vec3(WATER_FRESNEL_LEAST),
                                                        water_r117);
            vec3 sun_l = engine_specular_ggx(
                wn, sun, view_world, u_sun_col * sun_shadow,
                spec_color, water_r117);
            vec3 env_117;
            if (u_env_has_cubes == 1) {
                env_117 = textureLod(u_env_specular, in_sky(refl_pure),
                                     u_env_max_lod * water_r117).rgb;
            } else {
                env_117 = game_env(refl_pure);
            }
            env_117 = mix(env_117, mirror_scene.rgb, mirror_scene.a);   // SampleReflection
            vec2 lut = game_brdf(ndv_water, 1.0 - water_r117);
            vec3 factored = spec_color * lut.x + lut.y;
            vec3 water_lit = sun_l + env_117 * factored;
            vec3 incoming = WATER_SUN_IN * u_sun_col * sun_shadow + WATER_SKY_IN * world_irradiance(wn);
            water_through = water_passed * (1.0 - spec_color);
            water_lit_all = water_inscatter * incoming * (1.0 - spec_color) + water_lit;
        } else {
            // 1800 model_water.fx: fresnel = ComputeFresnel(R0,
            // cBaseReflectivity, power 2); reflected = GetAmbientLighting
            // (specColor = fresnel, SO = 1) x max(cDayNight.x, 0.4); two-lobe
            // sun spec on the flattened normal (y x 4) x (0.85,0.95,1) x
            // scattering sun colour.
            float water_fresnel = mix(u_water_reflectivity, 1.0,
                                      pow(1.0 - ndv_water, WATER_FRESNEL_POWER));
            float water_r = 1.0 - water_gloss;
            vec3 reflected;
            if (u_game_light == 2) {
                if (u_env_has_cubes == 1) {
                    vec2 lut = texture(u_brdf_map,
                                       vec2(ndv_water, 1.0 - water_r)).rg;
                    vec3 spec_cube = textureLod(u_env_specular, in_sky(refl_pure),
                                                u_env_max_lod * water_r).rgb;
                    reflected = spec_cube
                              * (vec3(water_fresnel) * u_lgt_ambient * lut.x + lut.y);
                } else {
                    vec2 lut = game_brdf(ndv_water, 1.0 - water_r);
                    reflected = game_env(refl_pure)
                              * (vec3(water_fresnel) * u_lgt_ambient * lut.x + lut.y);
                }
                // functions_pbr_lighting.fxh: the mirrored scene replaces the sky.
                reflected = mix(reflected, mirror_scene.rgb, mirror_scene.a);
                reflected *= max(u_day_ratio, WATER_NIGHT_MIRROR);
            } else {
                vec3 mirror = normalize(reflect(-view_world, wn));
                reflected = world_irradiance(
                    normalize(mix(mirror, wn, pow(1.0 - water_gloss, 2.0))))
                    * water_fresnel;
                reflected = mix(reflected, mirror_scene.rgb, mirror_scene.a);
            }
            vec3 half_vec = normalize(sun + view_world);
            float ndh = clamp(dot(normalize(vec3(wn.x, wn.y * WATER_FLATTER, wn.z)), half_vec), 0.0, 1.0);
            float exp_mix = pow(water_gloss, WATER_SHARP_POWER);
            float int_mix = pow(water_gloss, WATER_STRONG_POWER);
            float sun_spec = WATER_SHARP_STRONG * int_mix * clamp(pow(ndh, mix(1.0, WATER_SHARP, exp_mix)), 0.0, 1.0)
                           + WATER_WIDE_STRONG * int_mix * clamp(pow(ndh, mix(1.0, WATER_WIDE, exp_mix)), 0.0, 1.0);
            vec3 sun_rgb = vec3(WATER_SHINE_R, WATER_SHINE_G, WATER_SHINE_B)
                         * (u_game_light == 2 ? u_scatter_sun
                            : (u_game_light == 1 ? u_spec_col : u_sun_col));
            vec3 water_lit = reflected + sun_spec * sun_rgb * sun_shadow;
            // lerp(lerp(scene, scatter, turbidity), water_lit, fresnel); the
            // scatter colour is darkened at night (:392).
            water_through = water_passed * (1.0 - water_fresnel);
            water_lit_all = water_scatter * max(u_day_ratio, WATER_NIGHT_BODY) * water_turbidity
                          * (1.0 - water_fresnel) + water_lit * water_fresnel;
        }
        vec3 water_all = water_lit_all + water_through * behind_water.rgb;
        float left_open = dot(water_through, vec3(1.0 / 3.0)) * (1.0 - water_solid)
                        * (1.0 - behind_water.a);
        alpha = water_alpha * clamp(1.0 - left_open, 0.0, 1.0);
        linear_lit = mix(water_all, linear_lit, water_solid)
                   * water_alpha / max(alpha, 1e-4);
    } else
#endif
    if (u_kind == 2) {
        // model_glass.fx GlassFresnel: L = -reflect(V, N), H = normalize(V+L)
        // = N, so vDotH = dot(N, V); Fresnel_Schlick(vDotH,
        // cGlassReflectivity) lerped to 0 by roughness (1 - material gloss);
        // alpha = lerp(mean(fresnel), 1, opacity).
        float ndv_glass = clamp(dot(wn, view_world), 0.0, 1.0);
        float fresnel_s = u_glass_reflectivity
            + (1.0 - u_glass_reflectivity) * pow(1.0 - ndv_glass, SURFACE_GLASS_POWER);
        float fresnel_alpha = fresnel_s * glass_gloss_material;
        alpha = clamp(mix(fresnel_alpha, 1.0, glass_opacity_value), 0.0, 1.0);
        if (u_game_light == 0) {
            // Studio worlds have no engine PbrLighting for glass: keep the
            // LookDev studio environment reflection contribution.
            linear_lit += ibl_spec * 2.0;
        }
    }
#ifdef BURNT
    burns(linear_lit);
#endif
    // @LIT@
    if (u_has_alpha_fade != 0) {
        // functions_pbr.fxh ALPHA_TEXTURE_ENABLED: textures read raw.
        // Anno 117 reads it where the corners say, whatever relief and tiling do.
        bool stays = u_parallax_wrap == 1 || u_world_tiled.x > 0;
        float fade = texture(u_alpha_fade, stays ? v_uv : uv).g;
        if (u_has_alpha_fade == 2) {
            float span = max(u_fade_range.y - u_fade_range.x, 0.0001);
            float height = (texture(u_height_fade, uv).r - u_fade_range.x) / span
                         - (1.0 - fade);
            alpha *= fade >= 1.0 ? 1.0 : clamp(height / SURFACE_EDGE_SOFT, 0.0, 1.0);
        } else {
            alpha *= fade * fade * (3.0 - 2.0 * fade);
        }
    }
    if (u_edge > 0) alpha *= decal_edge(v_uv);
    // input.Color.a of the shipped shaders: the smaller alpha counts, that of the part or of the whole object.
    if (u_half_there != 0 && u_kind != 3) alpha *= whole; // model_common.fxh:634, model_water.fx:624, model_glass.fx:214
    alpha *= min(1.0 - u_thin.x, u_kind == 3 || u_has_holes == 0 ? 1.0 - u_object_gone : 1.0);
    if (u_debug_albedo == 2) {
        // ANNO_VIEWER_DEBUG=fade-alpha: final decal alpha as grey, only for
        // ALPHA_TEXTURE_ENABLED materials (measurement only).
        if (u_has_alpha_fade == 0) discard;
        frag = vec4(vec3(clamp(alpha, 0.0, 1.0)), 1.0);
        return;
    }
    if (u_linear_out == 1) {
        frag = vec4(linear_lit, alpha);
        if (u_bends_light == 1) {
            frag = vec4(mix(vec3(1.0), bent, clamp(alpha, 0.0, 1.0)), 1.0);
            water_mark = vec4(1.0);
        }
        return;
    }
    frag = vec4(displayed(linear_lit), alpha);
}

void main() {
    drawn();
    if (g_hole) discard;
}
