#version 420 core
// What stands around the shipped text of posteffect_mirage.fx (shimmer_117.rs).
#define SAMPLETEXTURE2D(map, how, uv) texture(map, vec2((uv).x, 1.0 - (uv).y))
#define TEXELFETCH2D(map, at, level) texelFetch(map, ivec2(gl_FragCoord.xy), level)
// It stands behind an early end, so the steps from dot to dot are told.
#define SAMPLETEXTURE3D(map, how, at) textureGrad(map, at, \
    vec3(2.0 * NOISE_TILING / u_into.x, 0.0, 0.0), vec3(0.0, 2.0 * NOISE_TILING / u_into.y, 0.0))
#define GetTextureSize(map) vec2(u_size)
// OURS: the ground is flat and land all around, as no island is here. How high it lies above the
// sea changes nothing.
#define SampleTerrainHeightMap(at, fine) u_land
#define cHeatIntensity 0.0  // of the other effect in that file, which nothing in the game raises
uniform ivec2 u_size;           // of the scene
uniform vec2 u_into;            // and of what is drawn into
uniform vec2 u_depth_range;     // near and far of the scene's depth
uniform float u_land;
uniform @DEPTH@ cPostGlobalDepth;
uniform sampler2D cTexture0;    // the scene
uniform sampler2D cTexture2;    // how strongly it shimmers
uniform sampler3D cNoiseTex3D;
uniform vec4 cTimer, cDayNight;
uniform float cMirageIntensity;
uniform mat4 camera_MtxProjInv, camera_MtxViewInv;
uniform vec4 camera_CamPosition, camera_CamDirection;
out vec4 frag;
// The game's depth is turned round: near / distance, 0 at the sky and outside of the picture. It
// counts the rows from the top, and the first sample stands for all. OURS: where nothing is drawn
// lies the ground, up to the horizon.
float GetDepthPS(vec2 at) {
    ivec2 own = ivec2(at);
    if (any(lessThan(own, ivec2(0))) || any(greaterThanEqual(own, u_size))) return 0.0;
    own.y = u_size.y - 1 - own.y;
    float depth = texelFetch(cPostGlobalDepth, own, 0).r;
    if (depth < 1.0) return 1.0 + depth * (u_depth_range.x / u_depth_range.y - 1.0);
    vec2 place = (vec2(own) + 0.5) / vec2(u_size) * 2.0 - 1.0;
    vec3 way = mat3(camera_MtxViewInv)
        * vec3(place.x * camera_MtxProjInv[0][0], place.y * camera_MtxProjInv[1][1], 1.0);
    float height = camera_CamPosition.y - u_land;
    return height > 0.0 ? max(0.0, -way.y) * u_depth_range.x / height : 0.0;
}
